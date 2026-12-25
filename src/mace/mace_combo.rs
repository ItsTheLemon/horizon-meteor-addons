//! `MaceCombo` (Nora Tweaks): goes on hitting after the first mace smash, thrown up again by wind charges.
use super::{CATEGORY, MACE, combat::is_mace};
use meteor_client::game::{self, SwingMode};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::settings::{Setting, Settings, boolean, double, int};
use meteor_client::{interact, inv, mobs, player, rotations, utils};
use mod_api::{ClientHost, EntityRef, Text};
use std::cell::Cell;

pub const WIND_CHARGE: &str = "minecraft:wind_charge";

thread_local! {
    /// `isUsingWindCharge`: Wind Charge Jump keeps out of the combo's own throws.
    static USING: Cell<bool> = const { Cell::new(false) };
}

pub fn using_wind_charge() -> bool {
    USING.get()
}

struct MaceCombo {
    attack_range: Setting<f64>,
    target_range: Setting<f64>,
    auto_rotate: Setting<bool>,
    chat_feedback: Setting<bool>,
    max_combo_time: Setting<i32>,
    lock_first_mace: Setting<bool>,
    instant_wind_charge: Setting<bool>,
    wind_charge_delay: Setting<i32>,
    optimize_pitch: Setting<bool>,
    wait_for_attack_indicator: Setting<bool>,
    close_attack_range: Setting<f64>,
    state: State,
}

struct State {
    /// The combo's target, while there is a combo.
    target: Option<EntityRef>,
    combo_ticks: i32,
    hits: i32,
    attack_cooldown: i32,
    has_launched: bool,
    awaiting_ground_combo: bool,
    last_on_ground: bool,
    jump_ticks: i32,
    saved_slot: Option<i32>,
    first_mace_slot: Option<i32>,
    throw_delay: i32,
}

impl State {
    const NEW: State = State {
        target: None,
        combo_ticks: 0,
        hits: 0,
        attack_cooldown: 0,
        has_launched: false,
        awaiting_ground_combo: false,
        last_on_ground: false,
        jump_ticks: 0,
        saved_slot: None,
        first_mace_slot: None,
        throw_delay: 0,
    };
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "mace-combo",
            "Auto-attacks targets and chains mace combos with wind charges. (Nora Tweaks by noramibu)",
        ),
        MaceCombo::new,
    );
}

fn is_wind_charge(host: &dyn ClientHost, slot: i32) -> bool {
    inv::is(host, inv::stack(host, slot).as_ref(), WIND_CHARGE)
}

fn wind_charge_slot(host: &dyn ClientHost) -> Option<i32> {
    (0..9).find(|i| is_wind_charge(host, *i))
}

fn has_wind_charges(host: &dyn ClientHost) -> bool {
    is_wind_charge(host, inv::OFFHAND) || wind_charge_slot(host).is_some()
}

fn distance_to(host: &dyn ClientHost, e: EntityRef) -> f64 {
    super::distance_sq(host, e).sqrt()
}

fn select(slot: i32) {
    interact::select_slot(slot as u8);
}

