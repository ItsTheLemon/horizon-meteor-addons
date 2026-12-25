//! What the modules ask the level about its blocks and entities.
use super::geometry::{B, Bb, P, contains, expand_towards, shift};
use meteor_client::{game, player, utils};
use mod_api::{BlockState, ClientHost, ClipBlock, ClipFluid, EntityRef, GameMode, HostBlockStates, StateCollision};
use std::collections::HashMap;

pub fn state(host: &dyn ClientHost, pos: B) -> Option<BlockState> {
    host.client_session().client_level()?.block_state(host, pos)
}
/// The block's id; empty where no chunk is loaded.
pub fn block(host: &dyn ClientHost, pos: B) -> String {
    player::block_id(host, pos)
}
/// `instanceof AirBlock`.
pub fn is_air(host: &dyn ClientHost, pos: B) -> bool {
    state(host, pos).and_then(|s| host.block_states().is_air(s)).unwrap_or(true)
}
/// `OLEPOSSUtils.solid`: neither fire, a fluid nor air.
pub fn solid(host: &dyn ClientHost, pos: B) -> bool {
    !is_air(host, pos)
        && !matches!(block(host, pos).as_str(), "minecraft:fire" | "minecraft:soul_fire" | "minecraft:water" | "minecraft:lava")
}
/// `OLEPOSSUtils.solid2`: `BlockState.isSolid()`.
pub fn is_solid(pos: B) -> bool {
    game::is_solid(pos)
}
pub fn replaceable(host: &dyn ClientHost, pos: B) -> bool {
    state(host, pos).is_none_or(|s| host.block_states().replaceable(s).unwrap_or(false))
}
/// `OLEPOSSUtils.collidable`.
pub fn collidable(host: &dyn ClientHost, pos: B) -> bool {
    state(host, pos).is_some_and(|s| match host.block_states().collision(s) {
        Some(StateCollision::Fixed(b) | StateCollision::Contextual(b)) => !b.is_empty(),
        Some(StateCollision::Positional) => true,
        _ => false,
    })
}
pub fn has_block_entity(host: &dyn ClientHost, pos: B) -> bool {
    state(host, pos).and_then(|s| host.block_states().has_block_entity(s)).unwrap_or(false)
}
/// `OLEPOSSUtils.inside`: a block's collision box reaches into the box.
pub fn inside(host: &dyn ClientHost, [lo, hi]: Bb) -> bool {
    let b = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
    host.client_session().client_level().and_then(|l| l.has_collisions(host, b)).unwrap_or(false)
}

pub fn me(host: &dyn ClientHost) -> Option<EntityRef> {
    utils::me(host)
}
/// `mc.player.getBoundingBox()`.
pub fn my_box(host: &dyn ClientHost) -> Bb {
    me(host).and_then(|e| e.bounding_box(host)).unwrap_or_default()
}
/// `getEyeHeight(getPose())`.
pub fn eye_height(host: &dyn ClientHost) -> f64 {
    me(host).and_then(|e| e.eye_height(host)).map_or(1.62, f64::from)
}

/// `BOEntityUtils.intersectsWithEntity`: an entity that `good` takes is in the box; `boxes` are where some
/// players are taken to be instead.
pub fn entity_in(host: &dyn ClientHost, bb: Bb, boxes: Option<&HashMap<EntityRef, Bb>>, good: impl Fn(EntityRef) -> bool) -> bool {
    match boxes {
        None => utils::entities_in(host, bb[0], bb[1]).into_iter().any(good),
        Some(boxes) => utils::entities(host).into_iter().any(|e| {
            boxes.get(&e).copied().or_else(|| e.bounding_box(host)).is_some_and(|b| super::geometry::intersects(b, bb)) && good(e)
        }),
    }
}
pub fn is_spectator(host: &dyn ClientHost, e: EntityRef) -> bool {
    utils::game_mode(host, e) == Some(GameMode::Spectator)
}
pub fn is_item(host: &dyn ClientHost, e: EntityRef) -> bool {
    utils::kind(host, e) == "minecraft:item"
}
pub fn is_crystal(host: &dyn ClientHost, e: EntityRef) -> bool {
    utils::kind(host, e) == "minecraft:end_crystal"
}
/// `mc.level.players()`.
pub fn players(host: &dyn ClientHost) -> Vec<EntityRef> {
    utils::entities(host).into_iter().filter(|e| utils::is_player(host, *e)).collect()
}
pub fn position(host: &dyn ClientHost, e: EntityRef) -> P {
    e.position(host).unwrap_or_default()
}
/// `distanceTo` between the player and another entity.
pub fn distance_to(host: &dyn ClientHost, e: EntityRef) -> f64 {
    super::geometry::distance(player::position(host), position(host, e))
}

