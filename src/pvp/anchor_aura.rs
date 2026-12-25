//! `AnchorAuraPlus` (BlackOut).
use super::CATEGORY;
use super::blackout::damage::{self, Terrain};
use super::blackout::facing::{PlaceData, place_data, place_on_direction};
use super::blackout::geometry::{B, block_box, center, containing, distance, offset};
use super::blackout::module::{place_against, use_block};
use super::blackout::rotate::{RotationType, should_rotate};
use super::blackout::switching::{Good, SwitchMode, with_item, with_item_in};
use super::blackout::ui::{BoxStyle, SwingSetting};
use super::blackout::{managers, range, rotation, world};
use meteor_client::module::{Behaviour, Frame, Info, Module};
use meteor_client::renderer::Renderer3D;
use meteor_client::settings::{Setting, Settings, boolean, double};
use meteor_client::utils::{self, millis};
use meteor_client::{inv, motion, player};
use mod_api::{ClientHost, EntityRef, ItemStack, SubmitCustomGeometryEvent};
use std::collections::HashMap;

const PRIORITY: f64 = 9.0;
const PLACING: rotation::Key = "Anchor Aura+ placing";
const INTERACT: rotation::Key = "Anchor Aura+ interact";
const EXPLODE: rotation::Key = "Anchor Aura+ explode";
const ANCHOR: &str = "minecraft:respawn_anchor";
const GLOWSTONE: &str = "minecraft:glowstone";

meteor_client::meteor_enum! {
    pub enum LogicMode { PlaceBreak => "PlaceBreak", BreakPlace => "BreakPlace" }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Air,
    Anchor,
    Loaded,
}

struct AnchorAura {
    pause_eat: Setting<bool>,
    switch: Setting<SwitchMode>,
    logic: Setting<LogicMode>,
    speed: Setting<f64>,
    min_damage: Setting<f64>,
    max_damage: Setting<f64>,
    min_ratio: Setting<f64>,
    place_swing: SwingSetting,
    interact_swing: SwingSetting,
    style: BoxStyle,
    blocks: Vec<B>,
    last_index: usize,
    tick_time: Option<i64>,
    best_damage: f64,
    last_time: i64,
    place: Option<(B, PlaceData)>,
    calc: Option<(B, PlaceData)>,
    targets: Vec<EntityRef>,
    /// What this module did to a block, before the server says so.
    anchors: HashMap<B, (State, i64)>,
    timer: f64,
    shown: Option<B>,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "anchor-aura+",
            "Automatically destroys people using anchors. (BlackOut by OLEPOSSU and KassuK)",
        ),
        AnchorAura::new,
    );
}

