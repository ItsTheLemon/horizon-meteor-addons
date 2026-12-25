//! `AutoMine` (BlackOut).
use super::CATEGORY;
use super::blackout::facing::place_on_direction;
use super::blackout::geometry::{B, P, PLANE, above, below, block_box, center, containing, crystal_box, distance, offset, standing};
use super::blackout::module::{attack, use_block};
use super::blackout::rotate::{self, RotationType, should_rotate};
use super::blackout::switching::{SwitchMode, with_item_in};
use super::blackout::ui::{COLOR, SwingSetting, pause_eat};
use super::blackout::{managers, range, rotation, server, swing, world};
use meteor_client::module::{Behaviour, Frame, Info, Module};
use meteor_client::motion::{self, Out};
use meteor_client::player;
use meteor_client::renderer::{Color, Renderer3D, ShapeMode, rgba};
use meteor_client::settings::{Setting, SettingColor, SettingGroup, Settings, boolean, color, double};
use meteor_client::utils::{self, millis};
use meteor_client::{game, interact, inv, mobs};
use mod_api::{ClientHost, EntityRef, EquipmentSlot, HostBlockStates, ItemKey, SubmitCustomGeometryEvent};
use std::cell::{Cell, RefCell};

const PRIORITY: f64 = 9.0;
const MINING: rotation::Key = "Auto Mine mining";
const ATTACKING: rotation::Key = "Auto Mine attacking";
const PLACING: rotation::Key = "Auto Mine placing";

const AIR: &str = "minecraft:air";
const OBSIDIAN: &str = "minecraft:obsidian";
const BEDROCK: &str = "minecraft:bedrock";
const CRYSTAL: &str = "minecraft:end_crystal";

meteor_client::meteor_enum! {
    pub enum MineSwitch { Silent => "Silent", PickSilent => "PickSilent", InvSwitch => "InvSwitch" }
}
meteor_client::meteor_enum! {
    pub enum Priority {
        Highest => "Highest", Higher => "Higher", High => "High", Normal => "Normal", Low => "Low", Lower => "Lower",
        Lowest => "Lowest", Disabled => "Disabled"
    }
}

