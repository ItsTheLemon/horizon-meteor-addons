//! `SurroundPlus` (BlackOut).
use super::CATEGORY;
use super::blackout::facing::{place_data, place_data_or};
use super::blackout::geometry::{B, Bb, PLANE, above, below, block_box, center, corner, distance, intersects, offset, standing, yaw_to};
use super::blackout::module::{attack, block_items, one_of, send_move, toggle};
use super::blackout::placing::{Pace, Round, SWITCH, sorted};
use super::blackout::rotate::{RotationType, should_rotate};
use super::blackout::switching::SwitchMode;
use super::blackout::timers::TimerList;
use super::blackout::ui::{BoxStyle, Fading, SwingSetting, blocks, pause_eat};
use super::blackout::{damage, range, rotation, world};
use meteor_client::module::{Behaviour, Frame, Info, Module};
use meteor_client::motion;
use meteor_client::player::{self, DIRECTIONS};
use meteor_client::renderer::Renderer3D;
use meteor_client::settings::{Setting, Settings, boolean, double};
use meteor_client::utils::{self, millis};
use meteor_client::{game, inv, place};
use mod_api::{ClientHost, EntityRef, HostBlockStates, SoundPlay, SoundSource, SubmitCustomGeometryEvent};

const PRIORITY: f64 = 0.0;
const PLACING: rotation::Key = "Surround+ placing";
const ATTACKING: rotation::Key = "Surround+ attacking";

meteor_client::meteor_enum! {
    pub enum VerticalToggle { Disabled => "Disabled", Up => "Up", Down => "Down", Any => "Any" }
}

struct SurroundPlus {
    center: Setting<bool>,
    smart_center: Setting<bool>,
    phase_center: Setting<bool>,
    pause_eat: Setting<bool>,
    packet: Setting<bool>,
    switch: Setting<SwitchMode>,
    extend: Setting<bool>,
    toggle_move: Setting<bool>,
    toggle_vertical: Setting<VerticalToggle>,
    pace: Pace,
    cooldown: Setting<f64>,
    single_cooldown: Setting<f64>,
    blocks: Setting<Vec<String>>,
    support_blocks: Setting<Vec<String>>,
    attack: Setting<bool>,
    attack_speed: Setting<f64>,
    always_attack: Setting<bool>,
    anti_cev: Setting<bool>,
    place_swing: SwingSetting,
    attack_swing: SwingSetting,
    style: BoxStyle,
    support_style: BoxStyle,
    inside: Vec<B>,
    surround: Vec<B>,
    supports: Vec<B>,
    valid: Vec<B>,
    placed: TimerList<B>,
    fading: Fading,
    support: bool,
    last: Option<B>,
    current: B,
    centered: bool,
    last_attack: i64,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "surround+",
            "Places blocks around your legs to protect from explosions. (BlackOut by OLEPOSSU and KassuK)",
        ),
        SurroundPlus::new,
    );
}

