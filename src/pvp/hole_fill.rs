//! `HoleFillPlus`, named "Hole Fill Rewrite" (BlackOut).
use super::CATEGORY;
use super::blackout::extrapolation;
use super::blackout::facing::place_data;
use super::blackout::geometry::{B, Bb, P, block_box, center, containing, distance, feet, offset, pitch_to, standing, wrap, yaw_angle, yaw_to};
use super::blackout::holes::{ANY, Hole, HoleType, hole, in_hole};
use super::blackout::module::{block_items, one_of};
use super::blackout::placing::{Pace, Round, SWITCH, sorted};
use super::blackout::switching::SwitchMode;
use super::blackout::timers::TimerList;
use super::blackout::ui::{BoxStyle, Fading, SwingSetting, blocks};
use super::blackout::{range, rotation, world};
use meteor_client::module::{Behaviour, Frame, Info, Module};
use meteor_client::renderer::Renderer3D;
use meteor_client::settings::{Setting, SettingGroup, Settings, boolean, double, int};
use meteor_client::{mobs, player, utils};
use mod_api::{ClientHost, EntityRef, SubmitCustomGeometryEvent};
use std::collections::HashMap;

const PRIORITY: f64 = 7.0;
const PLACING: rotation::Key = "Hole Fill Rewrite placing";

/// Where a player was in one tick, the way it went and the way it looked.
#[derive(Clone, Copy)]
struct Past {
    at: P,
    walked: f64,
    eye: P,
    look: [f64; 2],
}

struct HoleFill {
    near: Setting<bool>,
    near_distance: Setting<f64>,
    near_ext: Setting<i32>,
    self_ext: Setting<i32>,
    ext_smooth: Setting<i32>,
    efficient: Setting<bool>,
    above: Setting<bool>,
    ignore_hole: Setting<bool>,
    walking: Setting<bool>,
    walking_dist: Setting<f64>,
    walk_memory: Setting<i32>,
    look: Setting<bool>,
    look_dist: Setting<f64>,
    look_memory: Setting<i32>,
    ignore_self_hole: Setting<bool>,
    self_above: Setting<bool>,
    self_distance: Setting<f64>,
    self_walking: Setting<bool>,
    self_walking_dist: Setting<f64>,
    self_walk_memory: Setting<i32>,
    switch: Setting<SwitchMode>,
    pace: Pace,
    delay: Setting<f64>,
    blocks: Setting<Vec<String>>,
    box_ext: Setting<i32>,
    box_ext_smooth: Setting<i32>,
    single: Setting<bool>,
    double: Setting<bool>,
    quad: Setting<bool>,
    swing: SwingSetting,
    render_time: Setting<f64>,
    fade_time: Setting<f64>,
    style: BoxStyle,
    timers: TimerList<B>,
    fading: Fading,
    past: HashMap<EntityRef, Vec<Past>>,
    near_position: HashMap<EntityRef, Bb>,
    boxes: HashMap<EntityRef, Bb>,
    update: bool,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "hole-fill-rewrite",
            "Automatically fills the holes your enemies could go into. (BlackOut by OLEPOSSU and KassuK)",
        ),
        HoleFill::new,
    );
}

fn ticks(g: &SettingGroup, name: &'static str, description: &'static str, default: i32, min: i32) -> Setting<i32> {
    g.add(int(name, description, default).min(min).slider(0, 20))
}
fn dist(g: &SettingGroup, name: &'static str, description: &'static str, default: f64) -> Setting<f64> {
    g.add(double(name, description, default).min(0).slider(0, 10))
}

