//! `HoleSnap` (BlackOut).
use super::CATEGORY;
use super::blackout::geometry::{P, containing, distance, offset, shift, yaw_to};
use super::blackout::holes::{Hole, Search, hole};
use super::blackout::module::disable;
use super::blackout::world;
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::modules::world::timer;
use meteor_client::motion::{In, Me, PlayerMove};
use meteor_client::player;
use meteor_client::settings::{Setting, Settings, boolean, double, int};
use mod_api::ClientHost;

struct HoleSnap {
    jump: Setting<bool>,
    jump_cooldown: Setting<i32>,
    range: Setting<i32>,
    down_range: Setting<i32>,
    collisions_to_disable: Setting<i32>,
    rubberbands_to_disable: Setting<i32>,
    speed: Setting<f64>,
    boost: Setting<bool>,
    boosted_speed: Setting<f64>,
    boost_ticks: Setting<i32>,
    timer: Setting<f64>,
    single_target: Setting<bool>,
    depth: Setting<i32>,
    single: Setting<bool>,
    double: Setting<bool>,
    quad: Setting<bool>,
    target: Option<Hole>,
    collisions: i32,
    rubberbands: i32,
    ticks: i32,
    boost_left: i32,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(CATEGORY, "hole-snap", "For the times when you cant even press W. (BlackOut by OLEPOSSU and KassuK)"),
        HoleSnap::new,
    );
}

impl HoleSnap {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let jump = g.add(boolean("jump", "Jumps to the hole (very useful).", false));
        let on = jump.clone();
        let jump_cooldown =
            g.add(int("jump-cooldown", "Ticks between jumps.", 5).min(0).slider_max(100).visible(move || on.get()));
        let range = g.add(int("range", "Horizontal range for finding holes.", 3).range(0, 5).slider_max(5));
        let down_range = g.add(int("down-range", "Vertical range for finding holes.", 3).range(0, 5).slider_max(5));
        let collisions_to_disable = g.add(int("collisions-to-disable", "0 = doesn't disable.", 15).min(0).slider(0, 100));
        let rubberbands_to_disable = g.add(int("rubberbands-to-disable", "0 = doesn't disable.", 1).min(0).slider(0, 100));
        let g = settings.group("Speed");
        let speed = g.add(double("speed", "Movement Speed.", 0.2873).min(0).slider_max(1));
        let boost = g.add(boolean("speed-boost", "Moves at another speed for the first ticks.", false));
        let boosted = || {
            let on = boost.clone();
            move || on.get()
        };
        let boosted_speed = g.add(double("boosted-speed", "Movement Speed.", 0.5).min(0).slider_max(1).visible(boosted()));
        let boost_ticks = g.add(
            int("boost-ticks", "How many boosted speed packets should be sent before returning to normal speed.", 3)
                .min(1)
                .slider_max(10)
                .visible(boosted()),
        );
        let timer = g.add(double("timer", "Sends packets faster.", 10.0).min(0).slider_max(100));
        let g = settings.group("Hole");
        HoleSnap {
            jump,
            jump_cooldown,
            range,
            down_range,
            collisions_to_disable,
            rubberbands_to_disable,
            speed,
            boost,
            boosted_speed,
            boost_ticks,
            timer,
            single_target: g.add(boolean("single-target", "Only chooses target hole once.", true)),
            depth: g.add(int("hole-depth", "How deep a hole has to be.", 3).range(1, 5).slider(1, 5)),
            single: g.add(boolean("single-holes", "Targets single block holes.", true)),
            double: g.add(boolean("double-holes", "Targets double holes.", true)),
            quad: g.add(boolean("quad-holes", "Targets quad holes.", true)),
            target: None,
            collisions: 0,
            rubberbands: 0,
            ticks: 0,
            boost_left: 0,
        }
    }

    fn find(&self, host: &dyn ClientHost) -> Option<Hole> {
        let search = Search {
            single: self.single.get(),
            double: self.double.get(),
            quad: self.quad.get(),
            depth: self.depth.get(),
            floor: true,
        };
        let at = player::position(host);
        let feet = containing(at);
        let range = self.range.get();
        let mut closest: Option<Hole> = None;
        for x in -range..=range {
            for y in -self.down_range.get()..1 {
                // the addon leaves the southern edge out
                for z in -range..range {
                    let Some(h) = hole(host, offset(feet, [x, y, z]), search) else { continue };
                    if y == 0 && h.positions.contains(&feet) {
                        return Some(h);
                    }
                    if closest.as_ref().is_none_or(|c| distance(h.middle, at) < distance(c.middle, at)) {
                        closest = Some(h);
                    }
                }
            }
        }
        closest
    }

    fn blocked(&self, host: &dyn ClientHost) -> bool {
        self.single_target.get()
            && self.target.as_ref().is_some_and(|h| h.positions.iter().any(|p| world::collidable(host, *p)))
    }

    fn towards(&mut self, m: &Module, me: Me, e: &mut PlayerMove, middle: P) {
        let host = me.host();
        let at = me.body().pos;
        let bb = world::my_box(host);
        let grounded = world::inside(host, shift(bb, [0.0, -0.05, 0.0]));
        if at[0] == middle[0] && at[2] == middle[2] {
            if at[1] == middle[1] {
                disable(m, host, "in hole");
            } else if grounded {
                disable(m, host, "hole unreachable");
                return;
            }
            e.set_xz(me, 0.0, 0.0);
            return;
        }
        let speed = if self.boost_left > 0 { self.boosted_speed.get() } else { self.speed.get() };
        let yaw = f64::from(yaw_to(at, middle) as f32 + 90.0).to_radians();
        let (x, z) = (speed * yaw.cos(), speed * yaw.sin());
        if world::inside(host, shift(bb, [x, 0.0, z])) {
            self.collisions += 1;
            if self.collisions >= self.collisions_to_disable.get() && self.collisions_to_disable.get() > 0 {
                disable(m, host, "collided");
            }
        } else {
            self.collisions = 0;
        }
        if self.ticks > 0 {
            self.ticks -= 1;
        } else if grounded && self.jump.get() {
            self.ticks = self.jump_cooldown.get();
            e.set_y(me, 0.42);
        }
        self.boost_left -= 1;
        let least = |v: f64, d: f64| if v.abs() < d.abs() { v } else { d };
        e.set_xz(me, least(x, middle[0] - at[0]), least(z, middle[2] - at[2]));
    }
}

impl Behaviour for HoleSnap {
    fn moves_player(&self) -> bool {
        true
    }

    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.target = self.find(host);
        self.rubberbands = 0;
        self.ticks = 0;
        self.boost_left = if self.boost.get() { self.boost_ticks.get() } else { 0 };
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        timer::set_override(timer::OFF);
    }

    fn packet_received(&mut self, m: &Module, me: Me, packet: &mut In) -> bool {
        let limit = self.rubberbands_to_disable.get();
        if matches!(packet, In::Position { .. }) && limit > 0 {
            self.rubberbands += 1;
            if self.rubberbands >= limit {
                disable(m, me.host(), "rubberbanding");
            }
        }
        true
    }

    fn player_move(&mut self, m: &Module, me: Me, e: &mut PlayerMove) {
        let hole = if self.single_target.get() { self.target.clone() } else { self.find(me.host()) };
        match hole.filter(|_| !self.blocked(me.host())) {
            Some(h) => {
                timer::set_override(self.timer.get());
                self.towards(m, me, e, h.middle);
            }
            None => disable(m, me.host(), "no hole found"),
        }
    }
}
