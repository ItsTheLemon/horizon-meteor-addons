//! `PistonCrystal` (BlackOut).
use super::CATEGORY;
use super::auto_mine;
use super::blackout::facing::{PlaceData, place_data, place_data_and, place_data_or, place_on_direction};
use super::blackout::geometry::{B, DOWN, P, PLANE, above, add as plus, below, block_box, center, containing, crystal_box, distance, intersects, offset, opposite, shift, yaw_angle};
use super::blackout::module::{attack, place_against};
use super::blackout::rotate::{RotationType, should_rotate};
use super::blackout::switching::{SwitchMode, with_item};
use super::blackout::ui::{BoxStyle, SwingSetting, pause_eat};
use super::blackout::{range, rotation, server, world};
use meteor_client::module::{Behaviour, Frame, Info, Module};
use meteor_client::player::{self, DIRECTIONS};
use meteor_client::renderer::Renderer3D;
use meteor_client::settings::{Setting, Settings, boolean, double};
use meteor_client::utils::{self, millis};
use meteor_client::{interact, inv, mobs};
use mod_api::{ClientHost, EntityRef, ItemStack, SubmitCustomGeometryEvent};
use std::cell::Cell;
use std::collections::HashMap;

const PRIORITY: f64 = 10.0;
const ATTACKING: rotation::Key = "Piston Crystal attacking";
/// How long the server gets to turn the head before the piston is placed.
const TURN_TICKS: u32 = 2;
/// How far a piston moves a crystal: from the middle of its block to 0.02 past the middle of the next.
const PUSH: f64 = 1.02;
const CRYSTAL: &str = "minecraft:end_crystal";

meteor_client::meteor_enum! {
    pub enum PistonSwitch { Disabled => "Disabled", Silent => "Silent", PickSilent => "PickSilent", InvSwitch => "InvSwitch" }
}
meteor_client::meteor_enum! {
    pub enum Redstone { Torch => "Torch", Block => "Block" }
}

impl PistonSwitch {
    fn mode(self) -> SwitchMode {
        match self {
            PistonSwitch::Disabled => SwitchMode::Disabled,
            PistonSwitch::Silent => SwitchMode::Silent,
            PistonSwitch::PickSilent => SwitchMode::PickSilent,
            PistonSwitch::InvSwitch => SwitchMode::InvSwitch,
        }
    }
}

thread_local! {
    /// Whether it is on, and where its crystal goes: for Auto Crystal+.
    static SHARED: Cell<(bool, Option<B>)> = const { Cell::new((false, None)) };
}

pub fn is_active() -> bool {
    SHARED.get().0
}
pub fn crystal_pos() -> Option<B> {
    SHARED.get().1
}

/// Where everything goes.
#[derive(Clone, Copy, Debug)]
struct Plan {
    crystal: B,
    crystal_face: B,
    /// The way from the enemy to the crystal.
    crystal_dir: B,
    piston: PistonPlan,
}

#[derive(Clone, Copy, Debug)]
struct PistonPlan {
    pos: B,
    /// The way it pushes.
    dir: B,
    data: PlaceData,
    redstone: B,
    redstone_data: PlaceData,
}

/// One thing it places: its item, its switch, its swing.
struct Part {
    switch: Setting<PistonSwitch>,
    swing: SwingSetting,
    kind: RotationType,
    key: rotation::Key,
}

impl Part {
    fn place(&self, host: &mut dyn ClientHost, item: &str, at: PlaceData) -> bool {
        let rotates = should_rotate(self.kind);
        self.place_once(host, item, at, rotates, |host| !rotates || self.looks_at(host, at))
    }
    fn looks_at(&self, host: &dyn ClientHost, at: PlaceData) -> bool {
        rotation::start_block(host, at.pos, None, PRIORITY, self.kind, self.key)
    }
    fn place_once(
        &self,
        host: &mut dyn ClientHost,
        item: &str,
        at: PlaceData,
        turned: bool,
        ready: impl FnOnce(&dyn ClientHost) -> bool,
    ) -> bool {
        let Some(key) = inv::key(host, item) else { return false };
        let good = move |s: Option<&ItemStack>| s.is_some_and(|s| s.item() == key);
        with_item(host, self.switch.get().mode(), &good, ready, |host, offhand| {
            place_against(host, offhand, at);
            if turned {
                rotation::end(self.key);
            }
            self.swing.play(offhand);
        })
    }
}