impl HoleFill {
    fn new(settings: &Settings) -> Self {
        let near_group = settings.group("Near");
        let walk = settings.group("Walking");
        let looking = settings.group("Looking");
        let own = settings.group("Self");
        let g = settings.group("Placing");
        let render = settings.group("Render");
        let kinds = settings.group("Hole");
        let efficient = boolean("efficient", "Only places if the hole is closer to target.", true);
        let near = near_group.add(boolean("near", "Fills holes an enemy is near to.", true));
        let near_distance = dist(&near_group, "near-distance", "How near the enemy has to be.", 3.0);
        let near_ext = ticks(&near_group, "extrapolation", "Ticks of the enemies' movement to look ahead.", 5, 0);
        let self_ext = ticks(&near_group, "self-extrapolation", "Ticks of your own movement to look ahead.", 2, 0);
        let ext_smooth =
            ticks(&near_group, "extrapolation-smoothening", "How many past ticks to take the movement from.", 2, 1);
        let efficient = near_group.add(efficient);
        let on = efficient.clone();
        HoleFill {
            near,
            near_distance,
            near_ext,
            self_ext,
            ext_smooth,
            efficient,
            above: near_group.add(boolean("above", "Only places if target is above the hole.", true)),
            ignore_hole: near_group.add(boolean("ignore-hole", "Doesn't place if enemy is in a hole.", true)),
            walking: walk.add(boolean("walking", "Fills holes an enemy walks to.", true)),
            walking_dist: dist(&walk, "walking-dist", "How near the walking enemy has to be.", 6.0),
            walk_memory: ticks(
                &walk,
                "walk-memory",
                "Fills the hole is enemy was walking to it during previous x ticks.",
                5,
                0,
            ),
            look: looking.add(boolean("looking", "Fills holes an enemy looks at.", true)),
            look_dist: dist(&looking, "look-dist", "How near the looking enemy has to be.", 10.0),
            look_memory: ticks(
                &walk,
                "look-memory",
                "Fills the hole is enemy was looking at it during previous x ticks.",
                5,
                0,
            ),
            ignore_self_hole: own.add(boolean("ignore-self-hole", "Doesn't check 'efficient' if you are in a hole.", true)),
            self_above: own.add(boolean("self-above", "Only checks 'efficient' if you are above the hole.", true)),
            self_distance: own.add(
                double("self-distance", "Doesn't place if the block is this close to you.", 0.0).slider(0, 10),
            ),
            self_walking: own.add(
                boolean("self-walking", "Doesn't fill holes you are walking to.", true).visible(move || on.get()),
            ),
            self_walking_dist: dist(&own, "self-walk-dist", "How near such a hole has to be.", 3.0),
            self_walk_memory: ticks(
                &own,
                "self-walk-memory",
                "Doesn't fill any hole you were walking to during past x ticks.",
                2,
                0,
            ),
            switch: g.add(SwitchMode::setting("switch-mode", SWITCH, SwitchMode::Silent)),
            pace: Pace::new(&g),
            delay: g.add(
                double("delay", "Waits x seconds before trying to place at the same position again.", 0.3).min(0).slider(0, 1),
            ),
            blocks: blocks(&g, "blocks", "Blocks to use."),
            box_ext: ticks(&g, "box-extrapolation", "Enemy hitbox extrapolation", 0, 0),
            box_ext_smooth: ticks(
                &g,
                "box-extrapolation-smoothening",
                "How many past ticks to take that movement from.",
                2,
                1,
            ),
            single: kinds.add(boolean("single", "Fills 1x1 holes", true)),
            double: kinds.add(boolean("double", "Fills 2x1 block holes", true)),
            quad: kinds.add(boolean("quad", "Fills 2x2 block holes", true)),
            swing: SwingSetting::new(
                &render,
                ["swing", "Renders swing animation when placing a block.", "swing-hand"],
            ),
            render_time: dist(&render, "render-time", "How long the box should remain in full alpha.", 0.3),
            fade_time: dist(&render, "fade-time", "How long the fading should take.", 1.0),
            style: BoxStyle::red(&render),
            timers: TimerList::default(),
            fading: Fading::default(),
            past: HashMap::new(),
            near_position: HashMap::new(),
            boxes: HashMap::new(),
            update: false,
        }
    }

    /// `updateWalk` and `updateLook`.
    fn remember(&mut self, host: &dyn ClientHost) {
        let me = world::me(host);
        let mut new = HashMap::new();
        for p in world::players(host) {
            let at = world::position(host, p);
            let from = p.previous_position(host).unwrap_or(at);
            let look = if Some(p) == me { Some(meteor_client::game::look()) } else { p.rotation(host) };
            let [yaw, pitch] = look.unwrap_or_default().map(f64::from);
            let walked = (at[2] - from[2]).atan2(at[0] - from[0]).to_degrees() - 90.0;
            let mut past = self.past.remove(&p).unwrap_or_default();
            let eye = p.eye_position(host).unwrap_or(at);
            past.insert(0, Past { at, walked: wrap(walked), eye, look: [wrap(yaw), pitch] });
            past.truncate(20);
            new.insert(p, past);
        }
        self.past = new;
    }

    fn holes(&self, host: &dyn ClientHost) -> Vec<B> {
        let Some(me) = world::me(host) else { return Vec::new() };
        let range = (range::place_range() + 1.0).ceil() as i32;
        let eye = containing(player::eye(host));
        let enemies: Vec<EntityRef> = world::players(host)
            .into_iter()
            .filter(|p| {
                *p != me
                    && !world::is_spectator(host, *p)
                    && mobs::health(host, *p).is_none_or(|h| h > 0.0)
                    && !utils::is_friend(host, *p)
            })
            .collect();
        let mut out = Vec::new();
        if enemies.is_empty() {
            return out;
        }
        for x in -range..=range {
            for y in -range..=range {
                for z in -range..=range {
                    let Some(h) = hole(host, offset(eye, [x, y, z]), ANY) else { continue };
                    let wanted = match h.kind {
                        HoleType::Single => &self.single,
                        HoleType::DoubleX | HoleType::DoubleZ => &self.double,
                        HoleType::Quad => &self.quad,
                    };
                    if wanted.get() && self.valid_hole(host, me, &enemies, &h) {
                        out.extend(h.positions.iter().copied().filter(|p| self.valid_pos(host, *p)));
                    }
                }
            }
        }
        out
    }

