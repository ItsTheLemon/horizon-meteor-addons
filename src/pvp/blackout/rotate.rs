//! `RotationSettings`.
use super::geometry::{Bb, P, add, contains, distance, middle, pitch_to, yaw_angle, yaw_to};
use super::{GlobalSettings, rotation, world};
use crate::pvp::CATEGORY;
use meteor_client::module::Info;
use meteor_client::settings::{Setting, SettingGroup, boolean, double, int};
use meteor_client::utils::random;
use mod_api::ClientHost;
use std::cell::OnceCell;
use std::rc::Rc;

meteor_client::meteor_enum! {
    pub enum MiningRotation { Start => "Start", End => "End", Double => "Double" }
}
meteor_client::meteor_enum! {
    pub enum Check { Raytrace => "Raytrace", StrictRaytrace => "StrictRaytrace", Angle => "Angle" }
}

/// `RotationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotationType {
    Interact,
    BlockPlace,
    Attacking,
    Mining,
    Use,
}

/// The settings of one type.
struct Kind {
    rotate: Setting<bool>,
    time: Setting<f64>,
    mode: Setting<Check>,
    yaw: Setting<f64>,
    pitch: Setting<f64>,
    memory: Setting<i32>,
}

struct Rotate {
    vanilla: Setting<bool>,
    yaw_step: Setting<f64>,
    pitch_step: Setting<f64>,
    yaw_random: Setting<f64>,
    pitch_random: Setting<f64>,
    interact: Kind,
    block: Kind,
    mine: Kind,
    mine_timing: Setting<MiningRotation>,
    attack: Kind,
    use_time: Setting<f64>,
}

thread_local! {
    static SETTINGS: OnceCell<Rc<Rotate>> = const { OnceCell::new() };
}

const TIME: &str = "Keeps the rotation for x seconds after ending.";