struct Heights {
    crystal: Setting<f64>,
    piston: Setting<f64>,
    redstone: Setting<f64>,
}

/// The head on its way to where the piston needs it.
#[derive(Clone, Copy)]
struct Turn {
    look: [f32; 2],
    /// The tick it was first there.
    there: Option<u32>,
}

/// How far the cycle is, and when each step was done.
#[derive(Default)]
struct Cycle {
    piston: Option<i64>,
    crystal: Option<i64>,
    fire: bool,
    redstone: Option<i64>,
    mined: Option<i64>,
}

struct PistonCrystal {
    pause_eat: Setting<bool>,
    fire: Setting<bool>,
    redstone_kind: Setting<Redstone>,
    always_attack: Setting<bool>,
    attack_speed: Setting<f64>,
    piston_crystal: Setting<f64>,
    crystal_fire: Setting<f64>,
    crystal_redstone: Setting<f64>,
    redstone_mine: Setting<f64>,
    mine_piston: Setting<f64>,
    toggle_move: Setting<bool>,
    toggle_enemy_move: Setting<bool>,
    crystal: Part,
    piston: Part,
    redstone: Part,
    fire_part: Part,
    attack_swing: SwingSetting,
    heights: Heights,
    crystal_style: BoxStyle,
    piston_style: BoxStyle,
    redstone_style: BoxStyle,
    last_attack: i64,
    plan: Option<Plan>,
    cycle: Cycle,
    mined_this_tick: bool,
    turn: Option<Turn>,
    ticks: u32,
    /// The crystals a piston has pushed, and how far.
    pushed: HashMap<u32, P>,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "piston-crystal",
            "Pushes crystals into your enemies to deal massive damage. (BlackOut by OLEPOSSU and KassuK)",
        ),
        PistonCrystal::new,
    );
}

/// The addon's `cd` and `d`, which the searches for crystal, piston and redstone all write to: the outer ones
/// go on with what the inner ones left there.
struct Nearest {
    closest: f64,
    d: f64,
}

