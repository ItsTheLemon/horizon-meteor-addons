//! `macekill.Targeting`, `TargetFilter` and `SortPriority` (Quzr Addon).
use super::{distance_sq, is_air};
use meteor_client::{game, mobs, motion, player, utils};
use mod_api::{ClientHost, EntityRef, GameMode, MobCategory};

meteor_client::meteor_enum! {
    pub enum SortPriority { Distance => "DISTANCE", Angle => "ANGLE", Health => "HEALTH" }
}

pub struct TargetFilter {
    pub players: bool,
    pub hostiles: bool,
    pub animals: bool,
    pub others: bool,
}

impl TargetFilter {
    fn accepts(&self, host: &dyn ClientHost, e: EntityRef) -> bool {
        let kind = utils::kind(host, e);
        if kind == "minecraft:player" {
            self.players
        } else if is_monster(host, e, &kind) {
            self.hostiles
        } else if host.entity_type_is_animal(&kind) {
            self.animals
        } else {
            self.others
        }
    }
}

/// `instanceof Monster`: the hostile types but those that extend another class.
fn is_monster(host: &dyn ClientHost, e: EntityRef, kind: &str) -> bool {
    utils::category(host, e) == Some(MobCategory::Monster)
        && !host.entity_type_is_animal(kind)
        && !matches!(
            kind.trim_start_matches("minecraft:"),
            "slime" | "magma_cube" | "sulfur_cube" | "ghast" | "phantom" | "shulker" | "ender_dragon"
        )
}

pub fn find_best_target(host: &dyn ClientHost, range: f64, filter: &TargetFilter, priority: SortPriority) -> Option<EntityRef> {
    let me = utils::me(host)?;
    let [yaw, pitch] = game::look();
    let (look, eye) = (motion::look(yaw, pitch), player::eye(host));
    let mut best: Option<(f64, EntityRef)> = None;
    for e in utils::entities(host) {
        if e == me || !mobs::is_living(host, e) || player::is_dead(host, e) {
            continue;
        }
        let distance = distance_sq(host, e);
        if distance >= range * range || !filter.accepts(host, e) {
            continue;
        }
        if utils::is_player(host, e)
            && (matches!(utils::game_mode(host, e), Some(GameMode::Creative | GameMode::Spectator)) || utils::is_friend(host, e))
        {
            continue;
        }
        let score = match priority {
            SortPriority::Distance => distance,
            SortPriority::Health => mobs::health(host, e).map_or(0.0, f64::from),
            SortPriority::Angle => {
                let at = e.eye_position(host).unwrap_or(eye);
                let d: [f64; 3] = std::array::from_fn(|i| at[i] - eye[i]);
                let length = d.iter().map(|v| v * v).sum::<f64>();
                if length < 1.0e-8 { -1.0 } else { -(0..3).map(|i| look[i] * d[i]).sum::<f64>() / length.sqrt() }
            }
        };
        if best.is_none_or(|(b, _)| score < b) {
            best = Some((score, e));
        }
    }
    best.map(|b| b.1)
}

/// Where the target will be, going on as it does until something is in its way.
pub fn predict_position(host: &dyn ClientHost, e: EntityRef, predict: bool, ticks: i32) -> [f64; 3] {
    let mut pos = e.position(host).unwrap_or_default();
    if !predict {
        return pos;
    }
    let mut v = e.velocity(host).unwrap_or_default();
    if v.iter().map(|c| c * c).sum::<f64>() < 1.0e-4 {
        return pos;
    }
    for _ in 0..ticks {
        let next = [pos[0] + v[0], pos[1], pos[2] + v[2]].map(|c| c.floor() as i32);
        if !is_air(host, next) {
            v = [0.0, v[1], 0.0];
        }
        pos = [pos[0] + v[0], pos[1], pos[2] + v[2]];
    }
    pos
}
