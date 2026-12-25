//! `macekill.Combat` and `macekill.Movement` (Quzr Addon).
use super::{MACE, inv_helper};
use meteor_client::game::{self, SwingMode};
use meteor_client::{inv, mobs, motion, player, utils};
use mod_api::{ClientHost, EntityRef, EquipmentSlot};

type P = [f64; 3];

/// `macekill.Config`.
pub struct Config {
    pub move_distance: f64,
    pub swing_hand: bool,
    pub auto_totem: bool,
    pub sync_client_pos: bool,
    pub enable_armor_destroy: bool,
    pub ignore_armor_value: i32,
    pub destroy_heights: Vec<String>,
    pub kill_heights: Vec<String>,
}

pub fn execute_attack(host: &mut dyn ClientHost, config: &Config, target: EntityRef, target_pos: P) {
    let destroy = config.enable_armor_destroy && needs_armor_destroy(host, target, config.ignore_armor_value);
    let mut heights = parse_heights(if destroy { &config.destroy_heights } else { &config.kill_heights });
    if heights.is_empty() {
        heights.push(20.0);
    }
    let old_slot = inv_helper::switch_to_mace(host);
    let base = player::position(host);
    for h in heights {
        let hole = find_vclip_hole(host, player::position(host), h);
        let hole = [f64::from(hole[0]) + 0.5, f64::from(hole[1]), f64::from(hole[2]) + 0.5];
        tp_to(host, hole, config.move_distance, config.sync_client_pos);
        send_move(target_pos[0], target_pos[1] + 0.5, target_pos[2]);
        send_move(base[0], base[1], base[2]);
        if config.swing_hand {
            game::attack_swing(false, SwingMode::Client);
        }
        game::send_attack_packet(host, target.id());
    }
    let totem = if config.auto_totem { inv_helper::find_totem_slot(host) } else { None };
    match totem {
        Some(slot) => inv_helper::select(slot),
        None => inv_helper::switch_back(host, old_slot),
    }
}

/// `level.getMaxY()`.
pub fn world_top(host: &dyn ClientHost) -> i32 {
    let level = host.client_session().client_level();
    level.and_then(|l| l.height(host)).map_or(319, |(bottom, height)| bottom + height - 1)
}

/// The highest block straight up, at most `vclip` away, with nothing solid on the way: through a roof
/// the server refuses the fall back down.
pub fn find_vclip_hole(host: &dyn ClientHost, at: P, vclip: f64) -> [i32; 3] {
    let base = at.map(|c| c.floor() as i32);
    if vclip <= 0.0 {
        return base;
    }
    let [x, y, z] = base;
    let top = (y + vclip as i32).min(world_top(host));
    for cy in y + 1..=top {
        if !vclip_safe(host, [x, cy, z]) {
            return if cy - 1 <= y || !vclip_safe(host, [x, cy - 1, z]) { base } else { [x, cy - 1, z] };
        }
    }
    [x, top, z]
}

/// Air, or leaves, which one can teleport through.
fn vclip_safe(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    super::is_air(host, pos) || player::block_id(host, pos).ends_with("_leaves")
}

fn needs_armor_destroy(host: &dyn ClientHost, e: EntityRef, ignore: i32) -> bool {
    use EquipmentSlot::{Chest, Feet, Head, Legs};
    utils::is_player(host, e)
        && [Feet, Legs, Chest, Head].into_iter().filter(|s| mobs::equipment(host, e, *s).is_some()).count() as i32 > ignore
}

pub fn parse_heights(raw: &[String]) -> Vec<f64> {
    raw.iter().filter_map(|s| s.trim().parse().ok()).filter(|v| *v > 0.0).collect()
}

/// Blocks of headroom over the entity.
pub fn vclip_clearance(host: &dyn ClientHost, e: EntityRef) -> i32 {
    let at = e.position(host).unwrap_or_default();
    find_vclip_hole(host, at, f64::from(world_top(host)))[1] - at[1].floor() as i32
}

pub const MAX_TOTEM_HITS: i32 = 198;

/// One hit more than there are totems, at strictly rising heights spread over the headroom: the server
/// ignores a hit that is no stronger than the last one.
pub fn totem_bypass_heights(totems: i32, max_height: i32) -> Vec<String> {
    const MIN_LETHAL: i32 = 6;
    let available = max_height.max(0);
    if available < MIN_LETHAL {
        return Vec::new();
    }
    let span = available - MIN_LETHAL;
    let kills = (totems + 1).min(span + 1);
    let gaps = (kills - 1).max(1);
    // `Math.round` of a positive number
    let at = |i: i32| MIN_LETHAL + (f64::from(i) * f64::from(span) / f64::from(gaps) + 0.5).floor() as i32;
    (0..kills).map(|i| at(i).min(available).to_string()).collect()
}

// ---- Movement

pub fn tp_to(host: &dyn ClientHost, to: P, move_distance: f64, sync_client_pos: bool) {
    let step = if move_distance > 0.0 { move_distance } else { 8.0 };
    let from = player::position(host);
    let steps = ((utils::squared_distance(from, to).sqrt() / step).ceil() as i32).max(1);
    for i in 1..=steps {
        let t = f64::from(i) / f64::from(steps);
        let [x, y, z] = std::array::from_fn(|c| from[c] + (to[c] - from[c]) * t);
        send_move(x, y, z);
    }
    if sync_client_pos {
        game::set_position(to);
    }
}

fn send_move(x: f64, y: f64, z: f64) {
    if let Some(me) = motion::me() {
        me.send_move(Some([x, y, z]), None, false, false);
    }
}

pub fn send_rotations(count: i32) {
    let Some(me) = motion::me() else { return };
    let body = me.body();
    for _ in 0..count {
        me.send_move(None, Some([body.yaw, body.pitch]), body.on_ground, false);
    }
}

/// Whether the stack in a slot is a mace.
pub fn is_mace(host: &dyn ClientHost, slot: i32) -> bool {
    inv::is(host, inv::stack(host, slot).as_ref(), MACE)
}
