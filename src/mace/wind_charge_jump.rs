//! `WindChargeJump` (Nora Tweaks).
use super::{CATEGORY, mace_combo};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::motion::{Me, Out};
use meteor_client::settings::{Setting, Settings, boolean, double, int};
use meteor_client::{game, inv};
use mod_api::ClientHost;

struct WindChargeJump {
    pitch_threshold: Setting<f64>,
    require_looking_down: Setting<bool>,
    only_on_ground: Setting<bool>,
    jump_delay: Setting<i32>,
    chat_feedback: Setting<bool>,
    ticks: i32,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "wind-charge-jump",
            "Automatically jumps when you throw a wind charge underneath yourself. (Nora Tweaks by noramibu)",
        ),
        WindChargeJump::new,
    );
}

impl WindChargeJump {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        WindChargeJump {
            pitch_threshold: g.add(
                double(
                    "pitch-threshold",
                    "Minimum downward pitch angle when throwing to trigger auto-jump (0 = horizontal, 90 = straight down).",
                    50.0,
                )
                .min(0)
                .max(90)
                .slider_max(90),
            ),
            require_looking_down: g.add(boolean(
                "require-looking-down",
                "Only auto-jump when looking downward when throwing the wind charge.",
                true,
            )),
            only_on_ground: g.add(boolean("only-on-ground", "Only auto-jump when player is on the ground.", true)),
            jump_delay: g.add(int("jump-delay", "Delay in ticks before jumping.", 1).min(0).slider(0, 10)),
            chat_feedback: g.add(boolean("chat-feedback", "Send a chat message when wind charge jump is triggered.", false)),
            ticks: 0,
        }
    }
}

impl Behaviour for WindChargeJump {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.ticks = 0;
    }

    fn packet_sending(&mut self, m: &Module, me: Me, packet: &mut Out) -> bool {
        if mace_combo::using_wind_charge() || !matches!(packet, Out::UseItem { .. }) {
            return true;
        }
        let host = me.host();
        let held = [inv::main_hand(host), inv::off_hand(host)];
        if !held.iter().any(|s| inv::is(host, s.as_ref(), mace_combo::WIND_CHARGE)) {
            return true;
        }
        let body = me.body();
        let looks_up = self.require_looking_down.get() && f64::from(body.pitch) < self.pitch_threshold.get();
        if !(self.only_on_ground.get() && !body.on_ground || looks_up) {
            self.ticks = self.jump_delay.get();
            if self.chat_feedback.get() {
                m.info(host, "Wind Charge Jump triggered!");
            }
        }
        true
    }

    fn tick_pre(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        if self.ticks > 0 {
            self.ticks -= 1;
            if self.ticks == 0 {
                game::jump();
            }
        }
    }
}
