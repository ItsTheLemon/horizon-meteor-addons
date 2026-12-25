//! `RangeSettings`.
use super::geometry::{B, Bb, P, add, bottom, closest, distance, feet, middle, rad_angle};
use super::{GlobalSettings, raytrace, world};
use crate::pvp::CATEGORY;
use meteor_client::module::Info;
use meteor_client::player;
use meteor_client::settings::{Def, Setting, SettingGroup, boolean, double};
use mod_api::ClientHost;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;

meteor_client::meteor_enum! {
    pub enum FromMode { Eyes => "Eyes", Middle => "Middle", Feet => "Feet" }
}
meteor_client::meteor_enum! {
    pub enum BlockMode { Ncp => "NCP", Height => "Height", Vanilla => "Vanilla", CustomBox => "CustomBox" }
}
meteor_client::meteor_enum! {
    pub enum AttackMode {
        Ncp => "NCP", UpdatedNcp => "UpdatedNCP", Height => "Height", Vanilla => "Vanilla", Middle => "Middle", CustomBox => "CustomBox"
    }
}

/// The ranges for placing and for mining.
struct Blocks {
    range: Setting<f64>,
    walls: Setting<f64>,
    from: Setting<FromMode>,
    mode: Setting<BlockMode>,
    width: Setting<f64>,
    height: Setting<f64>,
    from_bottom: Setting<f64>,
}

struct Attack {
    range: Setting<f64>,
    walls: Setting<f64>,
    reduce: Setting<bool>,
    reduce_amount: Setting<f64>,
    reduce_step: Setting<f64>,
    from: Setting<FromMode>,
    mode: Setting<AttackMode>,
    width: Setting<f64>,
    height: Setting<f64>,
    from_feet: Setting<f64>,
}

struct Range {
    place: Blocks,
    attack: Attack,
    mining: Blocks,
    multi: Cell<f64>,
}

thread_local! {
    static SETTINGS: OnceCell<Rc<Range>> = const { OnceCell::new() };
}

fn reach(name: &'static str, description: &'static str, default: f64) -> Def<f64> {
    double(name, description, default).range(0, 6).slider(0, 6)
}

fn size(g: &SettingGroup, name: &'static str, description: &'static str, default: f64, shown: impl Fn() -> bool + 'static) -> Setting<f64> {
    g.add(double(name, description, default).min(0).slider(0, 3).visible(shown))
}

const WIDE: &str = "How wide should the box be for closest range.";
const TALL: &str = "How tall should the box be for closest range.";