impl MineSwitch {
    fn mode(self) -> SwitchMode {
        match self {
            MineSwitch::Silent => SwitchMode::Silent,
            MineSwitch::PickSilent => SwitchMode::PickSilent,
            MineSwitch::InvSwitch => SwitchMode::InvSwitch,
        }
    }
}
impl Priority {
    fn number(self) -> f64 {
        match self {
            Priority::Highest => 6.0,
            Priority::Higher => 5.0,
            Priority::High => 4.0,
            Priority::Normal => 3.0,
            Priority::Low => 2.0,
            Priority::Lower => 1.0,
            Priority::Lowest => 0.0,
            Priority::Disabled => -1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MineType {
    Cev,
    TrapCev,
    SurroundCev,
    SurroundMiner,
    AutoCity,
    AntiBurrow,
    Manual,
}

#[derive(Clone, Copy, Debug)]
struct Target {
    pos: B,
    crystal: Option<B>,
    kind: MineType,
    priority: f64,
    civ: bool,
    manual: bool,
}

/// What the other modules see of this one.
#[derive(Default)]
struct Shared {
    active: bool,
    target: Option<B>,
    progress: f64,
    /// Blocks to start, for the next frame.
    starts: Vec<B>,
}

thread_local! {
    static SHARED: RefCell<Shared> = RefCell::default();
    /// Another hotbar slot was sent, by this module or by anything else.
    static SWITCHED: Cell<bool> = const { Cell::new(false) };
}

pub fn is_active() -> bool {
    SHARED.with_borrow(|s| s.active)
}
/// `targetPos()`.
pub fn target_pos() -> Option<B> {
    SHARED.with_borrow(|s| s.target)
}
/// `getMineProgress()`: -1 without a target.
pub fn mine_progress() -> f64 {
    SHARED.with_borrow(|s| if s.target.is_some() { s.progress } else { -1.0 })
}
/// `onStart(pos)`.
pub fn start(pos: B) {
    SHARED.with_borrow_mut(|s| s.starts.push(pos));
}

/// A kind of automatic target.
struct Kind {
    priority: Setting<Priority>,
    instant: Option<Setting<bool>>,
}

struct AutoMine {
    pause_eat: Setting<bool>,
    pause_sword: Setting<bool>,
    pickaxe_switch: Setting<MineSwitch>,
    crystal_switch: Setting<MineSwitch>,
    auto_mine: Setting<bool>,
    manual_mine: Setting<bool>,
    manual_insta: Setting<bool>,
    manual_remine: Setting<bool>,
    fast_remine: Setting<bool>,
    manual_range_reset: Setting<bool>,
    reset_on_switch: Setting<bool>,
    speed: Setting<f64>,
    insta_delay: Setting<f64>,
    on_ground_check: Setting<bool>,
    effect_check: Setting<bool>,
    water_check: Setting<bool>,
    explode_speed: Setting<f64>,
    explode_time: Setting<f64>,
    cev: Kind,
    trap_cev: Kind,
    surround_cev: Kind,
    surround_miner: Kind,
    auto_city: Kind,
    explode_crystal: Setting<bool>,
    anti_burrow: Kind,
    mine_start_swing: Setting<bool>,
    mine_end_swing: Setting<bool>,
    mine_hand: Setting<swing::SwingHand>,
    place_swing: SwingSetting,
    attack_swing: SwingSetting,
    animation_exp: Setting<f64>,
    shape: Setting<ShapeMode>,
    line_start: Setting<SettingColor>,
    line_end: Setting<SettingColor>,
    side_start: Setting<SettingColor>,
    side_end: Setting<SettingColor>,

    mined_for: f64,
    target: Option<Target>,
    started: bool,
    civ_pos: Option<B>,
    enemies: Vec<EntityRef>,
    last_time: i64,
    last_place: i64,
    last_explode: i64,
    last_civ: i64,
    render: f64,
    delta: f64,
    explode_at: Vec<(B, i64)>,
    mined: bool,
    last: Option<(B, bool)>,
    held: Held,
    drawn: Option<[f64; 2]>,
}

/// The attack key held on a block, as `MultiPlayerGameMode` follows it: the start is not sent again until
/// the block would have been dug by hand and `destroyDelay` has passed.
#[derive(Default)]
struct Held {
    pos: Option<B>,
    tick: i64,
    seen: i64,
    progress: f32,
    delay: i32,
    creative: bool,
    tool: Option<ItemKey>,
    started_with: Option<ItemKey>,
}

pub fn register() {
    motion::filter_sending(|packet| {
        if matches!(packet, Out::Carried { .. }) {
            SWITCHED.set(true);
        }
        true
    });
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "auto-mine",
            "Automatically mines blocks to destroy your enemies. (BlackOut by OLEPOSSU and KassuK)",
        ),
        AutoMine::new,
    );
}

impl AutoMine {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let speed_group = settings.group("Speed");
        let explode = settings.group("Explode");
        let cev = settings.group("Cev");
        let anti_surround = settings.group("Anti Surround");
        let anti_burrow = settings.group("Anti Burrow");
        let render = settings.group("Render");
        let how = "Method of switching. InvSwitch is used in most clients.";
        let kind = |g: &SettingGroup, name, description, instant: Option<&'static str>| Kind {
            priority: g.add(Priority::setting(name, description, Priority::Normal)),
            instant: instant.map(|n| g.add(boolean(n, "Only sends 1 mine start packet for each block.", false))),
        };
        let pause_eat = pause_eat(&g);
        let pause_sword = g.add(boolean("pause-sword", "Doesn't mine while holding sword.", false));
        let surround_miner = kind(
            &anti_surround,
            "surround-miner-priority",
            "Priority of surround miner.",
            Some("instant-surround-miner"),
        );
        let auto_city = kind(
            &anti_surround,
            "auto-city-priority",
            "Priority of anti surround. Places crystal next to enemy's surround block.",
            Some("instant-auto-city"),
        );
        let start_swing =
            render.add(boolean("mine-start-swing", "Renders swing animation when starting mining.", true));
        let end_swing = render.add(boolean("mine-end-swing", "Renders swing animation when ending mining.", true));
        let (a, b) = (start_swing.clone(), end_swing.clone());
        let tint = |name, alpha| render.add(color(name, COLOR, rgba(255, 0, 0, alpha)));
        AutoMine {
            pause_eat,
            pause_sword,
            pickaxe_switch: g.add(MineSwitch::setting("pickaxe-switch-mode", how, MineSwitch::Silent)),
            crystal_switch: g.add(MineSwitch::setting("crystal-switch-mode", how, MineSwitch::Silent)),
            auto_mine: g.add(boolean("auto-mine", "Chooses blocks to mine by itself.", true)),
            manual_mine: g.add(boolean("manual-mine", "Sets target block to the block you clicked.", true)),
            manual_insta: g.add(boolean("manual-instant", "Uses civ mine when mining manually.", false)),
            manual_remine: g.add(boolean("manual-remine", "Mines the manually mined block again.", false)),
            fast_remine: g.add(boolean("fast-remine", "Calculates mining progress from last block broken.", false)),
            manual_range_reset: g.add(boolean("manual-range-reset", "Resets manual mining if out of range.", true)),
            reset_on_switch: g.add(boolean("reset-on-switch", "Resets mining when switched held item.", false)),
            speed: speed_group.add(double("speed", "Vanilla speed multiplier.", 1.0).min(0).slider(0, 2)),
            insta_delay: speed_group.add(double("instant-delay", "Delay between civ mines.", 0.5).min(0).slider(0, 1)),
            on_ground_check: speed_group.add(boolean("on-ground-check", "Mines 5x slower when not on ground.", true)),
            effect_check: speed_group.add(boolean(
                "effect-check",
                "Modifies mining speed depending on haste and mining fatigue.",
                true,
            )),
            water_check: speed_group.add(boolean("water-check", "Mines 5x slower while submerged in water.", true)),
            explode_speed: explode
                .add(double("explode-speed", "How many times to attack a crystal every second.", 2.0).min(0).slider(0, 2)),
            explode_time: explode.add(
                double("explode-time", "Tries to attack a crystal for this many seconds.", 2.0).min(0).slider(0, 10),
            ),
            cev: kind(&cev, "cev-priority", "Priority of cev.", Some("instant-cev")),
            trap_cev: kind(&cev, "trap-cev-priority", "Priority of trap cev.", Some("instant-trap-cev")),
            surround_cev: kind(&cev, "surround-cev-priority", "Priority of surround cev.", Some("instant-surround-cev")),
            surround_miner,
            auto_city,
            explode_crystal: anti_surround.add(boolean("explode-crystal", "Attacks the crystal we placed.", false)),
            anti_burrow: kind(&anti_burrow, "anti-burrow-priority", "Priority of anti burrow.", None),
            mine_start_swing: start_swing,
            mine_end_swing: end_swing,
            mine_hand: render.add(
                swing::SwingHand::setting("mine-hand", super::blackout::ui::HAND, swing::SwingHand::RealHand)
                    .visible(move || a.get() || b.get()),
            ),
            place_swing: SwingSetting::new(
                &render,
                ["place-swing", "Renders swing animation when placing a crystal.", "place-hand"],
            ),
            attack_swing: SwingSetting::new(
                &render,
                ["attack-swing", "Renders swing animation when attacking a crystal.", "attack-hand"],
            ),
            animation_exp: render.add(double("animation-exponent", "3 - 4 look cool.", 3.0).range(0, 10).slider(0, 10)),
            shape: render.add(ShapeMode::setting("shape-mode", "Which parts of render should be rendered.", ShapeMode::Both)),
            line_start: tint("line-start-color", 0),
            line_end: tint("line-end-color", 255),
            side_start: tint("side-start-color", 0),
            side_end: tint("side-end-color", 50),
            mined_for: 0.0,
            target: None,
            started: false,
            civ_pos: None,
            enemies: Vec::new(),
            last_time: 0,
            last_place: 0,
            last_explode: 0,
            last_civ: 0,
            render: 1.0,
            delta: 0.0,
            explode_at: Vec::new(),
            mined: false,
            last: None,
            held: Held::default(),
            drawn: None,
        }
    }

    /// `onStart(pos)`.
    fn on_start(&mut self, host: &dyn ClientHost, pos: B) {
        if self.target.is_some_and(|t| t.manual && t.pos == pos) {
            game::abort_destroy(pos);
            self.started = false;
            self.civ_pos = None;
            self.target = None;
            return;
        }
        if self.manual_mine.get() && world::block(host, pos) != BEDROCK {
            self.started = false;
            let civ = self.manual_insta.get();
            self.target = Some(Target { pos, crystal: None, kind: MineType::Manual, priority: 0.0, civ, manual: true });
        }
    }

    fn explode_update(&mut self, host: &dyn ClientHost) {
        let mut crystal = None;
        let limit = self.explode_time.get() * 1000.0;
        let mut kept = Vec::new();
        for (i, (pos, since)) in self.explode_at.iter().enumerate() {
            if (millis() - since) as f64 <= limit {
                kept.push((*pos, *since));
            }
            crystal = crystal_at(host, *pos);
            if crystal.is_some() {
                kept.extend_from_slice(&self.explode_at[i + 1..]);
                break;
            }
        }
        self.explode_at = kept;
        let Some(crystal) = crystal else { return };
        if self.paused(host) || !self.mined || (millis() - self.last_explode) as f64 <= 1000.0 / self.explode_speed.get() {
            return;
        }
        let Some(bb) = crystal.bounding_box(host) else { return };
        let rotates = should_rotate(RotationType::Attacking);
        if !rotates || rotation::start(host, bb, None, PRIORITY, RotationType::Attacking, ATTACKING) {
            attack(crystal.id());
            self.attack_swing.play(false);
            self.last_explode = millis();
            if rotates {
                rotation::end(ATTACKING);
            }
        }
    }

    fn paused(&self, host: &dyn ClientHost) -> bool {
        self.pause_eat.get() && player::is_using_item(host)
            || self.pause_sword.get() && inv::in_tag(host, inv::main_hand(host).as_ref(), "minecraft:swords")
    }

    fn update(&mut self, host: &mut dyn ClientHost) {
        if SWITCHED.take() && self.reset_on_switch.get() {
            self.target = self.target.filter(|t| t.manual);
            self.started = false;
        }
        let me = world::me(host);
        self.enemies = world::players(host)
            .into_iter()
            .filter(|p| Some(*p) != me && !utils::is_friend(host, *p) && world::distance_to(host, *p) < 10.0)
            .collect();
        let last = self.target.map(|t| t.pos);
        if self.target.is_some_and(|t| t.manual && self.manual_range_reset.get() && !range::in_mine_range(host, t.pos)) {
            self.target = None;
            self.started = false;
        }
        if !self.target.is_some_and(|t| t.manual) {
            self.target = self.find_target(host);
        }
        let Some(target) = self.target else { return };
        if last != Some(target.pos) {
            if self.started {
                game::abort_destroy(target.pos);
            }
            self.started = false;
        }
        if !self.started {
            self.begin(host, target);
        }
        if !self.started {
            return;
        }
        self.mined_for += self.delta * 20.0;
        if !self.paused(host)
            && self.dug(host, self.fastest_slot(host))
            && (self.civ_pos.is_none() || (millis() - self.last_civ) as f64 >= self.insta_delay.get() * 1000.0)
            && self.crystal_check(host, target)
            && world::is_solid(target.pos)
        {
            self.end(host, target);
        }
    }

    fn begin(&mut self, host: &dyn ClientHost, target: Target) {
        let rotates = rotate::start_mine_rot();
        if rotates && !rotation::start_block(host, target.pos, None, PRIORITY, RotationType::Mining, MINING) {
            return;
        }
        self.started = true;
        self.mined_for = 0.0;
        self.civ_pos = None;
        let slot = self.fastest_slot(host);
        self.render = if self.ticks(host, slot, true) == self.ticks(host, slot, false) { 2.0 } else { -2.0 };
        let dir = place_on_direction(host, target.pos).unwrap_or([0, 1, 0]);
        interact::destroy_action(target.pos, dir, 0);
        swing::mine_swing(true);
        self.mined = false;
        if self.mine_start_swing.get() {
            super::blackout::module::client_swing(self.mine_hand.get(), false);
        }
        if rotates {
            rotation::end(MINING);
        }
    }

    /// `endMine`.
    fn end(&mut self, host: &dyn ClientHost, target: Target) {
        let slot = self.fastest_slot(host);
        let ready = self.dug(host, managers::slot());
        let Some(dir) = place_on_direction(host, target.pos) else { return };
        if should_rotate(RotationType::Mining)
            && !rotation::start_block(host, target.pos, None, PRIORITY, RotationType::Mining, MINING)
        {
            return;
        }
        let mode = self.pickaxe_switch.get().mode();
        if !ready && !mode.to(host, slot) {
            return;
        }
        interact::destroy_action(target.pos, dir, 3);
        self.mined = true;
        swing::mine_swing(false);
        if self.mine_end_swing.get() {
            super::blackout::module::client_swing(self.mine_hand.get(), false);
        }
        if rotate::end_mine_rot() {
            rotation::end(MINING);
        }
        if !ready {
            mode.back(host);
        }
        if target.civ {
            self.civ_pos = Some(target.pos);
            self.last_civ = millis();
        } else {
            self.mined_for = 0.0;
            if !(target.manual && self.manual_remine.get()) {
                self.target = None;
            }
        }
    }

    /// Whether the crystal the target needs is there; places it if not.
    fn crystal_check(&mut self, host: &mut dyn ClientHost, target: Target) -> bool {
        let Some(at) = target.crystal else { return true };
        if crystal_at(host, at).is_some() {
            return true;
        }
        if world::entity_in(host, crystal_space(at), None, |e| !world::is_spectator(host, e)) {
            return false;
        }
        let placed = self.place_crystal(host, target, at);
        target.kind == MineType::AutoCity && placed
    }

    fn place_crystal(&mut self, host: &mut dyn ClientHost, target: Target, at: B) -> bool {
        if millis() - self.last_place < 250 {
            return false;
        }
        let Some(crystal) = inv::key(host, CRYSTAL) else { return false };
        let good = move |s: Option<&mod_api::ItemStack>| s.is_some_and(|s| s.item() == crystal);
        let under = below(at);
        let held = if good(inv::off_hand(host).as_ref()) {
            Some(true)
        } else {
            good(managers::stack(host).as_ref()).then_some(false)
        };
        let Some(dir) = place_on_direction(host, under) else { return false };
        let rotates = should_rotate(RotationType::Interact);
        let ready = |host: &dyn ClientHost| {
            !rotates || rotation::start_block(host, under, None, PRIORITY, RotationType::Interact, PLACING)
        };
        let mode = self.crystal_switch.get().mode();
        if mode == SwitchMode::Silent && held.is_none() && !inv::find_in_hotbar(host, &good).found() && inv::find(host, &good).found() {
            // the addon clicks with whatever is held here, and mines on
            self.last_place = millis();
            return true;
        }
        let swing = &self.place_swing;
        let placed = with_item_in(host, held, mode, &good, ready, |host, offhand| {
            use_block(host, offhand, center(under), dir, under);
            swing.play(offhand);
            if rotates {
                rotation::end(PLACING);
            }
        });
        if placed {
            self.last_place = millis();
            if target.kind != MineType::AutoCity || self.explode_crystal.get() {
                self.explode_at.retain(|e| e.0 != at);
                self.explode_at.push((at, millis()));
            }
        }
        placed
    }

    fn find_target(&self, host: &dyn ClientHost) -> Option<Target> {
        if !self.auto_mine.get() {
            return None;
        }
        let mut best: Option<Target> = None;
        type Find = fn(&AutoMine, &dyn ClientHost, &Kind) -> Option<Target>;
        let kinds: [(&Kind, Find); 6] = [
            (&self.cev, |s, h, k| s.cev_target(h, k, MineType::Cev)),
            (&self.trap_cev, |s, h, k| s.cev_target(h, k, MineType::TrapCev)),
            (&self.surround_cev, |s, h, k| s.cev_target(h, k, MineType::SurroundCev)),
            (&self.surround_miner, |s, h, k| s.surround_target(h, k, false)),
            (&self.auto_city, |s, h, k| s.surround_target(h, k, true)),
            (&self.anti_burrow, AutoMine::burrow_target),
        ];
        for (kind, find) in kinds {
            let priority = kind.priority.get().number();
            if priority >= 0.0 && best.is_none_or(|b| priority >= b.priority) {
                best = find(self, host, kind).or(best);
            }
        }
        best
    }

    /// The nearest block of `all`; the one being mined goes before any.
    fn nearest(&self, host: &dyn ClientHost, all: Vec<(B, Option<B>)>, kind: MineType, k: &Kind) -> Option<Target> {
        let civ = k.instant.as_ref().is_some_and(|i| i.get());
        let eye = player::eye(host);
        let mut closest = 1000.0;
        let mut best = None;
        for (pos, crystal) in all {
            let again = civ && self.civ_pos == Some(pos);
            let d = distance(eye, center(pos));
            let current = kind != MineType::AntiBurrow && self.target.is_some_and(|t| t.pos == pos);
            if again || current || d < closest {
                let priority = k.priority.get().number() + if again { 0.1 } else { 0.0 };
                best = Some(Target { pos, crystal, kind, priority, civ, manual: false });
                closest = d;
            }
        }
        best
    }

    /// `getCev`, `getTrapCev` and `getSurroundCev`: obsidian a crystal can stand on.
    fn cev_target(&self, host: &dyn ClientHost, k: &Kind, kind: MineType) -> Option<Target> {
        let civ = k.instant.as_ref().is_some_and(|i| i.get());
        let mut all = Vec::new();
        for p in &self.enemies {
            let at = world::position(host, *p);
            let top = p.bounding_box(host).map_or(at[1], |b| b[1][1]).floor() as i32;
            let [x, _, z] = containing(at);
            match kind {
                MineType::Cev => all.push([x, top + 1, z]),
                MineType::TrapCev => all.extend(PLANE.map(|d| offset([x, top, z], d))),
                _ => all.extend(PLANE.map(|d| offset(standing(at), d))),
            }
        }
        all.retain(|&pos| {
            let block = world::block(host, pos);
            (block == OBSIDIAN || civ && self.civ_pos == Some(pos) && world::is_air(host, pos))
                && world::block(host, above(pos)) == AIR
                && !(server::old_crystals() && world::block(host, above(above(pos))) != AIR)
                && range::in_mine_range(host, pos)
                && range::in_place_range(host, pos)
                && range::in_attack_range(host, crystal_box(above(pos)), None)
                && !blocked(host, above(pos))
        });
        self.nearest(host, all.into_iter().map(|p| (p, Some(above(p)))).collect(), kind, k)
    }

    /// `getSurroundMiner` and `getAutoCity`.
    fn surround_target(&self, host: &dyn ClientHost, k: &Kind, city: bool) -> Option<Target> {
        let civ = k.instant.as_ref().is_some_and(|i| i.get());
        let mut all = Vec::new();
        for p in &self.enemies {
            for dir in PLANE {
                let pos = offset(standing(world::position(host, *p)), dir);
                if !(civ && self.civ_pos == Some(pos)) && !world::is_solid(pos) || world::block(host, pos) == BEDROCK {
                    continue;
                }
                let next = offset(pos, dir);
                if city {
                    let under = world::block(host, below(next));
                    if world::block(host, next) != AIR
                        || server::old_crystals() && world::block(host, above(next)) != AIR
                        || under != OBSIDIAN && under != BEDROCK
                    {
                        continue;
                    }
                }
                if !range::in_mine_range(host, pos)
                    || city && (!range::in_place_range(host, below(next)) || blocked(host, next))
                {
                    continue;
                }
                all.push((pos, city.then_some(next)));
            }
        }
        self.nearest(host, all, if city { MineType::AutoCity } else { MineType::SurroundMiner }, k)
    }

    fn burrow_target(&self, host: &dyn ClientHost, k: &Kind) -> Option<Target> {
        let feet = self.enemies.iter().map(|p| standing(world::position(host, *p)));
        let all = feet
            .filter(|p| world::is_solid(*p) && world::block(host, *p) != BEDROCK && range::in_mine_range(host, *p))
            .map(|p| (p, None))
            .collect();
        self.nearest(host, all, MineType::AntiBurrow, k)
    }

    /// `miningCheck`: the block is dug with the tool in this slot.
    fn dug(&self, host: &dyn ClientHost, slot: i32) -> bool {
        self.target.is_some() && self.mined_for * self.speed.get() >= self.ticks(host, slot, true)
    }

    /// `getMineTicks`.
    fn ticks(&self, host: &dyn ClientHost, slot: i32, effects: bool) -> f64 {
        let Some(target) = self.target else { return -1.0 };
        if slot == -1 {
            return -1.0;
        }
        let hardness = world::state(host, target.pos).and_then(|s| host.block_states().destroy_speed(s)).unwrap_or(0.0);
        let time = if hardness == -1.0 {
            0.0
        } else {
            let (correct, speed) = interact::tool(slot as u8, target.pos);
            let any_tool = world::state(host, target.pos)
                .is_some_and(|s| host.block_states().requires_correct_tool(s) == Some(false));
            self.dig_speed(host, slot, speed, effects) / hardness / if correct || any_tool { 30.0 } else { 100.0 }
        };
        f64::from((1.0 / (f64::from(time) * self.speed.get())) as f32)
    }

    /// `getSpeed`.
    fn dig_speed(&self, host: &dyn ClientHost, slot: i32, mut f: f32, effects: bool) -> f32 {
        if f > 1.0 {
            let level = inv::enchantment_level(inv::stack(host, slot).as_ref(), "minecraft:efficiency") as f32;
            if level > 0.0 {
                f += level * level + 1.0;
            }
        }
        let Some(me) = motion::me().filter(|_| effects) else { return f };
        let body = me.body();
        if self.effect_check.get() {
            let level = |id| me.effect(id).map(|e| e.0);
            if let Some(haste) = level("minecraft:haste").max(level("minecraft:conduit_power")) {
                f *= 1.0 + (haste + 1) as f32 * 0.2;
            }
            if let Some(fatigue) = level("minecraft:mining_fatigue") {
                f *= 0.3f32.powi(fatigue + 1);
            }
        }
        if self.water_check.get() && body.under_water && !aqua_affinity(host) {
            f /= 5.0;
        }
        if self.on_ground_check.get() && !body.on_ground {
            f /= 5.0;
        }
        f
    }

    /// `fastestSlot`; the last slot of the inventory is left out, as in the addon.
    fn fastest_slot(&self, _host: &dyn ClientHost) -> i32 {
        let Some(target) = self.target else { return -1 };
        let end = if self.pickaxe_switch.get() == MineSwitch::Silent { 9 } else { 35 };
        let mut best = (-1, f32::MIN);
        for i in 0..end {
            let speed = interact::tool(i, target.pos).1;
            if speed > best.1 {
                best = (i32::from(i), speed);
            }
        }
        best.0
    }

    /// The two boxes' progress, for [`Behaviour::render_3d`].
    fn animate(&mut self, host: &dyn ClientHost) {
        if self.target.is_none() {
            self.drawn = None;
            return;
        }
        let slot = self.fastest_slot(host);
        let (full, plain) = (self.ticks(host, slot, true), self.ticks(host, slot, false));
        let by = if full == plain { self.delta * 2.0 } else { -self.delta * 2.0 };
        self.render = (self.render + by).clamp(-2.0, 2.0);
        let exp = self.animation_exp.get();
        let done = |ticks: f64| 1.0 - (1.0 - (self.mined_for / ticks).clamp(0.0, 1.0)).powf(exp);
        self.drawn = Some([done(plain), done(full)]);
    }
}

