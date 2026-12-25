//! `MovementUtils`.
use super::geometry::{Bb, P, shift, yaw_to};
use super::world;
use meteor_client::motion::{Me, PlayerMove};

/// `getSpeed`.
pub fn speed(me: Me, mut base: f64) -> f64 {
    if let Some((amplifier, _)) = me.effect("minecraft:speed") {
        base *= 1.2 + f64::from(amplifier) * 0.2;
    }
    if let Some((amplifier, _)) = me.effect("minecraft:slowness") {
        base /= 1.2 + f64::from(amplifier) * 0.2;
    }
    if me.body().shift { base * 0.3 } else { base }
}

pub fn move_towards(me: Me, e: &mut PlayerMove, base: f64, to: P, step: i32, reverse: i32) {
    let at = me.body().pos;
    let speed = speed(me, base);
    let yaw = (yaw_to(at, to) + 90.0).to_radians();
    let (xm, zm) = (yaw.cos() * speed, yaw.sin() * speed);
    let (xd, zd) = (to[0] - at[0], to[2] - at[2]);
    let x = if xm.abs() <= xd.abs() { xm } else { xd };
    let z = if zm.abs() <= zd.abs() { zm } else { zd };
    if let Some(y) = vertical(me, x, z, step, reverse) {
        e.movement[1] = y;
        me.set_velocity_y(0.0);
    }
    e.movement[0] = x;
    e.movement[2] = z;
}

fn vertical(me: Me, x: f64, z: f64, step: i32, reverse: i32) -> Option<f64> {
    if !me.body().on_ground {
        return None;
    }
    let host = &*me.host();
    let bb = world::my_box(host);
    let inside = |bb: Bb| world::inside(host, bb);
    let eighths = |to: f64| (0..).map(|i| f64::from(i) * 0.125).take_while(move |i| *i <= to);
    if !inside(bb) && inside(shift(bb, [x, 0.0, z])) {
        return eighths(f64::from(step) + 0.125).find(|i| !inside(shift(bb, [x, *i, z]))).filter(|s| *s > 0.0);
    }
    if !inside(shift(bb, [x, -0.04, z])) {
        let down = eighths(f64::from(reverse)).find(|i| inside(shift(bb, [0.0, -i - 0.125, 0.0])));
        return down.filter(|s| *s > 0.0).map(|s| -s);
    }
    None
}