impl PistonCrystal {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let delay = settings.group("Delay");
        let switch = settings.group("Switch");
        let toggle = settings.group("Toggle");
        let swing = settings.group("Swing");
        let render = settings.group("Render");
        let part = |kind, key, name, [on, description, hand]: [&'static str; 3]| Part {
            switch: switch.add(PistonSwitch::setting(
                name,
                "Method of switching. Silent is the most reliable.",
                PistonSwitch::Silent,
            )),
            swing: SwingSetting::new(&swing, [on, description, hand]),
            kind,
            key,
        };
        let wait = |name, description, default: f64| delay.add(double(name, description, default).min(0).slider(0, 20));
        let height = |name, default: f64| g.add(double(name, "How high the shown box is.", default).slider(-1, 1));
        PistonCrystal {
            pause_eat: pause_eat(&g),
            fire: g.add(boolean("fire", "Uses fire to blow up the crystal.", false)),
            redstone_kind: g.add(Redstone::setting("redstone", "What kind of redstone to use.", Redstone::Torch)),
            always_attack: g.add(boolean("always-attack", "Attacks all crystals blocking crystal placing.", false)),
            attack_speed: g.add(
                double("attack-speed", "How many times to attack the crystal every second.", 4.0).min(0).slider(0, 20),
            ),
            piston_crystal: wait("piston-crystal", "How many seconds to wait between placing piston and crystal.", 0.0),
            crystal_fire: wait("crystal-fire", "How many seconds to wait between placing crystal and fire.", 0.2),
            crystal_redstone: wait(
                "crystal-redstone",
                "How many seconds to wait between placing crystal and redstone.",
                0.2,
            ),
            redstone_mine: wait(
                "redstone-mine",
                "How many seconds to wait between placing redstone and starting to mine it.",
                0.2,
            ),
            mine_piston: wait(
                "mine-piston",
                "How many seconds to wait after mining the redstone before starting a new cycle.",
                0.2,
            ),
            toggle_move: toggle.add(boolean("toggle-move", "Toggles when you move.", false)),
            toggle_enemy_move: toggle.add(boolean("toggle-enemy-move", "Toggles when your target moves.", false)),
            crystal: part(
                RotationType::Interact,
                "Piston Crystal crystal",
                "crystal-switch",
                ["crystal-swing", "Renders swing animation when placing a crystal.", "crystal-swing-hand"],
            ),
            attack_swing: SwingSetting::new(
                &swing,
                ["attack-swing", "Renders swing animation when attacking a crystal.", "attack-swing-hand"],
            ),
            piston: part(
                RotationType::BlockPlace,
                "Piston Crystal piston",
                "piston-switch",
                ["piston-swing", "Renders swing animation when placing a piston.", "piston-swing-hand"],
            ),
            redstone: part(
                RotationType::BlockPlace,
                "Piston Crystal redstone",
                "redstone-switch",
                ["redstone-swing", "Renders swing animation when placing redstone.", "redstone-swing-hand"],
            ),
            fire_part: part(
                RotationType::BlockPlace,
                "Piston Crystal fire",
                "fire-switch",
                ["fire-swing", "Renders swing animation when placing fire.", "fire-swing-hand"],
            ),
            heights: Heights {
                crystal: height("crystal-height", 0.25),
                piston: height("piston-height", 1.0),
                redstone: height("redstone-height", 1.0),
            },
            crystal_style: BoxStyle::new(
                &render,
                ["crystal-shape-mode", "crystal-line-color", "crystal-side-color"],
                [255, 0, 0],
                255,
            ),
            piston_style: BoxStyle::new(
                &render,
                ["piston-shape-mode", "piston-line-color", "piston-side-color"],
                [255, 255, 255],
                255,
            ),
            redstone_style: BoxStyle::new(
                &render,
                ["redstone-shape-mode", "redstone-line-color", "redstone-side-color"],
                [255, 0, 0],
                255,
            ),
            last_attack: 0,
            plan: None,
            cycle: Cycle::default(),
            mined_this_tick: false,
            turn: None,
            ticks: 0,
            pushed: HashMap::new(),
        }
    }

    // --- where ---

    /// `updatePos`: around the nearest enemy that has room, above its head first.
    fn find_plan(&self, host: &dyn ClientHost) -> Option<Plan> {
        let me = world::me(host)?;
        let mut near: Vec<(f64, EntityRef)> = world::players(host)
            .into_iter()
            .filter(|p| {
                *p != me
                    && mobs::health(host, *p).is_none_or(|h| h > 0.0)
                    && !utils::is_friend(host, *p)
                    && !world::is_spectator(host, *p)
            })
            .map(|p| (world::distance_to(host, p), p))
            .filter(|p| p.0 < 10.0)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().find_map(|(_, p)| {
            let eye = containing(p.eye_position(host)?);
            self.around(host, above(eye)).or_else(|| self.around(host, eye))
        })
    }

    /// `update(player, top)`.
    fn around(&self, host: &dyn ClientHost, head: B) -> Option<Plan> {
        let last = self.plan.map(|p| p.crystal);
        let feet = player::position(host);
        let mut best: Option<Plan> = None;
        let near = &mut Nearest { closest: 10000.0, d: 0.0 };
        for dir in PLANE {
            let pos = offset(head, dir);
            near.d = distance(center(pos), feet);
            if Some(pos) != last && near.d > near.closest || !self.crystal_fits(host, pos) {
                continue;
            }
            let Some(face) = place_on_direction(host, pos) else { continue };
            let Some(piston) = self.piston_plan(host, pos, dir, near) else { continue };
            near.closest = near.d;
            best = Some(Plan { crystal: pos, crystal_face: face, crystal_dir: dir, piston });
            if Some(pos) == last {
                break;
            }
        }
        best
    }

    fn crystal_fits(&self, host: &dyn ClientHost, pos: B) -> bool {
        let open = |p: B| {
            world::is_air(host, p) || matches!(world::block(host, p).as_str(), "minecraft:piston_head" | "minecraft:moving_piston")
        };
        let space = block_box(pos, if server::cc() { 1.0 } else { 2.0 });
        open(pos)
            && !(server::old_crystals() && !open(above(pos)))
            && matches!(world::block(host, below(pos)).as_str(), "minecraft:obsidian" | "minecraft:bedrock")
            && !world::entity_in(host, space, None, |e| person(host, e))
            && range::in_place_range(host, pos)
    }

    /// `getPistonPos`.
    fn piston_plan(&self, host: &dyn ClientHost, crystal: B, dir: B, near: &mut Nearest) -> Option<PistonPlan> {
        let last = self.plan.map(|p| p.piston.pos);
        let eye = player::eye(host);
        let mut best = None;
        near.closest = 10000.0;
        for pos in piston_blocks(host, crystal, dir) {
            near.d = distance(eye, center(pos));
            if Some(pos) != last && near.closest < near.d {
                continue;
            }
            let data = place_data_and(host, pos, |_, b| {
                let id = world::block(host, b);
                !is_signal_source(&id) && !is_piston(&id) && id != "minecraft:piston_head" && id != "minecraft:moving_piston" && !is_fire(&id)
            });
            let Some(data) = data.filter(|d| range::in_place_range(host, d.pos)) else { continue };
            let push = opposite(dir);
            let Some((redstone, redstone_data)) = self.redstone_plan(host, pos, push, crystal, near) else { continue };
            near.closest = near.d;
            best = Some(PistonPlan { pos, dir: push, data, redstone, redstone_data });
            if Some(pos) == last {
                break;
            }
        }
        best
    }

    /// `redstonePos`.
    fn redstone_plan(&self, host: &dyn ClientHost, piston: B, push: B, crystal: B, near: &mut Nearest) -> Option<(B, PlaceData)> {
        let (last_piston, last) = (self.plan.map(|p| p.piston.pos), self.plan.map(|p| p.piston.redstone));
        let torch = self.redstone_kind.get() == Redstone::Torch;
        let eye = player::eye(host);
        let mut best = None;
        near.closest = 10000.0;
        for dir in DIRECTIONS {
            if dir == push || torch && dir == DOWN {
                continue;
            }
            let pos = offset(piston, dir);
            near.d = distance(center(pos), eye);
            if Some(pos) != last_piston && near.closest < near.d || pos == crystal {
                continue;
            }
            let id = world::block(host, pos);
            let data = if torch {
                if server::old_crystals() && pos == above(crystal)
                    || !world::replaceable(host, pos) && !is_redstone_torch(&id) && !is_fire(&id)
                {
                    continue;
                }
                let data = place_data_and(host, pos, |way, b| {
                    let on = world::block(host, b);
                    !(way == [0, 1, 0] && !world::solid(host, below(pos)))
                        && dir != opposite(way)
                        && b != piston
                        && (!on.ends_with("torch") || is_redstone_torch(&on))
                        && !is_piston(&on)
                        && on != "minecraft:piston_head"
                });
                data.filter(|d| range::in_place_range(host, d.pos) && range::in_mine_range(host, pos))
            } else {
                if !world::replaceable(host, pos) && id != "minecraft:redstone_block"
                    || intersects(block_box(pos, 1.0), crystal_box(crystal))
                    || world::entity_in(host, block_box(pos, 1.0), None, |e| person(host, e))
                {
                    continue;
                }
                place_data_or(host, pos, |p| p == piston)
            };
            let Some(data) = data else { continue };
            near.closest = near.d;
            best = Some((pos, data));
            if Some(pos) == last {
                break;
            }
        }
        best
    }

    // --- the steps ---

    /// The Java client moves a pushed crystal by itself and servers send no word of it; Horizon leaves it where
    /// it was. So once the piston's head is out, the crystal before it counts as pushed.
    fn watch_push(&mut self, host: &dyn ClientHost, plan: Plan) {
        let crystals: Vec<EntityRef> = utils::entities(host).into_iter().filter(|e| world::is_crystal(host, *e)).collect();
        self.pushed.retain(|id, _| crystals.iter().any(|e| e.id() == *id));
        let push = plan.piston.dir;
        let head = world::block(host, offset(plan.piston.pos, push));
        if !matches!(head.as_str(), "minecraft:moving_piston" | "minecraft:piston_head") {
            return;
        }
        for e in crystals {
            if containing(world::position(host, e)) == plan.crystal {
                self.pushed.entry(e.id()).or_insert(push.map(|c| f64::from(c) * PUSH));
            }
        }
    }

    fn attack_blocking(&mut self, host: &dyn ClientHost, plan: Plan) {
        if self.cycle.redstone.is_none() {
            return;
        }
        let eye = player::eye(host);
        let space = block_box(plan.crystal, 1.0);
        let middle = center(plan.crystal);
        let mut best = None;
        let mut closest = 10000.0;
        for e in utils::entities(host) {
            if !world::is_crystal(host, e) {
                continue;
            }
            let mut at = world::position(host, e);
            let is_centered = |at: P| at[0] - at[0].floor() == 0.5 && at[2] - at[2].floor() == 0.5;
            let moved = self.pushed.get(&e.id()).copied().filter(|_| is_centered(at)).unwrap_or_default();
            at = plus(at, moved);
            let centered = is_centered(at);
            if at[0] == middle[0] && at[2] == middle[2] || !self.always_attack.get() && centered {
                continue;
            }
            let Some(bb) = e.bounding_box(host).map(|b| shift(b, moved)).filter(|b| intersects(*b, space)) else { continue };
            let d = distance(eye, at);
            if d < closest {
                closest = d;
                best = Some((e, bb));
            }
        }
        let Some((crystal, bb)) = best else { return };
        let rotates = should_rotate(RotationType::Attacking);
        if rotates && !rotation::start(host, bb, None, PRIORITY - 0.1, RotationType::Attacking, ATTACKING)
            || ((millis() - self.last_attack) as f64) < 1000.0 / self.attack_speed.get()
        {
            return;
        }
        attack(crystal.id());
        if rotates {
            rotation::end(ATTACKING);
        }
        self.attack_swing.play(false);
        self.last_attack = millis();
    }

    fn place_piston(&mut self, host: &mut dyn ClientHost, plan: PistonPlan) {
        if self.cycle.piston.is_some() {
            return;
        }
        // The addon sends the direction's index (0 to 3) as the yaw, which turns every piston south;
        // `asRotation`, which it has but does not call, makes it the angle meant. It also sends it right
        // before the piston, but a server aims pistons by the player's head, which follows on its next tick.
        let yaw = yaw_against(plan.dir);
        let (part, turn, ticks) = (&self.piston, &mut self.turn, self.ticks);
        if turn.is_some_and(|t| t.look[0] != yaw) {
            *turn = None;
        }
        let ready = |host: &dyn ClientHost| {
            if turn.is_none() && should_rotate(part.kind) && !part.looks_at(host, plan.data) {
                return false;
            }
            // looking further up or down, the piston would face that way
            let t = turn.get_or_insert_with(|| Turn { look: [yaw, rotation::last()[1].clamp(-40.0, 40.0)], there: None });
            let [yaw, pitch] = t.look.map(f64::from);
            rotation::start_angle(yaw, pitch, PRIORITY, part.kind, part.key);
            let now = rotation::last().map(f64::from);
            if yaw_angle(now[0], yaw).abs() > 0.01 || (now[1] - pitch).abs() > 0.01 {
                t.there = None;
                return false;
            }
            ticks.wrapping_sub(*t.there.get_or_insert(ticks)) >= TURN_TICKS
        };
        if part.place_once(host, "minecraft:piston", plan.data, true, ready) {
            self.turn = None;
            self.cycle.piston = Some(millis());
        }
    }

    fn place_crystal(&mut self, host: &mut dyn ClientHost, plan: Plan) {
        if self.cycle.crystal.is_some() || !passed(self.cycle.piston, &self.piston_crystal) {
            return;
        }
        let blocks = |e| !world::is_spectator(host, e) && !world::is_crystal(host, e);
        if world::entity_in(host, block_box(plan.crystal, 1.0), None, blocks) {
            return;
        }
        let at = PlaceData { pos: below(plan.crystal), dir: plan.crystal_face };
        if self.crystal.place(host, CRYSTAL, at) {
            self.cycle.crystal = Some(millis());
        }
    }

    fn place_redstone(&mut self, host: &mut dyn ClientHost, plan: PistonPlan) {
        if self.cycle.redstone.is_some() || !passed(self.cycle.crystal, &self.crystal_redstone) {
            return;
        }
        let item = match self.redstone_kind.get() {
            Redstone::Torch => "minecraft:redstone_torch",
            Redstone::Block => "minecraft:redstone_block",
        };
        if self.redstone.place(host, item, plan.redstone_data) {
            self.cycle.redstone = Some(millis());
        }
    }

    fn place_fire(&mut self, host: &mut dyn ClientHost, plan: Plan) {
        if !self.fire.get() || self.cycle.fire || !passed(self.cycle.crystal, &self.crystal_fire) {
            return;
        }
        match self.fire_spot(host, plan) {
            None => self.cycle.fire = true,
            Some(None) => {}
            Some(Some(data)) => {
                self.cycle.fire = self.fire_part.place(host, "minecraft:flint_and_steel", data);
            }
        }
    }

    /// The nearest place for a fire beside the crystal, or the fire that is there; no spot at all is `None`.
    fn fire_spot(&self, host: &dyn ClientHost, plan: Plan) -> Option<Option<PlaceData>> {
        let push = opposite(plan.crystal_dir);
        let span = |i: usize| {
            if push[i] == 0 { -1..=1 } else { plan.crystal_dir[i].min(0)..=push[i].max(0) }
        };
        let eye = player::eye(host);
        let from = offset(plan.crystal, push);
        let taken = [plan.crystal, plan.piston.pos, plan.piston.redstone, offset(plan.piston.pos, opposite(plan.piston.dir))];
        let mut best = None;
        let mut closest = 10000.0;
        for x in span(0) {
            for y in 0..=1 {
                for z in span(2) {
                    let pos = offset(from, [x, y, z]);
                    if taken.contains(&pos) {
                        continue;
                    }
                    if is_fire(&world::block(host, pos)) {
                        return Some(place_data(host, pos));
                    }
                    let d = distance(center(pos), eye);
                    if !world::solid(host, below(pos)) || !world::is_air(host, pos) || d >= closest {
                        continue;
                    }
                    if let Some(data) = place_data(host, pos).filter(|d| range::in_place_range(host, d.pos)) {
                        best = Some(Some(data));
                        closest = d;
                    }
                }
            }
        }
        best
    }

    fn mine(&mut self, host: &dyn ClientHost, redstone: B) {
        if self.mined_this_tick || !passed(self.cycle.redstone, &self.redstone_mine) {
            return;
        }
        if auto_mine::is_active() {
            if auto_mine::target_pos() == Some(redstone) {
                return;
            }
            auto_mine::start(redstone);
        } else if let Some(dir) = place_on_direction(host, redstone) {
            interact::destroy_action(redstone, dir, 0);
            interact::destroy_action(redstone, dir, 3);
        }
        self.cycle.mined.get_or_insert_with(millis);
        self.mined_this_tick = true;
    }
}

