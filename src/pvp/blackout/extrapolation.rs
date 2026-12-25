//! `ExtrapolationUtils`: where players will be when they go on as they did.
use super::geometry::{Bb, P, add, distance, expand_towards, shift, sub};
use super::world;
use meteor_client::{motion, utils};
use mod_api::{ClientHost, EntityRef};
use std::cell::RefCell;
use std::collections::HashMap;

struct Seen {
    who: EntityRef,
    at: P,
    motions: Vec<P>,
}

thread_local! {
    static PLAYERS: RefCell<HashMap<u32, Seen>> = RefCell::default();
}

pub fn tick_post(host: &mut dyn ClientHost) {
    let host = &*host;
    let me = utils::me(host);
    PLAYERS.with_borrow_mut(|old| {
        let mut new = HashMap::new();
        for who in utils::entities(host) {
            if !utils::is_player(host, who) {
                continue;
            }
            let Some(at) = who.position(host) else { continue };
            let before = old.remove(&who.id()).filter(|s| s.who == who);
            // `xo`, `yo`, `zo`: where it was when the tick began
            let from = match motion::body().filter(|_| Some(who) == me) {
                Some(b) => b.old_pos,
                None => before.as_ref().map_or(at, |s| s.at),
            };
            // a move over 64 blocks is a `snapTo`, which takes the old position along
            let from = if distance(at, from) > 64.0 { at } else { from };
            let mut motions = before.map(|s| s.motions).unwrap_or_default();
            motions.insert(0, sub(at, from));
            motions.truncate(20);
            new.insert(who.id(), Seen { who, at, motions });
        }
        *old = new;
    });
}

/// `extrapolateMap`: every player with its box after so many ticks.
pub fn all(host: &dyn ClientHost, ticks: impl Fn(EntityRef) -> i32, smoothening: i32) -> HashMap<EntityRef, Bb> {
    PLAYERS.with_borrow(|p| {
        p.values().filter_map(|s| Some((s.who, extrapolate_with(host, s.who, &s.motions, ticks(s.who), smoothening)?))).collect()
    })
}

pub fn extrapolate(host: &dyn ClientHost, who: EntityRef, ticks: i32, smoothening: i32) -> Option<Bb> {
    PLAYERS.with_borrow(|p| {
        let seen = p.get(&who.id()).filter(|s| s.who == who)?;
        extrapolate_with(host, who, &seen.motions, ticks, smoothening)
    })
}

fn extrapolate_with(host: &dyn ClientHost, who: EntityRef, motions: &[P], ticks: i32, smoothening: i32) -> Option<Bb> {
    let [x, mut y, z] = average(motions, smoothening);
    let step = 0.6;
    let (at, [lo, hi]) = (who.position(host)?, who.bounding_box(host)?);
    let mut bb = [[at[0] - 0.3, at[1], at[2] - 0.3], [at[0] + 0.3, at[1] + (hi[1] - lo[1]), at[2] + 0.3]];
    let ground = |bb: Bb| world::inside(host, shift(bb, [0.0, -0.04, 0.0]));
    if ticks <= 0 {
        return Some(bb);
    }
    let mut on_ground = ground(bb);
    for _ in 0..ticks {
        let movement = [x, y, z];
        let entities = world::entity_collisions(host, who, expand_towards(bb, movement));
        let collide = |movement: P, bb: Bb| world::collide(host, movement, bb, &entities);
        let went = collide(movement, bb);
        let flat = |v: P| v[0] * v[0] + v[2] * v[2];
        if (on_ground || (y < 0.0 && went[1] != y)) && (went[0] != x || went[2] != z) {
            let mut stepped = collide([x, step, z], bb);
            let up = collide([0.0, step, 0.0], expand_towards(bb, [x, 0.0, z]));
            if up[1] < step {
                let over = add(collide([x, 0.0, z], shift(bb, up)), up);
                if flat(over) > flat(stepped) {
                    stepped = over;
                }
            }
            if flat(stepped) > flat(went) {
                let down = collide([0.0, y - stepped[1], 0.0], shift(bb, stepped));
                bb = shift(bb, add(stepped, down));
                on_ground = true;
                continue;
            }
        }
        bb = shift(bb, went);
        on_ground = ground(bb);
        if on_ground {
            y = 0.0;
        }
        y = (y - 0.08) * 0.98;
    }
    Some(bb)
}

/// `getMotion`.
fn average(motions: &[P], max: i32) -> P {
    let s = motions.len().min(max.max(0) as usize);
    let mut avg = [0.0, motions.first().map_or(0.0, |m| (m[1] - 0.08) * 0.98), 0.0];
    for m in &motions[..s] {
        avg[0] += m[0];
        avg[2] += m[2];
    }
    let by = f64::from(1.0 / s as f32);
    [avg[0] * by, avg[1], avg[2] * by]
}
