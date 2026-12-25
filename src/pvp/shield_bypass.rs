//! `ShieldBypass` (Meteor Rejects).
use super::CATEGORY;
use super::blackout::geometry::{P, add as plus, shift};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::motion::{self, Move, Out};
use meteor_client::settings::{Setting, boolean};
use meteor_client::{game, inv, mobs, modules, player};
use mod_api::{ClientHost, CrosshairTarget, EntityRef};

struct ShieldBypass {
    ignore_axe: Setting<bool>,
}

pub fn register() {
    modules::add(
        Info::new(
            CATEGORY,
            "shield-bypass",
            "Attempts to teleport you behind enemies to bypass shields. (Meteor Rejects)",
        ),
        |settings| ShieldBypass {
            ignore_axe: settings
                .default_group()
                .add(boolean("ignore-axe", "Ignore if you are holding an axe.", true)),
        },
    );
}

/// The way a look goes, in blocks.
fn direction([yaw, pitch]: [f32; 2]) -> P {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

/// The addon's `isBlocked`, which is true where the shield does *not* cover: the target looks away from `from`.
fn uncovered(from: P, target: P, look: P) -> bool {
    (target[0] - from[0]) * look[0] + (target[2] - from[2]) * look[2] >= 0.0
}

impl ShieldBypass {
    /// Whether it hit the target from behind, in place of the player's own click.
    fn bypass(&self, host: &dyn ClientHost, target: EntityRef) -> bool {
        if !mobs::is_blocking(host, target)
            || self.ignore_axe.get() && inv::in_tag(host, inv::main_hand(host).as_ref(), "minecraft:axes")
        {
            return false;
        }
        let (Some(me), Some(at), Some(bb), Some(look), Some([yaw, _])) = (
            motion::me(),
            target.position(host),
            target.bounding_box(host),
            target.rotation(host).map(direction),
            host.local_rotation(),
        ) else {
            return false;
        };
        let own = player::position(host);
        if uncovered(own, at, look) {
            return false;
        }
        let offset = direction([yaw, 0.0]).map(|c| c * 2.0);
        let mut to = plus(at, offset);
        // out of the blocks behind the target, upwards
        let mut inside = false;
        for step in 0..16 {
            let up = f64::from(step) * 0.25;
            let [lo, hi] = shift(shift(bb, offset), [0.0, up, 0.0]);
            let free = me.no_collision([lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]);
            if !inside && !free {
                inside = true;
            } else if inside && free {
                to[1] += up;
                break;
            }
        }
        if !uncovered(to, at, look) {
            return false;
        }
        me.send(Out::Move(Move { pos: Some(to), rot: None, on_ground: true, h_collision: false }));
        game::send_attack(target.id());
        game::send_punch();
        game::reset_attack_strength();
        let h_collision = me.body().h_collision;
        me.send(Out::Move(Move { pos: Some(own), rot: None, on_ground: true, h_collision }));
        true
    }
}

impl Behaviour for ShieldBypass {
    fn mouse_click(&mut self, _m: &Module, host: &mut dyn ClientHost, key: &str, pressed: bool) -> bool {
        if modules::is_active("kill-aura")
            || host.current_screen().is_some()
            || player::is_using_item(host)
            || !pressed
            || key != "key.mouse.left"
        {
            return false;
        }
        match host.crosshair_target() {
            Some(CrosshairTarget::Entity { entity, .. }) => self.bypass(host, entity),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shield_covers_the_front_only() {
        let south = direction([0.0, 0.0]);
        assert!(!uncovered([0.0, 0.0, 3.0], [0.0; 3], south));
        assert!(uncovered([0.0, 0.0, -3.0], [0.0; 3], south));
    }
}