/// The step before is done, and so many seconds have gone by since.
/// The yaw of a player a piston pushes away from: pistons face whoever places them.
fn yaw_against(push: B) -> f32 {
    let look = opposite(push);
    [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]].iter().position(|d| *d == look).unwrap_or(0) as f32 * 90.0
}

fn passed(since: Option<i64>, seconds: &Setting<f64>) -> bool {
    since.is_some_and(|t| (millis() - t) as f64 >= seconds.get() * 1000.0)
}

fn person(host: &dyn ClientHost, e: EntityRef) -> bool {
    utils::is_player(host, e) && !world::is_spectator(host, e)
}
fn is_piston(id: &str) -> bool {
    matches!(id, "minecraft:piston" | "minecraft:sticky_piston")
}
fn is_fire(id: &str) -> bool {
    id == "minecraft:fire"
}
fn is_redstone_torch(id: &str) -> bool {
    matches!(id, "minecraft:redstone_torch" | "minecraft:redstone_wall_torch")
}
/// `isSignalSource()`.
fn is_signal_source(id: &str) -> bool {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    id.ends_with("_button")
        || id.ends_with("_pressure_plate")
        || id.ends_with("sculk_sensor")
        || id.ends_with("lightning_rod")
        || matches!(
            id,
            "redstone_block"
                | "redstone_torch"
                | "redstone_wall_torch"
                | "redstone_wire"
                | "repeater"
                | "comparator"
                | "lever"
                | "observer"
                | "daylight_detector"
                | "detector_rail"
                | "target"
                | "trapped_chest"
                | "tripwire_hook"
                | "lectern"
                | "jukebox"
        )
}