impl AnchorAura {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let damage = settings.group("Damage");
        let render = settings.group("Render");
        AnchorAura {
            pause_eat: g.add(boolean("pause-eat", "Pauses when you are eating.", true)),
            switch: g.add(SwitchMode::setting(
                "switch-mode",
                "Switching method. Silent is the most reliable but doesn't work everywhere.",
                SwitchMode::Silent,
            )),
            logic: g.add(LogicMode::setting(
                "logic-mode",
                "Whether the speed limits placing or blowing up.",
                LogicMode::BreakPlace,
            )),
            speed: g.add(double("speed", "How many anchors should be blown every second.", 2.0).min(0).slider(0, 20)),
            min_damage: damage.add(double("min-damage", "Minimum damage required to place.", 8.0).min(0).slider(0, 20)),
            max_damage: damage.add(double("max-damage", "Maximum damage to self.", 6.0).min(0).slider(0, 20)),
            min_ratio: damage.add(
                double(
                    "min-damage-ratio",
                    "Damage ratio between enemy damage and self damage (enemy / self).",
                    2.0,
                )
                .min(0)
                .slider(0, 10),
            ),
            place_swing: SwingSetting::new(
                &render,
                ["place-swing", "Renders swing animation when placing a block.", "place-hand"],
            ),
            interact_swing: SwingSetting::new(
                &render,
                ["interact-swing", "Renders swing animation when interacting with a block.", "interact-hand"],
            ),
            style: BoxStyle::red(&render),
            blocks: Vec::new(),
            last_index: 0,
            tick_time: None,
            best_damage: -1.0,
            last_time: 0,
            place: None,
            calc: None,
            targets: Vec::new(),
            anchors: HashMap::new(),
            timer: 0.0,
            shown: None,
        }
    }

    fn paused(&self, host: &dyn ClientHost) -> bool {
        self.pause_eat.get() && player::is_using_item(host)
    }

    /// Goes on through the blocks up to `index`: a tick's work is spread over its frames.
    fn calculate(&mut self, host: &dyn ClientHost, index: usize) {
        let Some(me) = world::me(host) else { return };
        let mine = world::my_box(host);
        for i in self.last_index..index {
            let pos = self.blocks[i];
            let at = center(pos);
            let terrain = |ignore_terrain| Terrain { ignore: Some(pos), obsidian: None, ignore_terrain };
            let dmg = self
                .targets
                .iter()
                .filter_map(|t| Some(damage::anchor(host, *t, t.bounding_box(host)?, at, terrain(true))))
                .fold(-1.0, f64::max);
            if dmg < self.best_damage || dmg < self.min_damage.get() {
                continue;
            }
            let own = damage::anchor(host, me, mine, at, terrain(false));
            if own > self.max_damage.get() || !(dmg / own >= self.min_ratio.get()) {
                continue;
            }
            let Some(data) = place_data(host, pos) else { continue };
            if world::entity_in(host, block_box(pos, 1.0), None, |e| !world::is_item(host, e)) {
                continue;
            }
            self.calc = Some((pos, data));
            self.best_damage = dmg;
        }
        self.last_index = self.last_index.max(index);
    }

    fn update_targets(&mut self, host: &dyn ClientHost) {
        let me = world::me(host);
        let mut near: Vec<(f64, EntityRef)> = world::players(host)
            .into_iter()
            .filter(|p| Some(*p) != me && !utils::is_friend(host, *p))
            .map(|p| (world::distance_to(host, p), p))
            .filter(|p| p.0 <= 15.0)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.targets = near.into_iter().take(3).map(|p| p.1).collect();
    }

    fn candidates(&self, host: &dyn ClientHost) -> Vec<B> {
        let i = range::place_range().ceil() as i32;
        let middle = containing(player::eye(host));
        let near: Vec<_> = self.targets.iter().map(|t| world::position(host, *t)).map(|[x, y, z]| [x, y + 1.0, z]).collect();
        let mut out = Vec::new();
        for x in -i..=i {
            for y in -i..=i {
                for z in -i..=i {
                    let pos = offset(middle, [x, y, z]);
                    if near.iter().any(|t| distance(*t, center(pos)) < 3.5)
                        && (world::replaceable(host, pos) || world::block(host, pos) == ANCHOR)
                        && range::in_place_range(host, pos)
                    {
                        out.push(pos);
                    }
                }
            }
        }
        out
    }

    fn state(&self, host: &dyn ClientHost, pos: B) -> State {
        if let Some((state, _)) = self.anchors.get(&pos) {
            return *state;
        }
        if world::block(host, pos) != ANCHOR {
            return State::Air;
        }
        let charges = motion::me().and_then(|me| me.property(pos, "charges")).and_then(|c| c.parse::<i32>().ok());
        if charges.unwrap_or(0) < 1 { State::Anchor } else { State::Loaded }
    }

    fn update(&mut self, host: &mut dyn ClientHost) {
        let Some((pos, data)) = self.place else { return };
        let state = self.state(host, pos);
        // the speed holds back the first step or the last one
        let slow = if self.logic.get() == LogicMode::PlaceBreak { State::Air } else { State::Loaded };
        if state == slow && self.timer <= 1.0 / self.speed.get() {
            return;
        }
        let (done, next) = match state {
            State::Air => (self.place_anchor(host, data), State::Anchor),
            State::Anchor => (self.charge(host, pos), State::Loaded),
            State::Loaded => (self.explode(host, pos), State::Air),
        };
        if done {
            self.anchors.insert(pos, (next, millis()));
            if state == slow {
                self.timer = 0.0;
            }
        }
    }

    fn place_anchor(&self, host: &mut dyn ClientHost, data: PlaceData) -> bool {
        let Some(anchor) = inv::key(host, ANCHOR) else { return false };
        let good = move |s: Option<&ItemStack>| s.is_some_and(|s| s.item() == anchor);
        let rotates = should_rotate(RotationType::BlockPlace);
        let ready = |host: &dyn ClientHost| {
            !rotates || rotation::start_block(host, data.pos, None, PRIORITY, RotationType::BlockPlace, PLACING)
        };
        with_item(host, self.switch.get(), &good, ready, |host, offhand| {
            place_against(host, offhand, data);
            self.place_swing.play(offhand);
            if rotates {
                rotation::end(PLACING);
            }
        })
    }

    fn charge(&self, host: &mut dyn ClientHost, pos: B) -> bool {
        let Some(glowstone) = inv::key(host, GLOWSTONE) else { return false };
        let good = move |s: Option<&ItemStack>| s.is_some_and(|s| s.item() == glowstone);
        let held = super::blackout::switching::hand(host, &good);
        self.interact(host, pos, held, &good, INTERACT)
    }

    /// Uses the anchor with anything but glowstone.
    fn explode(&self, host: &mut dyn ClientHost, pos: B) -> bool {
        let Some(glowstone) = inv::key(host, GLOWSTONE) else { return false };
        let good = move |s: Option<&ItemStack>| s.is_none_or(|s| s.item() != glowstone);
        let held = if good(managers::stack(host).as_ref()) {
            Some(false)
        } else {
            good(inv::off_hand(host).as_ref()).then_some(true)
        };
        self.interact(host, pos, held, &good, EXPLODE)
    }

    fn interact(&self, host: &mut dyn ClientHost, pos: B, held: Option<bool>, good: Good, key: rotation::Key) -> bool {
        let Some(dir) = place_on_direction(host, pos) else { return false };
        let rotates = should_rotate(RotationType::Interact);
        let ready =
            |host: &dyn ClientHost| !rotates || rotation::start_block(host, pos, None, PRIORITY, RotationType::Interact, key);
        with_item_in(host, held, self.switch.get(), good, ready, |host, offhand| {
            use_block(host, offhand, center(pos), dir, pos);
            self.interact_swing.play(offhand);
            if rotates {
                rotation::end(key);
            }
        })
    }
}

impl Behaviour for AnchorAura {
    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.calculate(host, self.blocks.len().saturating_sub(1));
        self.place = self.calc.take();
        self.blocks = self.candidates(host);
        self.tick_time = Some(millis());
        self.last_index = 0;
        self.best_damage = -1.0;
        self.update_targets(host);
    }

    fn frame(&mut self, _m: &Module, host: &mut dyn ClientHost, _frame: Frame) {
        self.timer += (millis() - self.last_time) as f64 / 1000.0;
        self.last_time = millis();
        let Some(tick_time) = self.tick_time else { return };
        let paused = self.paused(host);
        if !paused {
            self.update(host);
        }
        self.anchors.retain(|_, a| millis() - a.1 <= 500);
        let length = self.blocks.len();
        let index = ((millis() - tick_time) as f64 / 50.0 * length as f64).ceil() as usize;
        self.calculate(host, index.min(length.saturating_sub(1)));
        self.shown = self.place.filter(|_| !paused).map(|p| p.0);
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let Some(pos) = self.shown else { return };
        let mut r = Renderer3D::default();
        self.style.block(&mut r, pos);
        r.flush(&mut *event.draw);
    }
}