impl SurroundPlus {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let center = g.add(boolean("center", "Moves to block center before surrounding.", false));
        let on = || {
            let on = center.clone();
            move || on.get()
        };
        let smart_center = g.add(
            boolean("smart-center", "Only moves until whole hitbox is inside target block.", true).visible(on()),
        );
        let phase_center =
            g.add(boolean("phase-friendly", "Doesn't center if clipped inside a block.", true).visible(on()));
        let pause_eat = pause_eat(&g);
        let packet = g.add(boolean("packet", "Doesn't show the blocks before the server does.", false));
        let switch = g.add(SwitchMode::setting("switch-mode", SWITCH, SwitchMode::Silent));
        let extend = g.add(boolean("extend", "Also surrounds players that stand in the way.", true));
        let g = settings.group("Toggle");
        let toggle_move = g.add(boolean("toggle-move", "Toggles when you move to another block.", false));
        let toggle_vertical =
            g.add(VerticalToggle::setting("toggle-vertical", "Toggles when you move up or down.", VerticalToggle::Up));
        let g = settings.group("Speed");
        let pace = Pace::new(&g);
        let wait = |name, description, default: f64| g.add(double(name, description, default).min(0).slider(0, 1));
        let cooldown = wait(
            "multi-cooldown",
            "Waits x seconds before trying to place at the same position if there is more than 1 missing block.",
            0.3,
        );
        let single_cooldown = wait(
            "single-cooldown",
            "Waits x seconds before trying to place at the same position if there is only 1 missing block.",
            0.02,
        );
        let g = settings.group("Blocks");
        let blocks_ = blocks(&g, "blocks", "Blocks to use.");
        let support_blocks = blocks(&g, "support-blocks", "Blocks to use for support.");
        let g = settings.group("Attack");
        let attack = g.add(boolean("attack", "Attacks crystals blocking surround.", false));
        let attack_speed =
            g.add(double("attack-speed", "How many times to attack every second.", 4.0).min(0).slider(0, 20));
        let always_attack =
            g.add(boolean("always-attack", "Attacks crystals even when surround block isn't broken.", false));
        let anti_cev = g.add(boolean("anti-cev", "Attacks crystals placed on surround blocks.", false));
        let g = settings.group("Render");
        SurroundPlus {
            center,
            smart_center,
            phase_center,
            pause_eat,
            packet,
            switch,
            extend,
            toggle_move,
            toggle_vertical,
            pace,
            cooldown,
            single_cooldown,
            blocks: blocks_,
            support_blocks,
            attack,
            attack_speed,
            always_attack,
            anti_cev,
            place_swing: SwingSetting::new(
                &g,
                ["place-swing", "Renders swing animation when placing a block.", "place-swing-hand"],
            ),
            attack_swing: SwingSetting::new(
                &g,
                ["attack-swing", "Renders swing animation when attacking a crystal.", "attack-swing-hand"],
            ),
            style: BoxStyle::red(&g),
            support_style: BoxStyle::new(
                &g,
                ["support-shape-mode", "support-line-color", "support-side-color"],
                [255, 0, 0],
                150,
            ),
            inside: Vec::new(),
            surround: Vec::new(),
            supports: Vec::new(),
            valid: Vec::new(),
            placed: TimerList::default(),
            fading: Fading::default(),
            support: false,
            last: None,
            current: [0; 3],
            centered: false,
            last_attack: 0,
        }
    }

    /// `setBB`: walks to the middle of the block with packets.
    fn move_to_center(&mut self, host: &dyn ClientHost) {
        let bb = world::my_box(host);
        let inner = [bb[0], bb[1].map(|c| c - 0.01)];
        if self.centered || !self.center.get() || !player::on_ground(host) || self.phase_center.get() && world::inside(host, inner) {
            return;
        }
        let at = player::position(host);
        let [bx, _, bz] = corner(self.current);
        let target = if self.smart_center.get() {
            [at[0].clamp(bx + 0.31, bx + 0.69), at[1], at[2].clamp(bz + 0.31, bz + 0.69)]
        } else {
            [bx + 0.5, at[1], bz + 0.5]
        };
        let dist = distance(target, at);
        if dist < 0.2873 {
            send_move(Some(target), None);
        }
        let yaw = (yaw_to(at, target) + 90.0).to_radians();
        let mut step = at;
        for _ in 0..(dist / 0.2873).ceil() as i32 {
            step[0] += yaw.cos() * 0.2873;
            step[2] += yaw.sin() * 0.2873;
            send_move(Some(step), None);
        }
        if let Some(me) = motion::me() {
            me.set_pos(target[0], target[1], target[2]);
        }
        self.centered = true;
    }

    /// `checkToggle`.
    fn moved(&self) -> Option<&'static str> {
        let (now, last) = (self.current, self.last?);
        let vertical = self.toggle_vertical.get();
        if self.toggle_move.get() && (now[0] != last[0] || now[2] != last[2]) {
            Some("moved horizontally")
        } else if matches!(vertical, VerticalToggle::Up | VerticalToggle::Any) && now[1] > last[1] {
            Some("moved up")
        } else if matches!(vertical, VerticalToggle::Down | VerticalToggle::Any) && now[1] < last[1] {
            Some("moved down")
        } else {
            None
        }
    }

    fn update_blocks(&mut self, host: &dyn ClientHost) {
        self.inside.clear();
        let Some(me) = world::me(host) else { return };
        self.add_blocks(host, self.current, size(player::position(host)));
        if self.extend.get() {
            let mut near: Vec<(f64, EntityRef)> = world::players(host)
                .into_iter()
                .filter(|p| *p != me)
                .map(|p| (world::distance_to(host, p), p))
                .filter(|p| p.0 < 5.0)
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, p) in near {
                self.surround_inside();
                let Some(bb) = p.bounding_box(host) else { continue };
                if self.surround.iter().any(|s| intersects(bb, block_box(*s, 1.0))) {
                    let at = world::position(host, p);
                    self.add_blocks(host, super::blackout::geometry::containing(at), size(at));
                }
            }
        }
        self.surround_inside();
        self.surround.extend(self.inside.iter().map(|p| below(*p)));
    }

    /// `getSurroundBlocks`.
    fn surround_inside(&mut self) {
        self.surround.clear();
        for pos in &self.inside {
            for dir in PLANE {
                let at = offset(*pos, dir);
                if !self.surround.contains(&at) && !self.inside.contains(&at) {
                    self.surround.push(at);
                }
            }
        }
    }

    fn add_blocks(&mut self, host: &dyn ClientHost, pos: B, size: [i32; 4]) {
        for x in size[0]..=size[1] {
            for z in size[2]..=size[3] {
                let p = offset(pos, [x, 0, z]);
                let tough = world::state(host, p)
                    .and_then(|s| host.block_states().explosion_resistance(s))
                    .is_some_and(|r| r > 600.0);
                if tough && p != self.current {
                    continue;
                }
                let at = [p[0], self.current[1], p[2]];
                if !self.inside.contains(&at) {
                    self.inside.push(at);
                }
            }
        }
    }

    fn update_support(&mut self, host: &dyn ClientHost) {
        self.supports.clear();
        for pos in self.surround.clone() {
            if !world::replaceable(host, pos) || self.has_support(pos, true) || place_data(host, pos).is_some() {
                continue;
            }
            for dir in DIRECTIONS {
                let at = offset(pos, dir);
                if dir == [0, 1, 0] || self.surround.contains(&at) || self.inside.contains(&at) {
                    continue;
                }
                let person = |e| utils::is_player(host, e) && !world::is_spectator(host, e);
                if world::entity_in(host, block_box(at, 1.0), None, person)
                    || place_data(host, at).is_none()
                    || !range::in_place_range(host, at)
                {
                    continue;
                }
                self.supports.push(at);
                break;
            }
        }
    }

    fn has_support(&self, pos: B, next: bool) -> bool {
        DIRECTIONS.iter().any(|d| {
            let at = offset(pos, *d);
            self.supports.contains(&at) || next && self.has_support(at, false)
        })
    }

    /// `validBlock`.
    fn placeable(&self, host: &dyn ClientHost, pos: B) -> bool {
        world::replaceable(host, pos)
            && place_data_or(host, pos, |p| self.placed.contains(&p)).is_some_and(|d| range::in_place_range(host, d.pos))
            && !self.placed.contains(&pos)
    }

    /// `setSupport`: whether the first block to place is a support.
    fn set_support(&mut self, host: &dyn ClientHost) {
        let at = player::position(host);
        let mut min = 10000.0;
        let mut support = false;
        for (all, is_support) in [(&self.surround, false), (&self.supports, true)] {
            for pos in all {
                let yaw = yaw_to(at, center(*pos));
                if yaw < min && self.placeable(host, *pos) {
                    support = is_support;
                    min = yaw;
                }
            }
        }
        self.support = support;
    }

    fn place_blocks(&mut self, host: &mut dyn ClientHost) {
        self.set_support(host);
        let all = if self.support { &self.supports } else { &self.surround };
        self.valid = all.iter().copied().filter(|p| self.placeable(host, *p)).collect();
        self.update_attack(host);
        let kinds = if self.support { &self.support_blocks } else { &self.blocks }.get();
        let items = block_items(host, Some(&kinds));
        let good = one_of(&items);
        let mode = self.switch.get();
        let found = mode.find(host, &good);
        let left = self.pace.update();
        let mut round = Round::new(host, mode, found, left, &good);
        let at = player::position(host);
        let hit_lately = millis() - self.last_attack < 100;
        let blocks_place = |e| !(hit_lately && world::is_crystal(host, e)) && !world::is_item(host, e);
        let free: Vec<B> =
            self.valid.iter().copied().filter(|p| !world::entity_in(host, block_box(*p, 1.0), None, blocks_place)).collect();
        for pos in sorted(free, |p| yaw_to(at, center(p))) {
            let Some(data) = place_data_or(host, pos, |p| self.placed.contains(&p)) else { continue };
            if !round.place(host, &mut self.pace, data, PRIORITY, PLACING, &self.place_swing) {
                continue;
            }
            if !self.packet.get() {
                self.set_block(host, pos, found);
            }
            let cooldown = if self.one_missing(host) { &self.single_cooldown } else { &self.cooldown };
            self.placed.add(pos, cooldown.get());
        }
        round.switched.back(host, mode);
    }

    fn one_missing(&self, host: &dyn ClientHost) -> bool {
        self.surround.iter().filter(|p| world::replaceable(host, **p)).count() < 2
    }

    /// `setBlock`: the block here before the server has it.
    fn set_block(&mut self, host: &mut dyn ClientHost, pos: B, found: Option<inv::Found>) {
        let Some(block) = found.and_then(|f| inv::stack(host, f.slot)).and_then(|s| place::block_of(host, &s)) else { return };
        let Some(state) = host.block_key(&block).and_then(|b| host.block_state_default(b)) else { return };
        game::set_block(pos, state);
        damage::forget_blocks();
        self.block_updated(host, pos);
        host.play_local_sound(&SoundPlay::at("minecraft:block.stone.place", SoundSource::Blocks, corner(pos)), 0);
    }

    fn block_updated(&mut self, host: &dyn ClientHost, pos: B) {
        if self.surround.contains(&pos) && !world::replaceable(host, pos) {
            self.fading.add(pos);
        }
    }

    fn update_attack(&mut self, host: &dyn ClientHost) {
        if !self.attack.get() || ((millis() - self.last_attack) as f64) < 1000.0 / self.attack_speed.get() {
            return;
        }
        let Some((crystal, bb)) = self.blocking(host) else { return };
        let rotates = should_rotate(RotationType::Attacking);
        if rotates && !rotation::start(host, bb, None, PRIORITY - 0.1, RotationType::Attacking, ATTACKING) {
            return;
        }
        attack(crystal.id());
        if rotates {
            rotation::end(ATTACKING);
        }
        self.attack_swing.play(false);
        self.last_attack = millis();
    }

    /// `getBlocking`: the crystal in the way that hurts the least.
    fn blocking(&self, host: &dyn ClientHost) -> Option<(EntityRef, Bb)> {
        let me = world::me(host)?;
        let mine = world::my_box(host);
        let mut best = None;
        let mut lowest = 1000.0;
        for e in utils::entities(host) {
            if !world::is_crystal(host, e) || world::distance_to(host, e) > 5.0 {
                continue;
            }
            let Some(bb) = e.bounding_box(host).filter(|b| range::in_attack_range(host, *b, None)) else { continue };
            let at = world::position(host, e);
            let hurt = || damage::crystal(host, me, mine, at, damage::Terrain::default());
            let stands_in = super::blackout::geometry::containing(at);
            if self.anti_cev.get() && self.surround.iter().any(|p| above(*p) == stands_in) {
                let dmg = hurt().max(10.0);
                if dmg < lowest {
                    lowest = dmg;
                    best = Some((e, bb));
                }
            }
            let watched = if self.always_attack.get() { &self.surround } else { &self.valid };
            if watched.iter().any(|p| intersects(block_box(*p, 1.0), bb)) {
                let dmg = hurt();
                if dmg < lowest {
                    lowest = dmg;
                    best = Some((e, bb));
                }
            }
        }
        best
    }
}