pub fn register() {
    meteor_client::modules::add(Info::new(CATEGORY, "range", "Global range settings for every blackout module. (BlackOut)"), |settings| {
        let g = settings.group("Placing");
        let place = {
            let range = g.add(reach("place-range", "Range for placing.", 5.2));
            let walls = g.add(reach("place-range-walls", "Range for placing behind blocks.", 5.2));
            let from = g.add(FromMode::setting("place-range-from", "Where to calculate place ranges from.", FromMode::Eyes));
            let mode = g.add(BlockMode::setting("place-range-mode", "Where to calculate place ranges from.", BlockMode::Ncp));
            let is = |m: BlockMode| {
                let mode = mode.clone();
                move || mode.get() == m
            };
            Blocks {
                width: size(&g, "block-width", WIDE, 2.0, is(BlockMode::CustomBox)),
                height: size(&g, "block-height", TALL, 2.0, is(BlockMode::CustomBox)),
                from_bottom: g.add(
                    double("place-height", "The height to calculate ranges from.", 0.5).slider(0, 1).visible(is(BlockMode::Height)),
                ),
                range,
                walls,
                from,
                mode,
            }
        };
        let g = settings.group("Attacking");
        let attack = {
            let range = g.add(reach("attack-range", "Range for attacking entities.", 4.8));
            let walls = g.add(reach("attack-range-walls", "Range for attacking entities behind blocks.", 4.8));
            let reduce = g.add(boolean(
                "reduce",
                "Reduces range on every hit by reduce step until it reaches (range - reduce amount).",
                false,
            ));
            let on = || {
                let reduce = reduce.clone();
                move || reduce.get()
            };
            let reduce_amount = g.add(reach("reduce-amount", "Check description from 'Reduce' setting.", 0.8).visible(on()));
            let reduce_step = g.add(reach("reduce-step", "Check description from 'Reduce' setting.", 0.14).visible(on()));
            let from = g.add(FromMode::setting("attack-range-from", "Where to calculate ranges from.", FromMode::Eyes));
            let mode = g.add(AttackMode::setting("attack-range-mode", "Where to calculate ranges from.", AttackMode::Ncp));
            let is = |m: AttackMode| {
                let mode = mode.clone();
                move || mode.get() == m
            };
            Attack {
                width: size(&g, "closest-attack-width", WIDE, 1.0, is(AttackMode::CustomBox)),
                height: size(&g, "closest-attack-height", TALL, 1.0, is(AttackMode::CustomBox)),
                from_feet: g.add(
                    double("attack-height", "The height above feet to calculate ranges from.", 1.0)
                        .slider(-2, 2)
                        .visible(is(AttackMode::Height)),
                ),
                range,
                walls,
                reduce,
                reduce_amount,
                reduce_step,
                from,
                mode,
            }
        };
        let g = settings.group("Mining");
        let mining = {
            let range = g.add(reach("mining-range", "Range for mining blocks.", 4.8));
            let walls = g.add(reach("mining-range-walls", "Range for mining blocks behind other blocks.", 4.8));
            let from = g.add(FromMode::setting("mining-range-from", "Where to calculate mining ranges from.", FromMode::Eyes));
            let mode = g.add(BlockMode::setting("mining-range-mode", "Where to calculate mining ranges from.", BlockMode::Ncp));
            let is = |m: BlockMode| {
                let mode = mode.clone();
                move || mode.get() == m
            };
            Blocks {
                width: size(&g, "closest-mining-width", WIDE, 1.0, is(BlockMode::CustomBox)),
                height: size(&g, "closest-mining-height", TALL, 1.0, is(BlockMode::CustomBox)),
                from_bottom: g.add(
                    double("mining-height", "The height above block bottom to calculate ranges from.", 0.5)
                        .slider(0, 1)
                        .visible(is(BlockMode::Height)),
                ),
                range,
                walls,
                from,
                mode,
            }
        };
        SETTINGS.with(|s| _ = s.set(Rc::new(Range { place, attack, mining, multi: Cell::new(0.0) })));
        GlobalSettings
    });
}

fn settings() -> Rc<Range> {
    SETTINGS.with(|s| s.get().expect("registered").clone())
}

impl Blocks {
    fn start(&self, host: &dyn ClientHost) -> P {
        match self.from.get() {
            FromMode::Eyes => player::eye(host),
            FromMode::Middle => middle(world::my_box(host)),
            FromMode::Feet => player::position(host),
        }
    }
    fn to(&self, host: &dyn ClientHost, pos: B, from: P) -> f64 {
        let feet = bottom(pos);
        let near = |width: f64, height: f64| closest(player::eye(host), feet, width, height);
        distance(
            from,
            match self.mode.get() {
                BlockMode::Ncp => add(feet, [0.0, 0.5, 0.0]),
                BlockMode::Height => add(feet, [0.0, self.from_bottom.get(), 0.0]),
                BlockMode::Vanilla => near(1.0, 1.0),
                BlockMode::CustomBox => near(self.width.get(), self.height.get()),
            },
        )
    }
    fn reaches(&self, host: &dyn ClientHost, pos: B, dist: f64) -> bool {
        dist <= if raytrace::can_place(host, pos) { self.range.get() } else { self.walls.get() }
    }
    fn furthest(&self) -> f64 {
        self.range.get().max(self.walls.get())
    }
}

/// `max(getPlaceRange(), getPlaceWallsRange())`.
pub fn place_range() -> f64 {
    settings().place.furthest()
}
pub fn mine_range() -> f64 {
    settings().mining.furthest()
}
pub fn place_range_to(host: &dyn ClientHost, pos: B, from: Option<P>) -> f64 {
    let s = settings();
    s.place.to(host, pos, from.unwrap_or_else(|| s.place.start(host)))
}
pub fn in_place_range(host: &dyn ClientHost, pos: B) -> bool {
    in_place_range_from(host, pos, None)
}
pub fn in_place_range_from(host: &dyn ClientHost, pos: B, from: Option<P>) -> bool {
    settings().place.reaches(host, pos, place_range_to(host, pos, from))
}
pub fn in_place_range_no_trace(host: &dyn ClientHost, pos: B, from: Option<P>) -> bool {
    place_range_to(host, pos, from) <= place_range()
}
pub fn mine_range_to(host: &dyn ClientHost, pos: B) -> f64 {
    let s = settings();
    let mut from = s.mining.start(host);
    if s.mining.from.get() == FromMode::Middle {
        // the addon takes x for z here
        from[2] = from[0];
    }
    s.mining.to(host, pos, from)
}
pub fn in_mine_range(host: &dyn ClientHost, pos: B) -> bool {
    settings().mining.reaches(host, pos, mine_range_to(host, pos))
}
pub fn in_mine_range_no_trace(host: &dyn ClientHost, pos: B) -> bool {
    mine_range_to(host, pos) <= mine_range()
}