    fn valid_pos(&self, host: &dyn ClientHost, pos: B) -> bool {
        !self.timers.contains(&pos)
            && world::replaceable(host, pos)
            && place_data(host, pos).is_some_and(|d| range::in_place_range(host, d.pos))
            && !world::entity_in(host, block_box(pos, 1.0), Some(&self.boxes), |e| {
                !world::is_spectator(host, e) && !world::is_item(host, e)
            })
    }

    fn valid_hole(&self, host: &dyn ClientHost, me: EntityRef, enemies: &[EntityRef], h: &Hole) -> bool {
        let to_hole = |e: EntityRef| {
            distance(self.near_position.get(&e).map_or_else(|| world::position(host, e), |b| feet(*b)), h.middle)
        };
        if self.self_near(host, me, h)
            || self.self_walking.get() && self.walks_to(host, me, h, self.self_walk_memory.get(), self.self_walking_dist.get())
        {
            return false;
        }
        let mine = to_hole(me);
        enemies.iter().any(|&p| {
            self.near_check(host, p, h, mine, to_hole(p))
                || self.walking.get() && self.walks_to(host, p, h, self.walk_memory.get(), self.walking_dist.get())
                || self.look.get() && self.looks_at(host, p, h)
        })
    }

    fn self_near(&self, host: &dyn ClientHost, me: EntityRef, h: &Hole) -> bool {
        let at = world::position(host, me);
        !(self.ignore_self_hole.get() && sheltered(host, at))
            && !(self.self_above.get() && at[1] <= h.middle[1])
            && distance(at, h.middle) <= self.self_distance.get()
    }

    fn near_check(&self, host: &dyn ClientHost, p: EntityRef, h: &Hole, mine: f64, theirs: f64) -> bool {
        let at = world::position(host, p);
        self.near.get()
            && !(self.ignore_hole.get() && sheltered(host, at))
            && !(self.above.get() && at[1] <= h.middle[1])
            && theirs <= self.near_distance.get()
            && (!self.efficient.get() || mine >= theirs)
    }

    fn walks_to(&self, host: &dyn ClientHost, p: EntityRef, h: &Hole, ticks: i32, dist: f64) -> bool {
        let far = (distance(world::position(host, p), h.middle) / 8.0).min(1.0);
        let highest = 90.0 - 90.0 * far;
        self.past.get(&p).is_some_and(|past| {
            past.iter().take(ticks.max(0) as usize).any(|m| {
                distance(m.at, h.middle) <= dist && yaw_angle(yaw_to(m.at, h.middle), m.walked).abs() < highest
            })
        })
    }

    fn looks_at(&self, host: &dyn ClientHost, p: EntityRef, h: &Hole) -> bool {
        let far = (distance(world::position(host, p), h.middle) / 20.0).min(1.0);
        let highest = 35.0 - 30.0 * far;
        self.past.get(&p).is_some_and(|past| {
            past.iter().take(self.look_memory.get().max(0) as usize).any(|l| {
                distance(l.eye, h.middle) <= self.look_dist.get()
                    && yaw_angle(yaw_to(l.eye, h.middle), l.look[0]).abs() < highest
                    && (pitch_to(l.eye, h.middle) - l.look[1]).abs() < highest
            })
        })
    }

    fn place_all(&mut self, host: &mut dyn ClientHost, holes: Vec<B>) {
        let items = block_items(host, Some(&self.blocks.get()));
        let good = one_of(&items);
        let mode = self.switch.get();
        let found = mode.find(host, &good);
        let left = self.pace.update();
        let mut round = Round::new(host, mode, found, left, &good);
        let eye = player::eye(host);
        for pos in sorted(holes, |p| distance(center(p), eye)) {
            let Some(data) = place_data(host, pos) else { continue };
            if round.place(host, &mut self.pace, data, PRIORITY, PLACING, &self.swing) {
                self.fading.add(pos);
                self.timers.add(pos, self.delay.get());
            }
        }
        round.switched.back(host, mode);
    }
}

/// In a hole, or in a block.
fn sheltered(host: &dyn ClientHost, at: P) -> bool {
    in_hole(host, containing(at)) || world::collidable(host, standing(at))
}

impl Behaviour for HoleFill {
    fn tick_post(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.update = true;
    }

    fn frame(&mut self, _m: &Module, host: &mut dyn ClientHost, _frame: Frame) {
        self.timers.update();
        self.fading.update();
        if !std::mem::take(&mut self.update) {
            return;
        }
        self.pace.tick();
        self.remember(host);
        let me = world::me(host);
        let ahead = |own: i32, other: i32| move |p: EntityRef| if Some(p) == me { own } else { other };
        self.near_position = extrapolation::all(host, ahead(self.self_ext.get(), self.near_ext.get()), self.ext_smooth.get());
        self.boxes = extrapolation::all(host, ahead(0, self.box_ext.get()), self.box_ext_smooth.get());
        let holes = self.holes(host);
        self.place_all(host, holes);
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        let (full, fade) = (self.render_time.get() * 1000.0, self.fade_time.get() * 1000.0);
        // the render time takes away from the fading instead of coming before it, as in the addon
        self.fading.draw(&mut r, &self.style, |age| 1.0 - (age + full).min(fade) / fade);
        r.flush(&mut *event.draw);
    }
}
