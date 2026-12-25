//! `macekill.BurstHeights` (Quzr Addon): how high each hit of a one-tick burst has to fall.
//!
//! A mace burst only beats AutoTotem when every hit lands in one server tick. For 20 ticks after a hit
//! the server applies only the difference to the last raw damage, armor and Protection included, so each
//! hit must be enough stronger than the one before to break a totem's 8 absorption and 1 health, and the
//! first one must beat the target's health and absorption.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Required hits first, then the remaining headroom is spread over them.
    Spread,
    /// Start from the custom height list, raised to the required damage.
    List,
    /// base + i * increment, raised to the required damage.
    Incremental,
}

/// A mace only gets its fall bonus above this fall distance.
pub const MIN_BONUS_FALL: f64 = 1.5;
/// 6 attack damage at a nearly empty cooldown.
pub const BURST_BASE_DAMAGE: f64 = 1.2;
/// What a totem gives back: 1 health and 8 absorption.
pub const TOTEM_EHP: f64 = 9.0;
/// The least raw damage assumed of the hit that opened the hurt-resistant window.
pub const TRIGGER_RAW_FLOOR: f64 = 20.0;
const SAFETY: f64 = 1.10;

/// The target as the damage estimate sees it. `resistance` is a multiplier, `last_raw` the raw damage of
/// the hit that opened the window.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub health: f64,
    pub absorption: f64,
    pub armor: f64,
    pub toughness: f64,
    pub protection: f64,
    pub resistance: f64,
    pub last_raw: f64,
}

#[derive(Clone, Debug)]
pub struct Limits {
    pub max_fall: f64,
    pub min_fall: f64,
    pub min_step: f64,
    pub mode: Mode,
    pub list: Vec<String>,
    pub base: f64,
    pub increment: f64,
}

/// `heights` strictly increase. `escalated`: the user's heights had to be raised.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub heights: Vec<f64>,
    pub pops: i32,
    pub kill: bool,
    pub escalated: bool,
}

/// `max_hits`: what fits in one tick's packets.
pub fn plan(totems_wanted: i32, max_hits: i32, limits: &Limits, target: &Profile) -> Plan {
    let wanted = totems_wanted.min((max_hits - 1).max(1)).max(1);
    let mut best: Option<Plan> = None;
    for hits in (1..=max_hits.min(wanted + 1)).rev() {
        let Some(heights) = build(hits as usize, limits, target) else { continue };
        let (pops, kill) = simulate(&heights, target, wanted);
        let candidate = Plan { escalated: escalated(&heights, limits), heights, pops, kill };
        if best.as_ref().is_none_or(|b| better(&candidate, b)) {
            best = Some(candidate.clone());
        }
        if candidate.kill && candidate.pops >= wanted {
            return candidate;
        }
    }
    if let Some(best) = best {
        return best;
    }
    // not even the first hit fits: one smash from as high as there is
    let fall = limits.max_fall.max(0.0);
    let heights = if fall >= MIN_BONUS_FALL { vec![fall] } else { Vec::new() };
    let (pops, kill) = simulate(&heights, target, wanted);
    Plan { heights, pops, kill, escalated: false }
}

pub fn raw_damage(fall: f64, base: f64) -> f64 {
    base + mace_bonus(fall)
}

/// The vanilla fall bonus, before Density.
pub fn mace_bonus(fall: f64) -> f64 {
    if fall <= MIN_BONUS_FALL {
        0.0
    } else if fall <= 3.0 {
        4.0 * fall
    } else if fall <= 8.0 {
        12.0 + 2.0 * (fall - 3.0)
    } else {
        22.0 + (fall - 8.0)
    }
}

/// `Math.max(min, Math.min(max, value))`: unlike `f64::clamp` it takes min > max.
fn clamp(value: f64, min: f64, max: f64) -> f64 {
    min.max(max.min(value))
}