/// `inAttackRange(box, from)`; `from` is a place for the player's feet.
pub fn in_attack_range(host: &dyn ClientHost, bb: Bb, from: Option<P>) -> bool {
    let s = settings();
    if raytrace::can_attack(host, bb) {
        attack_range_to(host, bb, feet(bb), from, true) < s.attack.range.get()
    } else {
        attack_range_to(host, bb, feet(bb), from, false) < s.attack.walls.get()
    }
}
pub fn in_attack_range_no_trace(host: &dyn ClientHost, bb: Bb, feet: P, from: Option<P>) -> bool {
    let s = settings();
    attack_range_to(host, bb, feet, from, true) <= s.attack.range.get().max(s.attack.walls.get())
}

pub fn attack_range_to(host: &dyn ClientHost, bb: Bb, feet: P, from: Option<P>, count_reduce: bool) -> f64 {
    let s = settings();
    let a = &s.attack;
    let eye = player::eye(host);
    let from = match (from, a.from.get()) {
        (None, FromMode::Eyes) => eye,
        (None, FromMode::Middle) => middle(world::my_box(host)),
        (None, FromMode::Feet) => player::position(host),
        (Some(p), FromMode::Eyes) => add(p, [0.0, world::eye_height(host), 0.0]),
        (Some(p), FromMode::Middle) => add(p, [0.0, world::eye_height(host) / 2.0, 0.0]),
        (Some(p), FromMode::Feet) => p,
    };
    let (wide, tall) = ((bb[0][0] - bb[1][0]).abs(), (bb[0][1] - bb[1][1]).abs());
    let level = || [feet[0], from[1].max(bb[0][1]).min(bb[1][1]), feet[2]];
    let dist = match a.mode.get() {
        AttackMode::Height => distance(from, add(feet, [0.0, a.from_feet.get(), 0.0])),
        AttackMode::Ncp => distance(from, level()),
        AttackMode::Vanilla => distance(from, closest(eye, feet, wide, tall)),
        AttackMode::Middle => distance(from, middle(bb)),
        AttackMode::CustomBox => distance(from, closest(eye, feet, wide * a.width.get(), tall * a.height.get())),
        AttackMode::UpdatedNcp => distance(from, level()) - from_center(wide / 2.0, feet, from),
    };
    dist * if count_reduce && a.reduce.get() { s.multi.get() } else { 1.0 }
}

/// `getDistFromCenter`.
fn from_center(half: f64, feet: P, from: P) -> f64 {
    let d = [from[0] - feet[0], from[2] - feet[2]];
    if d == [0.0, 0.0] || (d[0] * d[0] + d[1] * d[1]).sqrt() < half * std::f64::consts::SQRT_2 {
        return 0.0;
    }
    let side = if d[1] > 0.0 {
        [0.0, half]
    } else if d[1] < 0.0 {
        [0.0, -half]
    } else if d[0] > 0.0 {
        [half, 0.0]
    } else {
        [-half, 0.0]
    };
    let mut angle = rad_angle(d, side);
    if angle > std::f64::consts::FRAC_PI_4 {
        angle = std::f64::consts::FRAC_PI_2 - angle;
    }
    if (0.0..=std::f64::consts::FRAC_PI_4).contains(&angle) { half / angle.cos() } else { 0.0 }
}

/// `registerAttack`, for `Reduce`.
pub fn register_attack(host: &dyn ClientHost, bb: Bb) {
    let s = settings();
    let (a, step) = (&s.attack, s.attack.reduce_step.get());
    let range = a.range.get();
    s.multi.set(if attack_range_to(host, bb, feet(bb), None, false) <= range - a.reduce_amount.get() {
        (s.multi.get() + step).min(1.0)
    } else {
        (s.multi.get() - step).max((range - step / range) / range)
    });
}