/// The names of a type's settings, and what its `Rotate` says.
fn kind(g: &SettingGroup, names: [&'static str; 6], rotates: &'static str) -> Kind {
    let rotate = g.add(boolean(names[0], rotates, false));
    let time = g.add(double(names[1], TIME, 0.5).min(0).slider(0, 1));
    let mode = g.add(Check::setting(names[2], "How to tell that the rotation is good enough.", Check::Raytrace));
    let angle = || {
        let mode = mode.clone();
        move || mode.get() == Check::Angle
    };
    let yaw = "Accepts rotation if yaw angle to target is under this.";
    let pitch = "Accepts rotation if pitch angle to target is under this.";
    Kind {
        yaw: g.add(double(names[3], yaw, 90.0).range(0, 180).slider(0, 180).visible(angle())),
        pitch: g.add(double(names[4], pitch, 45.0).range(0, 180).slider(0, 180).visible(angle())),
        memory: g.add(int(names[5], "Accepts rotation if looked at it x packets earlier.", 1).range(1, 20).slider(1, 20)),
        rotate,
        time,
        mode,
    }
}

pub fn register() {
    meteor_client::modules::add(Info::new(CATEGORY, "rotate", "Global rotation settings for every blackout module. (BlackOut)"), |settings| {
        let g = settings.default_group();
        let step = |name, what, default: f64| g.add(double(name, what, default).range(0, 180).slider(0, 180));
        let vanilla = g.add(boolean("vanilla-rotation", "Turns your head.", false));
        let yaw_step = step("yaw-step", "How many yaw degrees should be rotated each packet.", 90.0);
        let pitch_step = step("pitch-step", "How many pitch degrees should be rotated each packet.", 45.0);
        let random = |name, what| g.add(double(name, what, 1.0).min(0).slider(0, 10));
        let yaw_random = random("yaw-randomization", "Changes the yaw step by up to this much each time.");
        let pitch_random = random("pitch-randomization", "Changes the pitch step by up to this much each time.");
        let all = Rotate {
            vanilla,
            yaw_step,
            pitch_step,
            yaw_random,
            pitch_random,
            interact: kind(
                &settings.group("Interact"),
                ["interact-rotate", "interact-rotation-time", "interact-rotation-mode", "interact-yaw-angle", "interact-pitch-angle", "interact-memory"],
                "Rotates when interacting with a block",
            ),
            block: kind(
                &settings.group("Block Place"),
                [
                    "block-place-rotate",
                    "block-place-rotation-time",
                    "block-place-rotation-mode",
                    "block-place-yaw-angle",
                    "block-place-pitch-angle",
                    "block-place-memory",
                ],
                "Rotates when placing a block",
            ),
            mine: kind(
                &settings.group("Mining"),
                ["mining-rotate", "mining-rotation-time", "mining-rotation-mode", "mining-yaw-angle", "mining-pitch-angle", "mining-memory"],
                "Rotates when mining a block",
            ),
            mine_timing: settings.group("Mining").add(MiningRotation::setting(
                "mining-rotate-timing",
                "When to rotate to the mined block.",
                MiningRotation::End,
            )),
            attack: kind(
                &settings.group("Attack"),
                ["attack-rotate", "attack-rotation-time", "attack-rotation-mode", "attack-yaw-angle", "attack-pitch-angle", "attack-memory"],
                "Rotates when attacking an entity",
            ),
            use_time: settings.group("Use").add(double("use-rotation-time", TIME, 0.5).min(0).slider(0, 1)),
        };
        SETTINGS.with(|s| _ = s.set(Rc::new(all)));
        GlobalSettings
    });
}

fn settings() -> Rc<Rotate> {
    SETTINGS.with(|s| s.get().expect("registered").clone())
}

impl Rotate {
    fn of(&self, kind: RotationType) -> Option<&Kind> {
        match kind {
            RotationType::Interact => Some(&self.interact),
            RotationType::BlockPlace => Some(&self.block),
            RotationType::Attacking => Some(&self.attack),
            RotationType::Mining => Some(&self.mine),
            RotationType::Use => None,
        }
    }
}

pub fn vanilla() -> bool {
    settings().vanilla.get()
}
pub fn should_rotate(kind: RotationType) -> bool {
    settings().of(kind).is_none_or(|k| k.rotate.get())
}
pub fn mode(kind: RotationType) -> Option<Check> {
    settings().of(kind).map(|k| k.mode.get())
}
pub fn time(kind: RotationType) -> f64 {
    let s = settings();
    s.of(kind).map_or(&s.use_time, |k| &k.time).get()
}
/// `yawStep(type)` and `pitchStep(type)`.
pub fn steps(kind: RotationType) -> [f64; 2] {
    if kind == RotationType::Use {
        return [42069.0; 2];
    }
    let s = settings();
    let around = |step: &Setting<f64>, by: &Setting<f64>| step.get() + (random() - 0.5) * 2.0 * by.get();
    [around(&s.yaw_step, &s.yaw_random), around(&s.pitch_step, &s.pitch_random)]
}
pub fn start_mine_rot() -> bool {
    let s = settings();
    s.mine.rotate.get() && s.mine_timing.get() != MiningRotation::End
}
pub fn end_mine_rot() -> bool {
    let s = settings();
    s.mine.rotate.get() && s.mine_timing.get() != MiningRotation::Start
}

/// `rotationCheck`: one of the last looks the server knows was at the box.
pub fn check(host: &dyn ClientHost, bb: Bb, kind: RotationType) -> bool {
    let s = settings();
    let Some(k) = s.of(kind) else { return false };
    let mode = k.mode.get();
    rotation::history(k.memory.get().max(0) as usize).into_iter().any(|r| match mode {
        Check::Raytrace => looks_at(r.eye, r.yaw, r.pitch, bb),
        Check::StrictRaytrace => world::ncp_raytrace(host, r.eye, ahead(r.eye, r.yaw, r.pitch, 7.0), bb),
        Check::Angle => {
            yaw_angle(r.yaw, yaw_to(r.eye, middle(bb))) <= k.yaw.get() && (r.pitch - pitch_to(r.eye, middle(bb))).abs() <= k.pitch.get()
        }
    })
}

fn ahead(eye: P, yaw: f64, pitch: f64, range: f64) -> P {
    let (yaw, pitch) = ((yaw + 90.0).to_radians(), pitch.to_radians());
    let flat = pitch.cos().abs();
    add(eye, [range * yaw.cos() * flat, range * -pitch.sin(), range * yaw.sin() * flat])
}

/// `raytraceCheck`.
fn looks_at(eye: P, yaw: f64, pitch: f64, bb: Bb) -> bool {
    let end = ahead(eye, yaw, pitch, distance(eye, middle(bb)) + 3.0);
    let mut i = 0.0f32;
    while i < 1.0 {
        if contains(bb, std::array::from_fn(|a| eye[a] + (end[a] - eye[a]) * f64::from(i))) {
            return true;
        }
        i += 0.01;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_south_finds_the_block_there() {
        let bb = [[-0.5, 0.0, 3.0], [0.5, 1.0, 4.0]];
        assert!(looks_at([0.0, 0.5, 0.0], 0.0, 0.0, bb));
        assert!(!looks_at([0.0, 0.5, 0.0], 90.0, 0.0, bb));
        assert!(!looks_at([0.0, 0.5, 0.0], 0.0, 45.0, bb));
    }
}