fn aqua_affinity(host: &dyn ClientHost) -> bool {
    world::me(host).is_some_and(|me| {
        inv::enchantment_level(mobs::equipment(host, me, EquipmentSlot::Head).as_ref(), "minecraft:aqua_affinity") > 0
    })
}

fn crystal_at(host: &dyn ClientHost, pos: B) -> Option<EntityRef> {
    utils::entities(host).into_iter().find(|e| world::is_crystal(host, *e) && containing(world::position(host, *e)) == pos)
}

/// The space a new crystal needs.
fn crystal_space(pos: B) -> [P; 2] {
    block_box(pos, if server::cc() { 1.0 } else { 2.0 })
}

fn blocked(host: &dyn ClientHost, pos: B) -> bool {
    world::entity_in(host, crystal_space(pos), None, |e| utils::is_player(host, e) && !world::is_spectator(host, e))
}

fn mix(start: Color, end: Color, d: f64, alpha: f64) -> Color {
    let lerp = |a: i32, b: i32, by: f64| ((f64::from(a) + f64::from(b - a) * d) * by + 0.5).floor() as i32;
    rgba(lerp(start.r, end.r, 1.0), lerp(start.g, end.g, 1.0), lerp(start.b, end.b, 1.0), lerp(start.a, end.a, alpha))
}

