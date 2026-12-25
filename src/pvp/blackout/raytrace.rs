//! `RaytraceSettings`.
use super::geometry::{B, Bb, P, add, bottom, center, corner};
use super::{GlobalSettings, world};
use crate::pvp::CATEGORY;
use meteor_client::module::Info;
use meteor_client::player::{self, DIRECTIONS};
use meteor_client::settings::{Setting, boolean, double};
use mod_api::ClientHost;
use std::cell::OnceCell;
use std::rc::Rc;

meteor_client::meteor_enum! {
    pub enum PlaceTrace {
        SinglePoint => "SinglePoint", DoublePoint => "DoublePoint", Sides => "Sides", Exposure => "Exposure", Any => "Any"
    }
}
meteor_client::meteor_enum! {
    pub enum AttackTrace { SinglePoint => "SinglePoint", DoublePoint => "DoublePoint", Exposure => "Exposure", Any => "Any" }
}

struct Raytrace {
    place: Setting<bool>,
    place_mode: Setting<PlaceTrace>,
    place_height: [Setting<f64>; 3],
    exposure: Setting<f64>,
    attack: Setting<bool>,
    attack_mode: Setting<AttackTrace>,
    attack_height: [Setting<f64>; 3],
    attack_exposure: Setting<f64>,
}

thread_local! {
    static SETTINGS: OnceCell<Rc<Raytrace>> = const { OnceCell::new() };
}

const ABOVE: &str = "Raytraces to x blocks above the bottom.";

pub fn register() {
    meteor_client::modules::add(Info::new(CATEGORY, "raytrace", "Global raytrace settings for every blackout module. (BlackOut)"), |settings| {
        let g = settings.group("Placing");
        let place = g.add(boolean("place-traces", "Raytraces when placing.", false));
        let on = place.clone();
        let place_mode = g.add(PlaceTrace::setting("place-mode", "Place trace mode.", PlaceTrace::SinglePoint).visible(move || on.get()));
        let is = |m: PlaceTrace| {
            let (on, mode) = (place.clone(), place_mode.clone());
            move || mode.get() == m && on.get()
        };
        let place_height = [
            g.add(double("place-height", ABOVE, 0.5).slider(-2, 2).visible(is(PlaceTrace::SinglePoint))),
            g.add(double("place-height-1", ABOVE, 0.25).slider(-2, 1.5).visible(is(PlaceTrace::DoublePoint))),
            g.add(double("place-height-2", ABOVE, 0.75).slider(-2, 2).visible(is(PlaceTrace::DoublePoint))),
        ];
        let exposure = g.add(
            double("place-exposure", "How many % of the block should be seen.", 50.0)
                .range(0, 100)
                .slider(0, 100)
                .visible(is(PlaceTrace::Exposure)),
        );
        let g = settings.group("Attacking");
        let attack = g.add(boolean("attack-traces", "Raytraces when attacking.", false));
        let on = attack.clone();
        let attack_mode =
            g.add(AttackTrace::setting("attack-mode", "Attack trace mode.", AttackTrace::SinglePoint).visible(move || on.get()));
        let is = |m: AttackTrace| {
            let (on, mode) = (attack.clone(), attack_mode.clone());
            move || mode.get() == m && on.get()
        };
        let attack_height = [
            g.add(double("attack-height", ABOVE, 1.5).slider(-2, 2).visible(is(AttackTrace::SinglePoint))),
            g.add(double("attack-height-1", ABOVE, 0.5).slider(-2, 2).visible(is(AttackTrace::DoublePoint))),
            g.add(double("attack-height-2", ABOVE, 0.5).slider(-2, 2).visible(is(AttackTrace::DoublePoint))),
        ];
        let attack_exposure = g.add(
            double("attack-exposure", "How many % of the entity should be seen.", 50.0)
                .range(0, 100)
                .slider(0, 100)
                .visible(is(AttackTrace::Exposure)),
        );
        let all = Raytrace { place, place_mode, place_height, exposure, attack, attack_mode, attack_height, attack_exposure };
        SETTINGS.with(|s| _ = s.set(Rc::new(all)));
        GlobalSettings
    });
}

fn settings() -> Rc<Raytrace> {
    SETTINGS.with(|s| s.get().expect("registered").clone())
}

/// The 27 points of the two modes that count.
fn points() -> impl Iterator<Item = [f64; 3]> {
    (0..27).map(|i| [i / 9, i / 3 % 3, i % 3].map(f64::from))
}

/// `SettingUtils.placeTrace`: true while place traces are off.
pub fn can_place(host: &dyn ClientHost, pos: B) -> bool {
    let s = settings();
    if !s.place.get() {
        return true;
    }
    let eye = player::eye(host);
    let sees = |to: P| world::raycast(host, eye, to).0 == pos;
    let at = |height: &Setting<f64>| add(bottom(pos), [0.0, height.get(), 0.0]);
    let seen = || points().filter(|p| sees(add(corner(pos), p.map(|c| 0.1 + c * 0.4))));
    match s.place_mode.get() {
        PlaceTrace::SinglePoint => sees(at(&s.place_height[0])),
        PlaceTrace::DoublePoint => sees(at(&s.place_height[1])) || sees(at(&s.place_height[2])),
        PlaceTrace::Sides => DIRECTIONS.iter().any(|d| sees(add(center(pos), d.map(|c| f64::from(c) / 2.0)))),
        PlaceTrace::Exposure => enough(seen().count(), s.exposure.get()),
        PlaceTrace::Any => seen().next().is_some(),
    }
}

fn enough(hit: usize, percent: f64) -> bool {
    hit > 0 && hit as f64 >= percent / 100.0 * 27.0
}

/// `SettingUtils.attackTrace`.
pub fn can_attack(host: &dyn ClientHost, bb: Bb) -> bool {
    let s = settings();
    if !s.attack.get() {
        return true;
    }
    let eye = player::eye(host);
    let sees = |to: P| !world::raycast(host, eye, to).1;
    let [lo, hi] = bb;
    let at = |height: &Setting<f64>| [(lo[0] + hi[0]) / 2.0, lo[1] + height.get(), (lo[2] + hi[2]) / 2.0];
    let inner = |p: P| {
        let from = [0.1, 0.0, 0.1];
        std::array::from_fn(|i| lo[i] + from[i] + p[i] / 2.0 * (hi[i] - lo[i] - 0.1 - from[i]))
    };
    let seen = || points().filter(|p| sees(inner(*p)));
    match s.attack_mode.get() {
        AttackTrace::SinglePoint => sees(at(&s.attack_height[0])),
        AttackTrace::DoublePoint => sees(at(&s.attack_height[1])) || sees(at(&s.attack_height[2])),
        AttackTrace::Exposure => enough(seen().count(), s.attack_exposure.get()),
        AttackTrace::Any => seen().next().is_some(),
    }
}
