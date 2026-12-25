//! `AutoLogPlus` (Numby Hack).
use super::CATEGORY;
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::settings::{Setting, Settings, boolean, int, string};
use meteor_client::{modules, player, player_ops, utils};
use mod_api::{ClientHost, Text};

meteor_client::meteor_enum! {
    pub enum Axis { X => "X", Z => "Z" }
}
meteor_client::meteor_enum! {
    pub enum YLogMode { Above => "Above", Bellow => "Bellow" }
}
meteor_client::meteor_enum! {
    pub enum Dimension { Overworld => "Overworld", Nether => "Nether", End => "End" }
}

struct AutoLogPlus {
    time_log: Setting<bool>,
    time: Setting<String>,
    location_log: Setting<bool>,
    one_axis: Setting<bool>,
    axis: Setting<Axis>,
    dimension: Setting<Dimension>,
    x: Setting<i32>,
    z: Setting<i32>,
    radius: Setting<i32>,
    y_log: Setting<bool>,
    y_mode: Setting<YLogMode>,
    y_limit: Setting<i32>,
    ping_log: Setting<bool>,
    ping: Setting<i32>,
    hunger_log: Setting<bool>,
    hunger: Setting<i32>,
    enemy: Setting<bool>,
    toggle_auto_reconnect: Setting<bool>,
    toggle_off: Setting<bool>,
}

pub fn register() {
    modules::add(
        Info::new(CATEGORY, "auto-log+", "Disconnects you when a specific condition is reached. (Numby Hack by cqb13)"),
        AutoLogPlus::new,
    );
}

impl AutoLogPlus {
    fn new(settings: &Settings) -> Self {
        let t = settings.group("Time Log");
        let l = settings.group("Location Log");
        let p = settings.group("Ping Log");
        let h = settings.group("Hunger Log");
        let g = settings.default_group();
        let when = |s: &Setting<bool>| {
            let s = s.clone();
            move || s.get()
        };
        let time_log = t.add(boolean("time-log", "Logs you out after at a set time.", false));
        let time = t.add(string("time", "The time to log you out (uses 24 hour time).", "12:00").visible(when(&time_log)));
        let location_log = l.add(boolean("location-log", "Disconnects when you reach set coordinates.", false));
        let one_axis = l.add(
            boolean("one-axis-log", "Disconnects when you reach set coordinates on a specific axis.", false).visible(when(&location_log)),
        );
        let axis = l.add(Axis::setting("select-axis", "The axis with the exact log coords.", Axis::X).visible(when(&one_axis)));
        let dimension =
            l.add(Dimension::setting("dimension", "Dimension for the coords.", Dimension::Nether).visible(when(&location_log)));
        let whole = (f64::from(i32::MIN), f64::from(i32::MAX));
        let x = l.add(
            int("x-coords", "The X coords it should log you out.", 0)
                .range(whole.0, whole.1)
                .slider(whole.0, whole.1)
                .visible(when(&location_log)),
        );
        let z = l.add(
            int("z-coords", "The Z coords it should log you out.", -1000)
                .range(whole.0, whole.1)
                .slider(whole.0, whole.1)
                .visible(when(&location_log)),
        );
        let radius = l.add(
            int("radius", "The distance around the destination to log out at.", 64).min(0).slider(0, 256).visible(when(&location_log)),
        );
        let y_log = l.add(boolean("y-log", "Disconnects if you go above or bellow a set Y level", false));
        let y_mode = l.add(
            YLogMode::setting("y-log-mode", "Log out if you are above or bellow the set level", YLogMode::Bellow).visible(when(&y_log)),
        );
        let y_limit = l.add(
            int("y-log-limit", "The y level at which the log out will trigger", 81).slider(-64, 320).visible(when(&y_log)),
        );
        let ping_log = p.add(boolean("ping-log", "Disconnects when your ping is above a certain value.", false));
        let ping = p.add(int("ping-value", "", 1000).range(0, 10000).slider(0, 10000).visible(when(&ping_log)));
        let hunger_log = h.add(boolean("hunger-log", "Disconnects when your hunger falls bellow a certain value.", false));
        let hunger = h.add(int("hunger-threshold", "", 6).range(0, 20).slider(0, 20).visible(when(&hunger_log)));
        AutoLogPlus {
            enemy: g.add(boolean(
                "enemy",
                "Disconnects when a player not on your friends list appears in render distance.",
                false,
            )),
            toggle_auto_reconnect: g.add(boolean("toggle-auto-reconnect", "Turns off auto reconnect when disconnecting.", true)),
            toggle_off: g.add(boolean("toggle-off", "Disables Time Log after usage.", true)),
            time_log,
            time,
            location_log,
            one_axis,
            axis,
            dimension,
            x,
            z,
            radius,
            y_log,
            y_mode,
            y_limit,
            ping_log,
            ping,
            hunger_log,
            hunger,
        }
    }