impl MaceCombo {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let c = settings.group("Combat");
        let attack_range =
            g.add(double("attack-range", "Maximum range to auto-attack target.", 4.5).min(2).max(8).slider_max(6));
        let target_range = g.add(
            double("target-range", "Maximum range to maintain target tracking.", 12.0).min(5).max(20).slider_max(15),
        );
        let auto_rotate = c.add(boolean("auto-rotate", "Automatically rotate to face target.", true));
        let chat_feedback = c.add(boolean("chat-feedback", "Show combo status messages.", true));
        let max_combo_time =
            c.add(int("max-combo-time", "Maximum combo duration in seconds.", 30).min(3).max(60).slider_max(45));
        let lock_first_mace = c.add(boolean(
            "lock-first-mace",
            "Lock to the first mace found, preventing manual switching during combo.",
            false,
        ));
        let instant_wind_charge = c.add(boolean(
            "instant-wind-charge",
            "Use wind charge immediately when landing without delay.",
            true,
        ));
        let shown = instant_wind_charge.clone();
        let wind_charge_delay = c.add(
            int("wind-charge-delay", "Delay in ticks before jumping after wind charge (20 ticks = 1 second).", 1)
                .min(0)
                .max(10)
                .slider_max(5)
                .visible(move || !shown.get()),
        );
        let optimize_pitch = c.add(boolean(
            "optimize-pitch",
            "Set pitch to 85° instead of 90° for better wind charge trajectory and jump height.",
            true,
        ));
        let wait_for_attack_indicator = c.add(boolean(
            "wait-for-attack-indicator",
            "Wait for attack indicator to be full before attacking, unless very close to landing.",
            true,
        ));
        let shown = wait_for_attack_indicator.clone();
        let close_attack_range = c.add(
            double(
                "close-attack-range",
                "Range where attack indicator is ignored and attack happens immediately.",
                2.5,
            )
            .min(1)
            .max(5)
            .slider_max(4)
            .visible(move || shown.get()),
        );
        MaceCombo {
            attack_range,
            target_range,
            auto_rotate,
            chat_feedback,
            max_combo_time,
            lock_first_mace,
            instant_wind_charge,
            wind_charge_delay,
            optimize_pitch,
            wait_for_attack_indicator,
            close_attack_range,
            state: State::NEW,
        }
    }

    fn reset(&mut self) {
        self.state = State::NEW;
        USING.set(false);
    }

    fn say(&self, host: &mut dyn ClientHost, message: &str) {
        if self.chat_feedback.get() {
            let _ = host.chat_line(Text::literal(format!("§8[§6Nora Tweaks§8] {message}")));
        }
    }

    fn timers(&mut self, host: &mut dyn ClientHost) {
        if self.state.jump_ticks > 0 {
            self.state.jump_ticks -= 1;
            if self.state.jump_ticks == 0 {
                let v = utils::me(host).and_then(|e| e.velocity(host)).unwrap_or_default();
                game::set_velocity([v[0], 0.6, v[2]]);
                self.say(host, "§bJump executed!");
            }
        }
        if self.state.throw_delay > 0 {
            self.state.throw_delay -= 1;
            if self.state.throw_delay == 0 {
                if let Some(slot) = self.state.saved_slot.take() {
                    select(slot);
                    self.say(host, &format!("§7Switched back to mace (slot {slot})"));
                }
                USING.set(false);
            }
        }
        if USING.get() && self.state.throw_delay == 0 && self.state.jump_ticks == 0 && self.state.combo_ticks % 200 == 0 {
            self.say(host, "§cResetting stuck wind charge state");
            USING.set(false);
            self.state.saved_slot = None;
        }
    }

    fn end_combo(&mut self, host: &mut dyn ClientHost, reason: &str) {
        self.say(host, &format!("§7Combo ended: {reason} Hits: {}", self.state.hits));
        self.reset();
    }

    /// With `lock-first-mace`, back to the mace of the first hit, or to any.
    fn keep_mace(&self, host: &dyn ClientHost) {
        let held = [inv::main_hand(host), inv::off_hand(host)];
        if !self.lock_first_mace.get() || held.iter().any(|s| inv::is(host, s.as_ref(), MACE)) {
            return;
        }
        if let Some(slot) = self.state.first_mace_slot.into_iter().chain(0..9).find(|i| is_mace(host, *i)) {
            select(slot);
        }
    }

    /// Whether the attack indicator is full, or the target too close to wait for it.
    fn ready(&self, host: &dyn ClientHost, target: EntityRef) -> bool {
        !self.wait_for_attack_indicator.get()
            || distance_to(host, target) <= self.close_attack_range.get()
            || host.local_attack_strength_scale(0.0).unwrap_or(1.0) >= 1.0
    }

    fn auto_attack(&mut self, host: &mut dyn ClientHost, target: EntityRef) {
        self.keep_mace(host);
        if self.auto_rotate.get() {
            let (yaw, pitch) = player::angles(host, target.position(host).unwrap_or_default());
            rotations::rotate(yaw, pitch, 0);
        }
        game::attack(target);
        game::attack_swing(false, SwingMode::Both);
        self.state.hits += 1;
        self.state.attack_cooldown = 20;
        self.state.has_launched = false;
        self.state.awaiting_ground_combo = true;
    }

    /// Throws a wind charge from the off hand or the hotbar; false if there is none.
    fn throw(&mut self, host: &mut dyn ClientHost) -> bool {
        if is_wind_charge(host, inv::OFFHAND) {
            USING.set(true);
            self.use_wind_charge(host);
            self.say(host, "§bUsing wind charge (off-hand)");
            return true;
        }
        let Some(slot) = wind_charge_slot(host) else {
            self.say(host, "§cNo wind charge found in hotbar!");
            return false;
        };
        self.state.saved_slot = Some(inv::selected(host));
        select(slot);
        USING.set(true);
        self.use_wind_charge(host);
        self.say(host, &format!("§bSwitched to wind charge (slot {slot})"));
        true
    }

    fn use_wind_charge(&mut self, host: &mut dyn ClientHost) {
        let [yaw, _] = game::look();
        game::set_look([yaw, if self.optimize_pitch.get() { 85.0 } else { 90.0 }]);
        let offhand = is_wind_charge(host, inv::OFFHAND);
        if offhand || is_wind_charge(host, inv::selected(host)) {
            game::use_item(offhand);
            game::interact_swing(offhand, SwingMode::Client);
            self.say(host, &format!("§bWind Charge used ({}-hand)!", if offhand { "off" } else { "main" }));
        } else {
            self.say(host, "§cError: No wind charge in hand!");
        }
        self.state.jump_ticks = if self.instant_wind_charge.get() { 2 } else { self.wind_charge_delay.get() + 2 };
        self.state.throw_delay = 5;
    }

    fn ground_contact(&mut self, host: &mut dyn ClientHost) {
        let on_ground = player::on_ground(host);
        if self.state.awaiting_ground_combo && !self.state.last_on_ground && on_ground {
            if !has_wind_charges(host) {
                self.say(host, "§cNo wind charges available!");
            } else if !USING.get() {
                self.throw(host);
            }
            self.state.awaiting_ground_combo = false;
        }
        self.state.last_on_ground = on_ground;
    }
}