/// `pistonBlocks`: behind the crystal, on its level or the one above.
fn piston_blocks(host: &dyn ClientHost, crystal: B, dir: B) -> Vec<B> {
    let span = |i: usize| if dir[i] == 0 { -1..=1 } else { dir[i]..=dir[i] };
    let eye = player::eye(host);
    let mut out = Vec::new();
    for x in span(0) {
        for z in span(2) {
            for y in 0..=1 {
                let pos = offset(crystal, [x, y, z]);
                let [mx, my, mz] = center(pos);
                // from too far above or below it would face up or down
                let level = (eye[0] - mx).hypot(eye[2] - mz) > (eye[1] - my).abs();
                let front = world::block(host, offset(pos, opposite(dir)));
                let free = world::is_air(host, offset(pos, opposite(dir)))
                    || is_fire(&front)
                    || matches!(front.as_str(), "minecraft:moving_piston" | "minecraft:piston_head" | "minecraft:redstone_torch");
                if !level || !free || world::entity_in(host, block_box(pos, 1.0), None, |e| person(host, e)) {
                    continue;
                }
                let id = world::block(host, pos);
                if is_piston(&id) || id == "minecraft:moving_piston" || is_fire(&id) || world::replaceable(host, pos) {
                    out.push(pos);
                }
            }
        }
    }
    out
}

