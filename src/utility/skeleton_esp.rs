//! `SkeletonESP` (Meteor Rejects).
use super::CATEGORY;
use meteor_client::mobs::{self, Pose};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::renderer::{Color, Renderer3D};
use meteor_client::settings::{Setting, SettingColor, Settings, boolean, color};
use meteor_client::systems::config;
use meteor_client::{modules, rotations, utils};
use mod_api::{CameraType, ClientHost, EntityRef, SubmitCustomGeometryEvent};

struct SkeletonEsp {
    color: Setting<SettingColor>,
    distance: Setting<bool>,
    /// How each player stands, as of the last tick.
    poses: Vec<(EntityRef, Pose)>,
}

pub fn register() {
    modules::add(Info::new(CATEGORY, "skeleton-esp", "Draws the skeletons of players. (Meteor Rejects)"), SkeletonEsp::new);
}

impl SkeletonEsp {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        SkeletonEsp {
            color: g.add(color("players-color", "The other player's color.", SettingColor::new(255, 255, 255))),
            distance: g.add(boolean("distance-colors", "Changes the color of skeletons depending on distance.", false)),
            poses: Vec::new(),
        }
    }
}

type P = [f32; 3];

/// A `Matrix4f` without its last row: three axes and the offset.
#[derive(Clone, Copy)]
struct Mat {
    axes: [P; 3],
    at: P,
}

impl Mat {
    const IDENTITY: Mat = Mat { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], at: [0.0; 3] };
    fn direction(&self, p: P) -> P {
        std::array::from_fn(|i| self.axes[0][i] * p[0] + self.axes[1][i] * p[1] + self.axes[2][i] * p[2])
    }
    fn point(&self, p: P) -> P {
        let d = self.direction(p);
        std::array::from_fn(|i| d[i] + self.at[i])
    }
    fn translate(self, x: f32, y: f32, z: f32) -> Mat {
        Mat { at: self.point([x, y, z]), ..self }
    }
    /// About one of the axes (0 to 2), right-handed.
    fn rotate(self, angle: f32, axis: usize) -> Mat {
        let (sin, cos) = angle.sin_cos();
        let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
        let mut local = Mat::IDENTITY.axes;
        local[b][b] = cos;
        local[b][c] = sin;
        local[c][b] = -sin;
        local[c][c] = cos;
        Mat { axes: local.map(|a| self.direction(a)), at: self.at }
    }
    /// `applyModelRot`.
    fn part(self, [x, y, z]: P) -> Mat {
        self.rotate(z, 2).rotate(-y, 1).rotate(-x, 0)
    }
}

/// What a frame draws of a pose, in degrees.
#[derive(Clone, Copy, Debug, Default)]
struct Shown {
    walk: f32,
    speed: f32,
    age: f32,
    body: f32,
    head: f32,
    pitch: f32,
    swimming: bool,
    sneaking: bool,
    flying: bool,
}

fn shown(p: &Pose, partial: f32) -> Shown {
    let lerp = |[a, b]: [f32; 2]| a + (b - a) * partial;
    let turn = |[a, b]: [f32; 2]| a + ((b - a + 180.0).rem_euclid(360.0) - 180.0) * partial;
    Shown {
        walk: p.limb_position - p.limb_speed[1] * (1.0 - partial),
        speed: lerp(p.limb_speed).min(1.0),
        age: p.age as f32 + partial,
        body: turn(p.body_yaw),
        head: turn(p.head_yaw),
        pitch: lerp(p.pitch),
        swimming: p.visually_swimming,
        sneaking: p.crouching,
        flying: p.fall_flying,
    }
}

/// `HumanoidModel.setupAnim` of a player that only stands and walks: the head, the right and left arm and leg.
fn limbs(s: &Shown) -> [P; 5] {
    use std::f32::consts::PI;
    let step = s.walk * 0.6662;
    let arm = |phase: f32, side: f32| {
        let swing = (step + phase).cos() * 2.0 * s.speed * 0.5;
        // AnimationUtils.bobModelPart
        [swing + side * (s.age * 0.067).sin() * 0.05, 0.0, side * ((s.age * 0.09).cos() * 0.05 + 0.05)]
    };
    let leg = |phase: f32, side: f32| [(step + phase).cos() * 1.4 * s.speed, side * 0.005, side * 0.005];
    [[s.pitch.to_radians(), (s.head - s.body).to_radians(), 0.0], arm(PI, 1.0), arm(0.0, -1.0), leg(0.0, 1.0), leg(PI, -1.0)]
}