/// Raw damage after armor, Resistance and Protection.
pub fn effective_damage(raw: f64, target: &Profile) -> f64 {
    if raw <= 0.0 {
        return 0.0;
    }
    let f = 2.0 + target.toughness / 4.0;
    let armor = clamp(target.armor - raw / f, target.armor * 0.2, 20.0);
    let after_armor = raw * (1.0 - clamp(armor / 25.0, 0.0, 1.0));
    let after_resistance = after_armor * clamp(target.resistance, 0.0, 1.0);
    after_resistance * (1.0 - clamp(target.protection, 0.0, 20.0) / 25.0)
}

fn build(hits: usize, limits: &Limits, target: &Profile) -> Option<Vec<f64>> {
    let max_fall = limits.max_fall.max(0.0);
    if max_fall < MIN_BONUS_FALL {
        return None;
    }
    let desired = desired_heights(hits, limits);
    let mut out: Vec<f64> = Vec::with_capacity(hits);
    let mut previous = target.last_raw;
    let opener = (target.health + target.absorption).max(1.0);
    for i in 0..hits {
        let need = if i == 0 { opener } else { TOTEM_EHP } * SAFETY;
        let mut height = height_for_effective(previous, need, target, max_fall)?;
        if let Some(d) = &desired {
            height = height.max(d[i]);
        }
        height = match out.last() {
            None => height.max(limits.min_fall),
            Some(last) => height.max(last + limits.min_step.max(0.05)),
        };
        if height > max_fall + 1e-9 {
            return None;
        }
        out.push(height);
        previous = raw_damage(height, BURST_BASE_DAMAGE);
    }
    if limits.mode == Mode::Spread && hits > 1 {
        let extra = max_fall - out[hits - 1];
        if extra > 1e-9 {
            for i in 1..hits {
                out[i] = max_fall.min(out[i] + extra * i as f64 / (hits - 1) as f64);
            }
        }
    }
    out.windows(2).all(|w| w[1] > w[0] + 1e-9).then_some(out)
}

fn desired_heights(hits: usize, limits: &Limits) -> Option<Vec<f64>> {
    match limits.mode {
        Mode::Spread => None,
        Mode::Incremental => {
            let step = limits.increment.max(0.05);
            Some((0..hits).map(|i| limits.base + i as f64 * step).collect())
        }
        Mode::List => {
            let parsed = parse_list(&limits.list);
            if parsed.is_empty() {
                return None;
            }
            let step = limits.min_step.max(0.05).max(limits.increment.max(0.05));
            let mut out: Vec<f64> = Vec::with_capacity(hits);
            for i in 0..hits {
                out.push(if i < parsed.len() { parsed[i] } else { out[i - 1] + step });
            }
            Some(out)
        }
    }
}

/// The lowest fall whose damage over `previous` is at least `need` once armor has had its part.
fn height_for_effective(previous: f64, need: f64, target: &Profile, max_fall: f64) -> Option<f64> {
    let enough = |fall: f64| effective_damage(raw_damage(fall, BURST_BASE_DAMAGE) - previous, target) >= need;
    let (mut lo, mut hi) = (MIN_BONUS_FALL, max_fall.max(MIN_BONUS_FALL));
    if raw_damage(hi, BURST_BASE_DAMAGE) - previous <= 0.0 || !enough(hi) {
        return None;
    }
    for _ in 0..64 {
        let mid = (lo + hi) / 2.0;
        if enough(mid) { hi = mid } else { lo = mid }
    }
    Some(hi)
}

/// Totems popped, and whether the last hit kills.
fn simulate(heights: &[f64], target: &Profile, wanted: i32) -> (i32, bool) {
    let (mut hp, mut absorption, mut last) = (target.health, target.absorption, target.last_raw);
    let mut pops = 0;
    for &height in heights {
        let raw = raw_damage(height, BURST_BASE_DAMAGE);
        let chunk = raw - last;
        last = raw;
        if chunk <= 0.0 {
            continue;
        }
        let mut damage = effective_damage(chunk, target);
        let absorbed = absorption.min(damage);
        absorption -= absorbed;
        damage -= absorbed;
        hp -= damage;
        if hp <= 0.0 {
            if pops >= wanted {
                return (pops, true);
            }
            pops += 1;
            hp = 1.0;
            absorption = absorption.max(8.0);
        }
    }
    (pops, false)
}

