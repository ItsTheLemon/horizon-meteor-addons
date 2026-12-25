//! `SculkRangeEsp` (Numby Hack).
use super::{CATEGORY, within_chunks};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::modules::render::storage_esp::block_entities;
use meteor_client::renderer::Renderer3D;
use meteor_client::settings::{Setting, SettingColor, Settings, boolean, color, double, int};
use meteor_client::{keys, player, utils};
use mod_api::{ClientHost, HostBlockStates, SubmitCustomGeometryEvent};
use std::collections::HashSet;
use std::f64::consts::PI;

meteor_client::meteor_enum! {
    pub enum Shape { Circle => "Circle", Sphere => "Sphere", Both => "Both" }
}

type P = [f64; 3];

struct Sensor {
    pos: [i32; 3],
    calibrated: bool,
    redstone: bool,
    shrieker: bool,
}

struct SculkRangeEsp {
    hide_sneaking: Setting<bool>,
    only_impactful: Setting<bool>,
    distance: Setting<i32>,
    smart: Setting<bool>,
    smart_distance: Setting<i32>,
    shape: Setting<Shape>,
    color: Setting<SettingColor>,
    advanced: Setting<bool>,
    redstone_color: Setting<SettingColor>,
    shrieker_color: Setting<SettingColor>,
    at_player: Setting<bool>,
    thickness: Setting<f64>,
    gradation: Setting<i32>,
    seen: HashSet<[i32; 3]>,
    found: Vec<Sensor>,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "sculk-range-esp",
            "Draws a range indicator around the activation range of sculk sensors. (Numby Hack by cqb13)",
        ),
        SculkRangeEsp::new,
    );
}

impl SculkRangeEsp {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let hide_sneaking = g.add(boolean("hide-when-sneaking", "Hides range indicator when the player is sneaking.", false));
        let only_impactful = g.add(boolean(
            "only-render-impactful",
            "Only shows the ranges of sculk sensors that can trigger redstone or shriekers.",
            false,
        ));
        let distance = g.add(
            int("render-distance", "How many chunks around the player to show detected sculk sensors.", 32).min(6).slider(6, 1024),
        );
        let smart = g.add(boolean(
            "smart-rendering",
            "Renders ranges as circles, switches to spheres when the player get with a certain range.",
            true,
        ));
        let s = smart.clone();
        let smart_distance = g.add(
            int("smart-render-distance", "How many blocks away from the sensor to switch to sphere rendering.", 10)
                .min(1)
                .slider(1, 1024)
                .visible(move || s.get()),
        );
        let s = smart.clone();
        let shape = g.add(Shape::setting("shape", "The shape type to use.", Shape::Circle).visible(move || !s.get()));
        let range_color = g.add(color("shape-color", "Color of the range indicator.", SettingColor::rgba(146, 188, 98, 75)));
        let advanced = g.add(boolean(
            "advanced-view",
            "Detects and indicats sculk sensors that give redstone output or have shriekers in range.",
            false,
        ));
        let a = advanced.clone();
        let redstone_color = g.add(
            color("redstone-shape-color", "Color of the range indicator with redstone output.", SettingColor::rgba(170, 0, 0, 75))
                .visible(move || a.get()),
        );
        let a = advanced.clone();
        let shrieker_color = g.add(
            color("shrieker-shape-color", "Color of the range indicator with a shrieker in range.", SettingColor::rgba(0, 69, 170, 75))
                .visible(move || a.get()),
        );
        let is = |without: Shape| {
            let s = shape.clone();
            move || s.get() != without
        };
        let at_player = g.add(
            boolean("render-circle-at-player-height", "Render the circular range indicator at player height.", false)
                .visible(is(Shape::Sphere)),
        );
        let thickness =
            g.add(double("circle-thickness", "The thickness of the circle.", 0.08).slider_max(1).visible(is(Shape::Circle)));
        let gradation = g.add(
            int(
                "gradation",
                "Determines the smoothness of the sphere shape. Higher values produce a smoother sphere, lower values make it more blocky.",
                30,
            )
            .slider(20, 100)
            .visible(is(Shape::Circle)),
        );
        SculkRangeEsp {
            hide_sneaking,
            only_impactful,
            distance,
            smart,
            smart_distance,
            shape,
            color: range_color,
            advanced,
            redstone_color,
            shrieker_color,
            at_player,
            thickness,
            gradation,
            seen: HashSet::new(),
            found: Vec::new(),
        }
    }

    fn clear(&mut self) {
        self.seen.clear();
        self.found.clear();
    }

    /// The colour of one piece of a sensor's shape; `even` picks when both apply.
    fn paint(&self, s: &Sensor, even: bool) -> SettingColor {
        match (self.advanced.get(), s.redstone, s.shrieker) {
            (true, true, true) if even => self.redstone_color.get(),
            (true, true, false) => self.redstone_color.get(),
            (true, _, true) => self.shrieker_color.get(),
            _ => self.color.get(),
        }
    }

    fn circle(&self, r: &mut Renderer3D, s: &Sensor, radius: f64, at: P) {
        let thickness = self.thickness.get();
        let segments = ((2.0 * PI * radius / 0.2).ceil() as i32).max(16);
        let (outer, inner) = (radius + thickness / 2.0, (radius - thickness / 2.0).max(0.0));
        let angle = |i: i32| 2.0 * PI * f64::from(i % segments) / f64::from(segments);
        let point = |i: i32, r: f64| [at[0] + angle(i).sin() * r, at[1], at[2] + angle(i).cos() * r];
        for i in 0..segments {
            let degrees = angle(i).to_degrees().round() as i32 % 360;
            let color = self.paint(s, degrees / 90 % 2 == 0);
            r.quad([point(i, outer), point(i + 1, outer), point(i + 1, inner), point(i, inner)], color);
        }
    }

    fn sphere(&self, r: &mut Renderer3D, s: &Sensor, radius: f64) {
        let gradation = self.gradation.get();
        let (rows, columns) = (gradation.max(8), (gradation * 2).max(16));
        let center = s.pos.map(f64::from);
        let point = |row: i32, column: i32| {
            sphere_point(center, radius, PI * f64::from(row) / f64::from(rows), 2.0 * PI * f64::from(column) / f64::from(columns))
        };
        for row in 0..rows {
            for column in 0..columns {
                let color = self.paint(s, (row + column) % 2 == 0);
                r.quad([point(row, column), point(row, column + 1), point(row + 1, column + 1), point(row + 1, column)], color);
            }
        }
    }
}

