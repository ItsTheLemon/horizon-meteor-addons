//! `AimAssist` (Meteor Rejects).
use super::CATEGORY;
use super::blackout::geometry::{P, middle, wrap};
use meteor_client::module::{Behaviour, Frame, Info, Module};
use meteor_client::modules::add;
use meteor_client::settings::{ListOf, Setting, Settings, boolean, double, list};
use meteor_client::utils::{self, SortPriority};
use meteor_client::player;
use mod_api::{ClientHost, EntityRef};

meteor_client::meteor_enum! {
    pub enum AimTarget { Head => "Head", Body => "Body", Feet => "Feet" }
}

struct AimAssist {
    entities: Setting<Vec<String>>,
    range: Setting<f64>,
    fov: Setting<f64>,
    ignore_walls: Setting<bool>,
    priority: Setting<SortPriority>,
    body_target: Setting<AimTarget>,
    instant: Setting<bool>,
    speed: Setting<f64>,
    target: Option<EntityRef>,
    name: Option<String>,
}

pub fn register() {
    add(Info::new(CATEGORY, "aim-assist", "Automatically aims at entities. (Meteor Rejects)"), AimAssist::new);
}

impl AimAssist {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let s = settings.group("Aim Speed");
        let instant = s.add(boolean("instant-look", "Instantly looks at the entity.", false));
        let on = instant.clone();
        AimAssist {
            entities: g.add(list(ListOf::EntityType, "entities", "Entities to aim at.", &["minecraft:player"])),
            range: g.add(double("range", "The range at which an entity can be targeted.", 5.0).min(0)),
            fov: g.add(double("fov", "Will only aim entities in the fov.", 360.0).range(0, 360)),
            ignore_walls: g.add(boolean("ignore-walls", "Whether or not to ignore aiming through walls.", false)),
            priority: g.add(SortPriority::setting(
                "priority",
                "How to filter targets within range.",
                SortPriority::LowestHealth,
            )),
            body_target: g.add(AimTarget::setting(
                "aim-target",
                "Which part of the entities body to aim at.",
                AimTarget::Body,
            )),
            instant,
            speed: s.add(double("speed", "How fast to aim at the entity.", 5.0).min(0).visible(move || !on.get())),
            target: None,
            name: None,
        }
    }

    fn good(&self, host: &dyn ClientHost, e: EntityRef) -> bool {
        !player::is_dead(host, e)
            && player::within(host, e, self.range.get())
            && (self.ignore_walls.get() || player::can_see(host, e))
            && utils::me(host) != Some(e)
            && self.entities.get().contains(&utils::kind(host, e))
            && !(utils::is_player(host, e) && utils::is_friend(host, e))
            && in_fov(host, e, self.fov.get())
    }

    /// One axis: straight there, or a step of `speed`.
    fn turn(&self, now: f32, to: f64, delta: f64) -> f32 {
        if self.instant.get() {
            return to as f32;
        }
        let left = wrap(to - f64::from(now));
        let step = (self.speed.get() * delta).min(left.abs()) * if left >= 0.0 { 1.0 } else { -1.0 };
        now + step as f32
    }
}

/// `RejectsUtils.inFov`.
fn in_fov(host: &dyn ClientHost, e: EntityRef, fov: f64) -> bool {
    if fov >= 360.0 {
        return true;
    }
    let (Some(bb), Some([yaw, pitch])) = (e.bounding_box(host), host.local_rotation()) else { return false };
    let (to_yaw, to_pitch) = player::angles(host, middle(bb));
    wrap(to_yaw - f64::from(yaw)).hypot(wrap(to_pitch - f64::from(pitch))) <= fov
}

impl Behaviour for AimAssist {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.target = None;
        self.name = None;
    }

    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.target = utils::target(host, &|e| self.good(host, e), self.priority.get());
        self.name = self.target.map(|e| utils::entity_name(host, e));
    }

    fn frame(&mut self, _m: &Module, host: &mut dyn ClientHost, frame: Frame) {
        let Some(target) = self.target else { return };
        let (Some([x, mut y, z]), Some([yaw, pitch])) =
            (utils::lerped_position(host, target, frame.partial), host.local_rotation())
        else {
            return;
        };
        let eyes = f64::from(target.eye_height(host).unwrap_or(0.0));
        y += match self.body_target.get() {
            AimTarget::Head => eyes,
            AimTarget::Body => eyes / 2.0,
            AimTarget::Feet => 0.0,
        };
        let eye: P = player::eye(host);
        let [dx, dy, dz] = [x - eye[0], y - eye[1], z - eye[2]];
        let delta = f64::from(frame.partial);
        let yaw = self.turn(yaw, dz.atan2(dx).to_degrees() - 90.0, delta);
        let pitch = self.turn(pitch, -dy.atan2(dx.hypot(dz)).to_degrees(), delta);
        let _ = host.set_local_rotation(yaw, pitch.clamp(-90.0, 90.0));
    }

    fn info_string(&self) -> Option<String> {
        self.name.clone()
    }
}
