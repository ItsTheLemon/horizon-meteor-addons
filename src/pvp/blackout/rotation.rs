//! `RotationManager`: where the server is made to think the player looks.
use super::geometry::{Bb, P, add, distance, middle, next_pitch, next_yaw, pitch_to, yaw_angle, yaw_to};
use super::rotate::{self, Check, RotationType};
use super::{managers, world};
use meteor_client::module::Frame;
use meteor_client::motion::{Me, Move, Out};
use meteor_client::utils::random;
use meteor_client::{game, player};
use mod_api::ClientHost;
use std::cell::RefCell;

/// `Objects.hash(name + "placing")`: who turned the head last.
pub type Key = &'static str;

#[derive(Clone, Copy)]
enum Target {
    Box { bb: Bb, at: P, kind: RotationType },
    Angle { yaw: f64, pitch: f64, kind: RotationType },
}

/// One look the server was told of, and the eyes it was from.
#[derive(Clone, Copy)]
pub struct Look {
    pub yaw: f64,
    pub pitch: f64,
    pub eye: P,
}

struct State {
    target: Option<Target>,
    timer: f64,
    prev: [f32; 2],
    current: [f32; 2],
    last: [f32; 2],
    priority: f64,
    unsent: bool,
    history: Vec<Look>,
    key: Key,
}

const NOBODY: f64 = 1000.0;

thread_local! {
    static STATE: RefCell<State> = const {
        RefCell::new(State {
            target: None,
            timer: 0.0,
            prev: [0.0; 2],
            current: [0.0; 2],
            last: [0.0; 2],
            priority: NOBODY,
            unsent: false,
            history: Vec::new(),
            key: "",
        })
    };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(f)
}

/// `lastDir`: the look the server has.
pub fn last() -> [f32; 2] {
    with(|s| s.last)
}
pub fn history(n: usize) -> Vec<Look> {
    with(|s| s.history.iter().take(n).copied().collect())
}

pub fn tick_pre() {
    with(|s| {
        s.prev = s.current;
        s.current = s.last;
    });
}

pub fn frame(frame: Frame) {
    let turn = with(|s| {
        s.timer -= frame.delta;
        if s.timer > 0.0 && s.target.is_some() {
            return Some((s.prev, s.current));
        }
        s.target = None;
        s.priority = NOBODY;
        None
    });
    if let Some((prev, current)) = turn.filter(|_| rotate::vanilla()) {
        let yaw = prev[0] + frame.partial * super::geometry::wrap(f64::from(current[0] - prev[0])) as f32;
        game::set_look([yaw, prev[1] + frame.partial * (current[1] - prev[1])]);
    }
}

pub fn send_movement(me: Me, pre: bool) {
    if pre {
        with(|s| s.unsent = true);
    } else if with(|s| s.unsent) {
        if let Some(Some(rot)) = next(me, me.body().pos) {
            me.send(Out::Move(Move { pos: None, rot: Some(rot), on_ground: managers::on_ground(), h_collision: false }));
        }
    }
}

/// `onFull`, `onPositionOnGround`, `onLookAndOnGround` and `onOnlyOnground`.
pub fn send_position(me: Me, packet: Move) -> Option<Move> {
    with(|s| s.unsent = false);
    let Some(rot) = next(me, packet.pos.unwrap_or_else(|| me.body().pos)) else { return Some(packet) };
    let replaced = Move { rot, h_collision: false, ..packet };
    match (packet.pos, packet.rot, rot) {
        (_, _, Some(_)) | (Some(_), Some(_), None) => Some(replaced),
        (None, Some(_), None) => (packet.on_ground != managers::on_ground()).then_some(replaced),
        (_, None, None) => Some(packet),
    }
}