impl Behaviour for MaceCombo {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.reset();
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.reset();
    }

    /// The first smash by hand starts the combo.
    fn attack_packet(&mut self, _m: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        if self.state.target.is_some() || !is_mace(host, inv::selected(host)) || game::fall_distance() < 1.5 {
            return false;
        }
        let Some(e) = utils::entities(host).into_iter().find(|e| e.id() == id) else { return false };
        if mobs::is_living(host, e) {
            self.state.first_mace_slot = Some(inv::selected(host));
            self.state.target = Some(e);
            self.state.combo_ticks = 0;
            self.state.hits = 1;
            self.say(host, "§aMace combo started! (Using wind charges)");
        }
        false
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.timers(host);
        let Some(target) = self.state.target else { return };
        self.state.combo_ticks += 1;
        self.state.attack_cooldown = (self.state.attack_cooldown - 1).max(0);
        if self.state.combo_ticks > self.max_combo_time.get() * 20 {
            return self.end_combo(host, "Combo timed out!");
        }
        let at = target.position(host).filter(|_| !player::is_dead(host, target));
        let Some(at) = at else { return self.end_combo(host, "Target lost!") };
        let me = player::position(host);
        if (me[0] - at[0]).powi(2) + (me[2] - at[2]).powi(2) > self.target_range.get().powi(2) {
            return self.end_combo(host, "Target too far!");
        }
        self.keep_mace(host);

        let velocity = utils::me(host).and_then(|e| e.velocity(host)).unwrap_or_default();
        let fall = game::fall_distance();
        if velocity[1] > 0.5 || fall > 3.0 {
            self.state.has_launched = true;
        }
        let in_range = |host: &dyn ClientHost, range: f64| distance_to(host, target) <= range;
        let range = self.attack_range.get();
        if !player::on_ground(host)
            && fall >= 1.5
            && self.state.attack_cooldown == 0
            && self.state.has_launched
            && in_range(host, range)
            && self.ready(host, target)
        {
            self.auto_attack(host, target);
        }
        if player::on_ground(host)
            && self.state.attack_cooldown == 0
            && !self.state.awaiting_ground_combo
            && in_range(host, range)
            && !in_range(host, 2.0)
            && !USING.get()
            && has_wind_charges(host)
            && self.ready(host, target)
            && self.throw(host)
        {
            self.state.attack_cooldown = 30;
        }
        self.ground_contact(host);
    }
}