/// `getSize`: how far a player's box reaches into the blocks around.
fn size(at: [f64; 3]) -> [i32; 4] {
    let (x, z) = (at[0] - at[0].floor(), at[2] - at[2].floor());
    [-i32::from(x < 0.3), i32::from(x > 0.7), -i32::from(z < 0.3), i32::from(z > 0.7)]
}

impl Behaviour for SurroundPlus {
    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.pace.restart();
        self.centered = false;
        self.current = standing(player::position(host));
        self.last = Some(self.current);
    }

    fn block_changed(&mut self, _m: &Module, host: &dyn ClientHost, pos: B) {
        self.block_updated(host, pos);
    }

    fn tick_pre(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.pace.tick();
    }

    fn frame(&mut self, m: &Module, host: &mut dyn ClientHost, _frame: Frame) {
        self.placed.update();
        self.last = Some(self.current);
        self.current = standing(player::position(host));
        self.move_to_center(host);
        if let Some(why) = self.moved() {
            toggle(m, host, why);
            return;
        }
        self.update_blocks(host);
        self.update_support(host);
        self.fading.update();
        if !(self.pause_eat.get() && player::is_using_item(host)) {
            self.place_blocks(host);
        }
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        for pos in self.surround.iter().filter(|p| world::replaceable(host, **p)) {
            self.style.block(&mut r, *pos);
        }
        for pos in &self.supports {
            self.support_style.block(&mut r, *pos);
        }
        self.fading.draw(&mut r, &self.style, |age| 1.0 - age.min(500.0) / 500.0);
        r.flush(&mut *event.draw);
    }
}