/// Kills first, then the most totems; ties keep the earlier plan.
pub fn better(candidate: &Plan, current: &Plan) -> bool {
    if candidate.heights.is_empty() {
        return false;
    }
    if current.heights.is_empty() {
        return true;
    }
    if candidate.kill != current.kill {
        return candidate.kill;
    }
    candidate.pops > current.pops
}

fn escalated(chosen: &[f64], limits: &Limits) -> bool {
    desired_heights(chosen.len(), limits).is_some_and(|d| chosen.iter().zip(&d).any(|(c, d)| *c > d + 0.01))
}

fn parse_list(raw: &[String]) -> Vec<f64> {
    let mut list: Vec<f64> = raw.iter().filter_map(|s| s.trim().parse().ok()).filter(|v| *v > 0.0).collect();
    list.sort_by(f64::total_cmp);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAKED: Profile =
        Profile { health: 20.0, absorption: 0.0, armor: 0.0, toughness: 0.0, protection: 0.0, resistance: 1.0, last_raw: 20.0 };
    const NETHERITE: Profile = Profile { armor: 20.0, toughness: 12.0, protection: 16.0, ..NAKED };

    fn limits(max_fall: f64, mode: Mode) -> Limits {
        let list = ["16", "4", "x", "-3", " 8 "].map(str::to_owned).to_vec();
        Limits { max_fall, min_fall: 0.0, min_step: 1.0, mode, list, base: 4.0, increment: 4.0 }
    }

    #[test]
    fn the_bonus_is_vanillas() {
        assert_eq!([1.5, 2.0, 3.0, 8.0, 100.0].map(mace_bonus), [0.0, 8.0, 12.0, 22.0, 114.0]);
    }

    #[test]
    fn open_sky_pops_and_kills() {
        for (target, wanted) in [(NAKED, 1), (NAKED, 2), (NETHERITE, 1)] {
            let p = plan(wanted, 3, &limits(180.0, Mode::Spread), &target);
            assert!(p.kill && p.pops == wanted, "{p:?}");
            assert_eq!(p.heights.len() as i32, wanted + 1);
            assert!(p.heights.windows(2).all(|w| w[1] >= w[0] + 1.0));
            assert_eq!(*p.heights.last().unwrap(), 180.0);
        }
    }

    #[test]
    fn never_more_hits_than_allowed() {
        assert!(plan(50, 3, &limits(180.0, Mode::Spread), &NAKED).heights.len() <= 3);
    }

    #[test]
    fn a_low_roof_gives_what_it_can() {
        assert!(plan(1, 3, &limits(1.0, Mode::Spread), &NAKED).heights.is_empty());
        let p = plan(1, 3, &limits(5.0, Mode::Spread), &NAKED);
        assert_eq!((p.heights, p.pops, p.kill), (vec![5.0], 0, false));
    }

    #[test]
    fn user_heights_are_minimums() {
        assert_eq!(parse_list(&limits(0.0, Mode::List).list), [4.0, 8.0, 16.0]);
        for mode in [Mode::List, Mode::Incremental] {
            let p = plan(1, 3, &limits(180.0, mode), &NAKED);
            assert!(p.escalated && p.kill && p.heights[0] > 4.0, "{p:?}");
            assert!(p.heights[1] < 180.0);
        }
    }

    #[test]
    fn a_pocket_above_a_roof_is_a_floor_for_the_first_hit() {
        let l = Limits { min_fall: 60.0, ..limits(90.0, Mode::Spread) };
        assert!(plan(1, 3, &l, &NAKED).heights[0] >= 60.0);
    }
}