impl Behaviour for PistonCrystal {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.plan = None;
        self.cycle = Cycle::default();
        self.turn = None;
        self.pushed.clear();
        SHARED.set((true, None));
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        SHARED.set((false, None));
    }

    fn tick_pre(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.mined_this_tick = false;
        self.ticks = self.ticks.wrapping_add(1);
    }

    fn frame(&mut self, _m: &Module, host: &mut dyn ClientHost, _frame: Frame) {
        self.plan = self.find_plan(host);
        SHARED.set((true, self.plan.map(|p| p.crystal)));
        let Some(plan) = self.plan else { return };
        let c = &self.cycle;
        let all = c.piston.is_some() && c.crystal.is_some() && c.redstone.is_some() && (c.fire || !self.fire.get());
        if all && c.mined.is_some_and(|t| (millis() - t) as f64 > self.mine_piston.get() * 1000.0) {
            self.cycle = Cycle::default();
            self.last_attack = 0;
        }
        if self.pause_eat.get() && player::is_using_item(host) {
            return;
        }
        self.watch_push(host, plan);
        self.attack_blocking(host, plan);
        self.place_piston(host, plan.piston);
        self.place_fire(host, plan);
        self.place_crystal(host, plan);
        self.place_redstone(host, plan.piston);
        self.mine(host, plan.piston.redstone);
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let Some(plan) = self.plan else { return };
        let mut r = Renderer3D::default();
        self.crystal_style.draw(&mut r, block_box(plan.crystal, self.heights.crystal.get()));
        self.piston_style.draw(&mut r, block_box(plan.piston.pos, self.heights.piston.get()));
        self.redstone_style.draw(&mut r, block_box(plan.piston.redstone, self.heights.redstone.get()));
        r.flush(&mut *event.draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piston_pushes_away_from_whoever_places_it() {
        assert_eq!(yaw_against([0, 0, 1]), 180.0);
        assert_eq!(yaw_against([0, 0, -1]), 0.0);
        assert_eq!(yaw_against([1, 0, 0]), 90.0);
        assert_eq!(yaw_against([-1, 0, 0]), 270.0);
    }
}