impl Behaviour for AutoMine {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.target = None;
        self.mined_for = 0.0;
        self.started = false;
        self.last_time = millis();
        self.civ_pos = None;
        SWITCHED.set(false);
        SHARED.set(Shared { active: true, ..Shared::default() });
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        SHARED.set(Shared::default());
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.held.tick += 1;
        self.held.creative = interact::is_creative(host);
        self.held.tool = inv::main_hand(host).map(|s| s.item());
        if self.held.delay > 0 {
            self.held.delay -= 1;
        } else if let Some(pos) = self.held.pos.filter(|_| self.held.seen + 1 >= self.held.tick) {
            self.held.progress += interact::break_delta(inv::selected(host) as u8, pos);
            if self.held.progress >= 1.0 {
                // the block stays the one being dug: it is not started again until the key is let go
                self.held.progress = 0.0;
                self.held.delay = 5;
            }
        }
    }

    /// The start packet of the player's own mining goes to `onStart` instead.
    fn start_breaking(&mut self, _m: &Module, pos: B, _face: B, _breakable: bool) -> bool {
        if self.held.creative {
            return false;
        }
        // vanilla's own dig, which this takes the place of, swings each tick
        game::attack_swing(false, game::SwingMode::Both);
        let still = self.held.seen + 1 >= self.held.tick;
        self.held.seen = self.held.tick;
        let same = self.held.pos == Some(pos) && self.held.started_with == self.held.tool;
        if still && (same || self.held.delay > 0) {
            return true;
        }
        self.held.pos = Some(pos);
        self.held.started_with = self.held.tool;
        self.held.progress = 0.0;
        self.held.delay = 0;
        start(pos);
        true
    }

    fn frame(&mut self, _m: &Module, host: &mut dyn ClientHost, _frame: Frame) {
        for pos in SHARED.with_borrow_mut(|s| std::mem::take(&mut s.starts)) {
            self.on_start(host, pos);
        }
        self.last = self.target.map(|t| {
            let solid = world::is_solid(t.pos);
            let again = t.manual && self.manual_remine.get() && !self.fast_remine.get();
            if again && self.last == Some((t.pos, false)) && solid {
                self.started = false;
            }
            (t.pos, solid)
        });
        self.delta = (millis() - self.last_time) as f64 / 1000.0;
        self.last_time = millis();
        self.update(host);
        self.explode_update(host);
        self.animate(host);
        let progress = self.mined_for / self.ticks(host, self.fastest_slot(host), true);
        let target = self.target.map(|t| t.pos);
        SHARED.with_borrow_mut(|s| {
            s.target = target;
            s.progress = progress;
        });
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let (Some(target), Some(done)) = (self.target, self.drawn) else { return };
        let mut r = Renderer3D::default();
        let middle = center(target.pos);
        for (p, alpha) in [(done[0], self.render.clamp(0.0, 1.0)), (done[1], (-self.render).clamp(0.0, 1.0))] {
            r.boxed(
                middle.map(|c| c - p / 2.0),
                middle.map(|c| c + p / 2.0),
                mix(self.side_start.get(), self.side_end.get(), p, alpha),
                mix(self.line_start.get(), self.line_end.get(), p, alpha),
                self.shape.get(),
                0,
            );
        }
        r.flush(&mut *event.draw);
    }
}