/// `updateShouldRotate` and `updateNextRotation`: `None` while nothing turns the head, else the next look
/// if it is another one than the last.
fn next(me: Me, feet: P) -> Option<Option<[f32; 2]>> {
    let (target, last) = with(|s| (s.target.filter(|_| s.timer > 0.0), s.last));
    let host = &*me.host();
    let (yaw, pitch, kind) = match target? {
        Target::Box { bb, at, kind } => {
            let eye = add(feet, [0.0, world::eye_height(host), 0.0]);
            let to = target_point(host, bb, at, kind);
            (yaw_to(eye, to), pitch_to(eye, to), kind)
        }
        Target::Angle { yaw, pitch, kind } => (yaw, pitch, kind),
    };
    let [yaw_step, pitch_step] = rotate::steps(kind);
    let was = last.map(f64::from);
    let next = [next_yaw(was[0], yaw, yaw_step), next_pitch(was[1], pitch, pitch_step)];
    let turned = yaw_angle(f64::from(next[0]), was[0]).abs() > 0.0 || (next[1] - last[1]).abs() > 0.0;
    Some(turned.then_some(next))
}

/// `getTargetPos`.
fn target_point(host: &dyn ClientHost, bb: Bb, at: P, kind: RotationType) -> P {
    let eye = player::eye(host);
    let [lo, hi] = bb;
    if rotate::mode(kind) != Some(Check::StrictRaytrace) || world::ncp_raytrace(host, eye, at, bb) {
        return std::array::from_fn(|i| (at[i] + (random() - 0.5) * 0.05).max(lo[i]).min(hi[i]));
    }
    let mut near = 1_000_000.0;
    let mut best = at;
    let tenths = || std::iter::successors(Some(0.0f64), |v| Some(v + 0.1)).take_while(|v| *v <= 1.0);
    for x in tenths() {
        for y in tenths() {
            for z in tenths() {
                let part = [x, y, z];
                let p = std::array::from_fn(|i| lo[i] + (hi[i] - lo[i]) * part[i]);
                let d = distance(at, p);
                if d <= near && world::ncp_raytrace(host, eye, p, bb) {
                    near = d;
                    best = p;
                }
            }
        }
    }
    best
}

pub fn sent(me: Me, packet: &Out) {
    if let Out::Move(Move { rot: Some(rot), .. }) = packet {
        told(me, *rot);
    }
}

/// The server was told this look. The addon misses the one in the answer to a teleport, which in 26.3 is
/// no move packet, and then goes on from a look the server no longer has.
pub fn told(me: Me, rot: [f32; 2]) {
    let eye = player::eye(&*me.host());
    with(|s| {
        s.last = rot;
        s.history.insert(0, Look { yaw: f64::from(rot[0]), pitch: f64::from(rot[1]), eye });
        s.history.truncate(20);
    });
}

/// `end(key)`.
pub fn end(key: Key) {
    with(|s| {
        if s.key == key {
            s.priority = NOBODY;
        }
    });
}

/// `start(yaw, pitch, ..)`: whether the server has that look already.
pub fn start_angle(yaw: f64, pitch: f64, priority: f64, kind: RotationType, key: Key) -> bool {
    let time = rotate::time(kind);
    with(|s| {
        if priority <= s.priority {
            s.key = key;
            s.priority = priority;
            s.target = Some(Target::Angle { yaw, pitch, kind });
            s.timer = time;
        }
        s.last.map(f64::from) == [yaw, pitch]
    })
}
/// `startPitch`.
pub fn start_pitch(pitch: f64, priority: f64, kind: RotationType, key: Key) -> bool {
    start_angle(f64::from(last()[0]), pitch, priority, kind, key)
}

/// `start(box, vec, ..)`: whether the server has a look at the box already.
pub fn start(host: &dyn ClientHost, bb: Bb, at: Option<P>, priority: f64, kind: RotationType, key: Key) -> bool {
    let already = rotate::check(host, bb, kind);
    let (now, theirs, target) = with(|s| (s.priority, s.key, s.target));
    let same = || match target {
        Some(Target::Box { bb, .. }) => rotate::check(host, bb, kind),
        _ => true,
    };
    if priority < now || key == theirs || priority == now && same() {
        let time = rotate::time(kind);
        with(|s| {
            if !already {
                s.priority = priority;
            }
            s.key = key;
            s.target = Some(Target::Box { bb, at: at.unwrap_or_else(|| middle(bb)), kind });
            s.timer = time;
        });
    }
    already
}
/// `start(BlockPos, ..)`.
pub fn start_block(host: &dyn ClientHost, pos: [i32; 3], at: Option<P>, priority: f64, kind: RotationType, key: Key) -> bool {
    start(host, super::geometry::block_box(pos, 1.0), at, priority, kind, key)
}