/// The bones, from the player's feet.
fn bones(s: &Shown) -> [[P; 2]; 8] {
    let [head, right_arm, left_arm, right_leg, left_leg] = limbs(s);
    let mut outer = Mat::IDENTITY;
    if s.swimming {
        outer = outer.translate(0.0, 0.35, 0.0);
    }
    outer = outer.rotate(-(s.body + 180.0).to_radians(), 1);
    if s.swimming || s.flying {
        outer = outer.rotate(-(90.0 + s.pitch).to_radians(), 0);
    }
    if s.swimming {
        outer = outer.translate(0.0, -0.95, 0.0);
    }
    let mut tilted = outer.translate(0.0, 0.75, 0.0);
    if s.sneaking && !s.swimming && !s.flying {
        tilted = tilted.rotate(-0.5, 0);
    }
    tilted = tilted.translate(0.0, -0.75, 0.0);
    let (hip_y, hip_z, shoulder, top) = if s.sneaking { (0.6, 0.23, 1.05, 1.05) } else { (0.7, 0.0, 1.35, 1.4) };
    let bone = |m: Mat, a: P, b: P| [m.point(a), m.point(b)];
    let limb = |m: Mat, rotation: P, length: f32| bone(m.part(rotation), [0.0; 3], [0.0, length, 0.0]);
    [
        bone(tilted, [0.0, hip_y, hip_z], [0.0, top, 0.0]),
        bone(tilted, [-0.37, shoulder, 0.0], [0.37, shoulder, 0.0]),
        bone(outer, [-0.15, hip_y, hip_z], [0.15, hip_y, hip_z]),
        limb(tilted.translate(0.0, top, 0.0), head, 0.15),
        limb(outer.translate(0.15, hip_y, hip_z), right_leg, -0.6),
        limb(outer.translate(-0.15, hip_y, hip_z), left_leg, -0.6),
        limb(tilted.translate(0.37, shoulder, 0.0), right_arm, -0.55),
        limb(tilted.translate(-0.37, shoulder, 0.0), left_arm, -0.55),
    ]
}

impl Behaviour for SkeletonEsp {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.poses.clear();
    }
    fn game_left(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.poses.clear();
    }
    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let players = utils::entities(host).into_iter().filter(|e| utils::is_player(host, *e));
        self.poses = players.filter_map(|e| Some((e, mobs::pose(host, e)?))).collect();
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        let me = utils::me(host);
        let own_eyes = host.camera_type() == CameraType::FirstPerson && !modules::is_active("freecam");
        let turned = rotations::timer() < config::get().rotation_hold_ticks.get();
        for (e, pose) in &self.poses {
            let own = me == Some(*e);
            if own && own_eyes {
                continue;
            }
            let Some(feet) = utils::lerped_position(host, *e, event.view.partial_tick) else { continue };
            let color: Color = if self.distance.get() {
                utils::color_from_distance(utils::distance_to_camera(host, event.view.camera, *e))
            } else {
                utils::player_color(host, *e, self.color.get())
            };
            let mut s = shown(pose, event.view.partial_tick);
            if own && turned {
                let [yaw, pitch] = rotations::server();
                (s.body, s.head, s.pitch) = (yaw, yaw, pitch);
            }
            for [a, b] in bones(&s) {
                let at = |p: P| std::array::from_fn(|i| feet[i] + f64::from(p[i]));
                r.line(at(a), at(b), color);
            }
        }
        r.flush(&mut *event.draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: P, b: P) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
    }
    #[test]
    fn a_standing_player_is_upright() {
        let b = bones(&Shown::default());
        assert!(near(b[0][0], [0.0, 0.7, 0.0]) && near(b[0][1], [0.0, 1.4, 0.0]));
        assert!(b[4][1][1] < 0.11 && b[5][1][1] < 0.11, "the feet are near the ground");
        // yaw 0 looks along +z, so the right hand is on the -x side
        assert!(b[6][0][0] < 0.0 && b[7][0][0] > 0.0);
    }
    #[test]
    fn looking_up_leans_the_head_back() {
        let up = bones(&Shown { pitch: -60.0, ..Shown::default() })[3];
        assert!(up[1][2] < up[0][2], "yaw 0 looks along +z, so back is -z");
        let down = bones(&Shown { pitch: 60.0, ..Shown::default() })[3];
        assert!(down[1][2] > down[0][2]);
    }
    #[test]
    fn legs_step_in_opposite_ways() {
        let b = bones(&Shown { speed: 1.0, ..Shown::default() });
        assert!(b[4][1][2] * b[5][1][2] < 0.0);
        assert!(b[6][1][2] * b[4][1][2] < 0.0, "the arm goes against the leg of its side");
    }
    #[test]
    fn yaws_turn_the_short_way() {
        let p = Pose { body_yaw: [170.0, -170.0], ..Pose::default() };
        assert!((shown(&p, 0.5).body - 180.0).abs() < 1e-3);
    }
}