/// `BODamageUtils.raycast` with no blocks changed: the block it ends in, and whether it hit it.
pub fn raycast(host: &dyn ClientHost, from: P, to: P) -> (B, bool) {
    let hit = host.client_session().client_level().and_then(|l| l.clip(host, from, to, ClipBlock::Collider, ClipFluid::None));
    hit.map_or((super::geometry::containing(to), false), |h| (h.block, !h.miss))
}

/// `NCPRaytracer.raytrace`: the line reaches the box before a whole block.
pub fn ncp_raytrace(host: &dyn ClientHost, from: P, to: P, bb: Bb) -> bool {
    let mut last = [0; 3];
    let mut i = 0.0f32;
    while i < 1.0 {
        let at: P = std::array::from_fn(|a| from[a] + (to[a] - from[a]) * f64::from(i));
        if contains(bb, at) {
            return true;
        }
        let pos = super::geometry::containing(at);
        if pos != last && valid_for_check(host, pos) {
            return false;
        }
        last = pos;
        i += 0.001;
    }
    false
}

fn valid_for_check(host: &dyn ClientHost, pos: B) -> bool {
    if is_solid(pos) {
        return true;
    }
    let id = block(host, pos);
    if id == "minecraft:water" || id == "minecraft:lava" || id.ends_with("_stairs") || has_block_entity(host, pos) {
        return false;
    }
    state(host, pos).is_some_and(|s| match host.block_states().collision(s) {
        Some(StateCollision::Fixed(b) | StateCollision::Contextual(b)) => b == [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
        _ => false,
    })
}

/// The boxes of the entities another one cannot walk through (`getEntityCollisions`).
pub fn entity_collisions(host: &dyn ClientHost, who: EntityRef, [lo, hi]: Bb) -> Vec<Bb> {
    utils::entities_in(host, lo, hi)
        .into_iter()
        .filter(|e| *e != who)
        .filter(|e| {
            let kind = utils::kind(host, *e);
            kind.ends_with("boat") || kind.ends_with("raft") || kind == "minecraft:shulker"
        })
        .filter_map(|e| e.bounding_box(host))
        .collect()
}

/// `Entity.collideBoundingBox`: how far the box gets.
pub fn collide(host: &dyn ClientHost, movement: P, bb: Bb, entities: &[Bb]) -> P {
    if movement == [0.0; 3] {
        return movement;
    }
    let [lo, hi] = expand_towards(bb, movement);
    let (lo, hi) = (lo.map(|c| (c - 1.0e-7).floor() as i32 - 1), hi.map(|c| (c + 1.0e-7).floor() as i32 + 1));
    let mut shapes = entities.to_vec();
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let boxes = super::damage::boxes(host, [x, y, z]);
                let at = [x, y, z].map(f64::from);
                shapes.extend(boxes.iter().map(|b| shift([[b[0], b[1], b[2]], [b[3], b[4], b[5]]], at)));
            }
        }
    }
    collide_with(movement, bb, &shapes)
}

fn collide_with(movement: P, mut bb: Bb, shapes: &[Bb]) -> P {
    let order = if movement[0].abs() < movement[2].abs() { [1, 2, 0] } else { [1, 0, 2] };
    let mut out = [0.0; 3];
    for axis in order {
        let mut go = movement[axis];
        for s in shapes {
            if go.abs() < 1.0e-7 {
                go = 0.0;
                break;
            }
            if (0..3).any(|i| i != axis && (bb[1][i] - 1.0e-7 <= s[0][i] || bb[0][i] + 1.0e-7 >= s[1][i])) {
                continue;
            }
            if go > 0.0 {
                let room = s[0][axis] - bb[1][axis];
                if room >= -1.0e-7 {
                    go = go.min(room);
                }
            } else {
                let room = s[1][axis] - bb[0][axis];
                if room <= 1.0e-7 {
                    go = go.max(room);
                }
            }
        }
        out[axis] = go;
        let mut by = [0.0; 3];
        by[axis] = go;
        bb = shift(bb, by);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_and_floors_stop_a_box() {
        let who = [[0.2, 1.0, 0.2], [0.8, 2.8, 0.8]];
        let floor = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
        let wall = [[1.0, 1.0, 0.0], [2.0, 2.0, 1.0]];
        let got = collide_with([0.5, -0.5, 0.0], who, &[floor, wall]);
        assert!((got[0] - 0.2).abs() < 1.0e-9 && got[1] == 0.0 && got[2] == 0.0, "{got:?}");
        assert_eq!(collide_with([-0.5, 0.3, 0.1], who, &[floor, wall]), [-0.5, 0.3, 0.1]);
    }
}
