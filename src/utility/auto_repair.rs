//! `AutoRepair` (Meteorist).
use super::CATEGORY;
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::settings::{Setting, Settings, boolean, int, string};
use meteor_client::{chat, inv, mobs, utils};
use mod_api::{ClientHost, EquipmentSlot};

meteor_client::meteor_enum! {
    pub enum Mode { Total => "Total", Percentage => "Percentage" }
}

struct Slot {
    slot: EquipmentSlot,
    enabled: Setting<bool>,
    command: Setting<String>,
    mode: Setting<Mode>,
    least: Setting<i32>,
    least_percent: Setting<i32>,
    delay: Setting<i32>,
    timer: i32,
}

struct AutoRepair {
    slots: Vec<Slot>,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(CATEGORY, "auto-repair", "Sends repair commands for equipped items when durability is low. (Meteorist by zgoly)"),
        AutoRepair::new,
    );
}

/// The settings of one slot: its name, then the texts that name it.
macro_rules! slot {
    ($settings:expr, $slot:ident, $name:literal) => {{
        let g = $settings.group($name);
        let mode = g.add(Mode::setting(
            "mode",
            "Total - calculate item durability in numbers; Percentage - calculate item durability in percentage.",
            Mode::Percentage,
        ));
        let (total, percent) = (mode.clone(), mode.clone());
        Slot {
            slot: EquipmentSlot::$slot,
            enabled: g.add(boolean("enabled", concat!("Enable durability check for the ", $name, " slot."), true)),
            command: g.add(string("repair-command", concat!("Command to repair the ", $name, " slot."), concat!("/repair ", $name))),
            least: g.add(
                int("min-durability", concat!("Minimum durability for the ", $name, " slot."), 10)
                    .min(1)
                    .slider(1, 1000)
                    .visible(move || total.get() == Mode::Total),
            ),
            least_percent: g.add(
                int("min-durability-percentage", concat!("Minimum durability percentage for the ", $name, " slot."), 10)
                    .min(1)
                    .slider(1, 100)
                    .visible(move || percent.get() == Mode::Percentage),
            ),
            delay: g.add(int("delay", "Delay after sending a command in ticks (20 ticks = 1 sec).", 20).min(1).slider(1, 40)),
            mode,
            timer: 0,
        }
    }};
}

impl AutoRepair {
    fn new(settings: &Settings) -> Self {
        AutoRepair {
            slots: vec![
                slot!(settings, Head, "head"),
                slot!(settings, Chest, "chest"),
                slot!(settings, Legs, "legs"),
                slot!(settings, Feet, "feet"),
                slot!(settings, MainHand, "mainhand"),
                slot!(settings, OffHand, "offhand"),
            ],
        }
    }
}

impl Behaviour for AutoRepair {
    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let Some(me) = utils::me(host) else { return };
        for s in &mut self.slots {
            if !s.enabled.get() {
                continue;
            }
            let Some(stack) = mobs::equipment(host, me, s.slot) else { continue };
            let Some(left) = inv::durability_left(host, &stack) else { continue };
            if s.timer < s.delay.get() {
                s.timer += 1;
                continue;
            }
            let low = match s.mode.get() {
                Mode::Total => left <= s.least.get(),
                Mode::Percentage => left * 100 / inv::max_damage(host, &stack) as i32 <= s.least_percent.get(),
            };
            if low {
                chat::send_player_msg(host, &s.command.get(), true);
                s.timer = 0;
            }
        }
    }
}