fn sphere_point(c: P, r: f64, theta: f64, phi: f64) -> P {
    [c[0] + r * theta.sin() * phi.cos(), c[1] + r * theta.cos(), c[2] + r * theta.sin() * phi.sin()]
}

/// `hasRedstoneOutput`: dust beside the sensor, a comparator that reads it or an observer that watches it.
fn redstone(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let Some(level) = host.client_session().client_level() else { return false };
    let states = host.block_states();
    let sides = [("down", [0, -1, 0]), ("up", [0, 1, 0]), ("north", [0, 0, -1]), ("south", [0, 0, 1]), ("west", [-1, 0, 0]), ("east", [1, 0, 0])];
    sides.iter().any(|(_, d)| {
        let at = player::add(pos, *d);
        let facing = || {
            let state = level.block_state(host, at)?;
            let name = state.property(&states, "facing").ok().flatten()?;
            sides.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
        };
        match player::block_id(host, at).as_str() {
            "minecraft:redstone_wire" => true,
            // both face what they read; the addon takes a comparator for the wrong way round
            "minecraft:comparator" | "minecraft:observer" => facing().is_some_and(|f| player::add(at, f) == pos),
            _ => false,
        }
    })
}

/// `hasShriekerInRange`.
fn shrieker(host: &dyn ClientHost, pos: [i32; 3], range: i32) -> bool {
    let low = pos.map(|c| f64::from(c - range));
    let high = pos.map(|c| f64::from(c + range) + 0.5);
    let wanted = host.block_key("minecraft:sculk_shrieker");
    player::blocks_in(host, [low, high]).iter().any(|(_, s)| Some(s.block()) == wanted)
}

impl Behaviour for SculkRangeEsp {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.clear();
    }
    fn game_left(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.clear();
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        for (pos, id) in block_entities(host) {
            let calibrated = id == "minecraft:calibrated_sculk_sensor";
            if !calibrated && id != "minecraft:sculk_sensor" || !self.seen.insert(pos) {
                continue;
            }
            let shrieker = shrieker(host, pos, if calibrated { 16 } else { 8 });
            self.found.push(Sensor { pos, calibrated, redstone: redstone(host, pos), shrieker });
        }
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        if utils::me(host).is_none() {
            return;
        }
        if self.hide_sneaking.get() && keys::shift_input() {
            return;
        }
        let mut r = Renderer3D::default();
        let at = player::position(host);
        for s in &self.found {
            if self.only_impactful.get() && !s.redstone && !s.shrieker || !within_chunks(host, s.pos, self.distance.get()) {
                continue;
            }
            let radius = if s.calibrated { 16.0 } else { 8.0 };
            let smart = self.smart.get();
            let sphere = if smart {
                utils::squared_distance(at, player::center(s.pos)).sqrt() <= f64::from(self.smart_distance.get())
            } else {
                self.shape.get() != Shape::Circle
            };
            if sphere {
                self.sphere(&mut r, s, radius);
            } else {
                let mut from = s.pos.map(f64::from);
                if self.at_player.get() {
                    from[1] = at[1].trunc();
                }
                self.circle(&mut r, s, radius, from);
            }
        }
        r.flush(&mut *event.draw);
    }
}
