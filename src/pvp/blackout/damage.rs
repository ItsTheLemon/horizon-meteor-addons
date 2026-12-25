//! `BODamageUtils`.
use super::geometry::{B, Bb, P, distance, feet};
use super::world;
use meteor_client::{client, damage, interact, inv, mobs};
use mod_api::{BlockState, ClientHost, EntityRef, EquipmentSlot, HostBlockStates, StateCollision};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

type Boxes = Rc<Vec<[f64; 6]>>;

thread_local! {
    /// The collision boxes and the blast resistance of the blocks read since the last tick or frame.
    static BLOCKS: RefCell<HashMap<B, (Boxes, f32)>> = RefCell::default();
    static OBSIDIAN: Boxes = Rc::new(vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]);
}

pub fn forget_blocks() {
    BLOCKS.with_borrow_mut(HashMap::clear);
}

fn read(host: &dyn ClientHost, pos: B) -> (Boxes, f32) {
    if let Some(known) = BLOCKS.with_borrow(|b| b.get(&pos).cloned()) {
        return known;
    }
    let found = world::state(host, pos).map_or_else(Default::default, |s| {
        (Rc::new(shape(host, pos, s)), host.block_states().explosion_resistance(s).unwrap_or(0.0))
    });
    BLOCKS.with_borrow_mut(|b| b.insert(pos, found.clone()));
    found
}

/// The collision boxes of a block, from its lowest corner; of a shulker box or a moving piston, those it has
/// just now.
fn shape(host: &dyn ClientHost, pos: B, state: BlockState) -> Vec<[f64; 6]> {
    if !matches!(host.block_states().collision(state), Some(StateCollision::Positional)) {
        return interact::collision_boxes(host, state);
    }
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let at: [f64; 6] = std::array::from_fn(|i| f64::from(pos[i % 3]));
    let cell = std::array::from_fn(|i| at[i] + if i < 3 { 1.0e-6 } else { 1.0 - 1.0e-6 });
    let found = level.collision_boxes(host, cell).unwrap_or_default();
    let own = found.into_iter().filter(|b| (0..3).all(|i| b[i] >= at[i] - 1.0e-6 && b[i] < at[i] + 1.0));
    own.map(|b| std::array::from_fn(|i| b[i] - at[i])).collect()
}

pub fn boxes(host: &dyn ClientHost, pos: B) -> Boxes {
    read(host, pos).0
}

/// The level a damage is worked out in: a block taken for air, one for obsidian, and whether blocks that
/// an explosion breaks count.
#[derive(Clone, Copy, Default)]
pub struct Terrain {
    pub ignore: Option<B>,
    pub obsidian: Option<B>,
    pub ignore_terrain: bool,
}

impl Terrain {
    /// `raycast(..).getType() != MISS`.
    fn blocked(&self, host: &dyn ClientHost, from: P, to: P) -> bool {
        damage::traverse(from, to, |at| {
            if self.obsidian == Some(at) {
                return OBSIDIAN.with(|b| damage::clip(b, from, to, at));
            }
            if self.ignore == Some(at) {
                return false;
            }
            let (boxes, resistance) = read(host, at);
            !(self.ignore_terrain && resistance < 200.0) && damage::clip(&boxes, from, to, at)
        })
    }
}

pub fn crystal(host: &dyn ClientHost, e: EntityRef, bb: Bb, pos: P, terrain: Terrain) -> f64 {
    explosion(host, e, bb, pos, terrain, 6.0)
}
pub fn anchor(host: &dyn ClientHost, e: EntityRef, bb: Bb, pos: P, terrain: Terrain) -> f64 {
    explosion(host, e, bb, pos, terrain, 5.0)
}

fn explosion(host: &dyn ClientHost, e: EntityRef, bb: Bb, pos: P, terrain: Terrain, strength: f64) -> f64 {
    let base = base_damage(host, bb, pos, terrain, strength);
    if base == 0.0 {
        return 0.0;
    }
    let mut damage = match client::difficulty() {
        "easy" => (base / 2.0 + 1.0).min(base),
        "normal" => base,
        _ => base * 1.5,
    };
    damage = apply_armor(host, e, damage);
    // `applyResistance`: no effect counts as its first level, as in the addon
    let amplifier = meteor_client::damage::effect(host, e, "minecraft:resistance").unwrap_or(0);
    damage = (damage * f64::from(25 - (amplifier + 1) * 5) / 25.0).max(0.0);
    apply_protection(host, e, damage)
}

fn base_damage(host: &dyn ClientHost, bb: Bb, pos: P, terrain: Terrain, strength: f64) -> f64 {
    let q = strength * 2.0;
    let dist = distance(feet(bb), pos) / q;
    if dist > 1.0 {
        return 0.0;
    }
    let ab = (1.0 - dist) * exposure(host, pos, bb, terrain);
    f64::from(((ab * ab + ab) * 3.5 * q + 1.0) as i32)
}

fn apply_armor(host: &dyn ClientHost, e: EntityRef, damage: f64) -> f64 {
    let armor = meteor_client::damage::attribute(host, e, "minecraft:armor").floor();
    let f = 2.0 + meteor_client::damage::attribute(host, e, "minecraft:armor_toughness") / 4.0;
    // `Mth.clamp`, whose limits may be the wrong way round for armour over 100
    damage * (1.0 - (armor - damage / f).max(armor * 0.2).min(20.0) / 25.0)
}

fn apply_protection(host: &dyn ClientHost, e: EntityRef, damage: f64) -> f64 {
    let amount: u32 = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet]
        .into_iter()
        .map(|slot| {
            let stack = mobs::equipment(host, e, slot);
            inv::enchantment_level(stack.as_ref(), "minecraft:protection")
                + 2 * inv::enchantment_level(stack.as_ref(), "minecraft:blast_protection")
        })
        .sum();
    damage * (1.0 - f64::from(amount).clamp(0.0, 20.0) / 25.0)
}

/// `getExposure`.
pub fn exposure(host: &dyn ClientHost, source: P, bb: Bb, terrain: Terrain) -> f64 {
    let (seen, all) = sample(bb, |at| !terrain.blocked(host, source, at));
    f64::from(seen as f32 / all as f32)
}

/// How many of the points of a box are seen, and how many there are.
fn sample([lo, hi]: Bb, mut seen: impl FnMut(P) -> bool) -> (u32, u32) {
    let size: P = std::array::from_fn(|i| hi[i] - lo[i]);
    let delta = size.map(|s| 1.0 / (s * 2.0 + 1.0));
    let off = |d: f64| (1.0 - (1.0 / d).floor() * d) / 2.0;
    let step: P = std::array::from_fn(|i| delta[i] * size[i]);
    if !step.iter().all(|s| *s > 0.0) {
        return (0, 1);
    }
    let (ox, oz) = (off(delta[0]), off(delta[2]));
    let (mut i, mut j) = (0, 0);
    let mut x = lo[0] + ox;
    while x <= hi[0] + ox {
        let mut y = lo[1];
        while y <= hi[1] {
            let mut z = lo[2] + oz;
            while z <= hi[2] + oz {
                i += u32::from(seen([x, y, z]));
                j += 1;
                z += step[2];
            }
            y += step[1];
        }
        x += step[0];
    }
    (i, j)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_has_as_many_points_as_in_vanilla() {
        let (seen, all) = sample([[0.0, 0.0, 0.0], [0.6, 1.8, 0.6]], |_| true);
        assert_eq!((seen, all), (45, 45));
    }
}