    /// Why to leave now, in the order the addon asks.
    fn reason(&self, host: &dyn ClientHost) -> Option<String> {
        let me = utils::me(host)?;
        if self.enemy.get() {
            let stranger = utils::entities(host).into_iter().find(|e| *e != me && utils::is_player(host, *e) && !utils::is_friend(host, *e));
            if let Some(e) = stranger {
                return Some(format!("A non trusted player [{}] has entered your render distance.", utils::entity_name(host, e)));
            }
        }
        if self.hunger_log.get() && player_ops::food_level() < self.hunger.get() {
            return Some(format!("Your hunger level fell bellow {}", self.hunger.get()));
        }
        if self.ping_log.get() {
            if let Some(ping) = host.client_session().client_latency().filter(|p| i64::from(*p) >= i64::from(self.ping.get())) {
                return Some(format!("High ping [{ping}]"));
            }
        }
        if self.time_log.get() {
            let now = utils::local_time();
            if format!("{:02}:{:02}", now.hour, now.minute) == self.time.get() {
                return Some(format!("Log time has been reached {}.", self.time.get()));
            }
        }
        let at = player::position(host);
        if self.location_log.get() && self.here(host) {
            let near = |v: f64, to: i32| {
                let r = self.radius.get();
                v <= f64::from(to.wrapping_add(r)) && v >= f64::from(to.wrapping_sub(r))
            };
            let (x, z) = (near(at[0], self.x.get()), near(at[2], self.z.get()));
            let one = self.one_axis.get() && if self.axis.get() == Axis::X { x } else { z };
            if x && z || one {
                return Some("You have reached your destination".to_owned());
            }
        }
        if self.y_log.get() {
            let limit = self.y_limit.get();
            match self.y_mode.get() {
                YLogMode::Above if at[1] > f64::from(limit) => return Some(format!("You have crossed above {limit}")),
                YLogMode::Bellow if at[1] < f64::from(limit) => return Some(format!("You have crossed bellow {limit}")),
                _ => {}
            }
        }
        None
    }

    fn here(&self, host: &dyn ClientHost) -> bool {
        let wanted = match self.dimension.get() {
            Dimension::Overworld => utils::Dimension::Overworld,
            Dimension::Nether => utils::Dimension::Nether,
            Dimension::End => utils::Dimension::End,
        };
        utils::Dimension::now(host) == wanted
    }
}

impl Behaviour for AutoLogPlus {
    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let Some(reason) = self.reason(host) else { return };
        if self.toggle_auto_reconnect.get() {
            if let Some(reconnect) = modules::get("auto-reconnect").filter(|r| r.is_active()) {
                modules::toggle(&reconnect, host);
            }
        }
        let _ = host.disconnect(Some(Text::literal(format!("[Auto Log+] {reason}"))));
        if self.toggle_off.get() {
            m.queue_toggle();
        }
    }
}
