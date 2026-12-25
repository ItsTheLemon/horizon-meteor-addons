//! `MaceKillModule`, "macemiss" (Quzr Addon): teleports next to a target near by, and falls on it.
use super::combat::{self, Config};
use super::targeting::{self, SortPriority, TargetFilter};
use super::{CATEGORY, distance_sq, inv_helper, totems};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::settings::{Setting, Settings, boolean, double, int, strings};
use meteor_client::{player, utils};
use mod_api::{ClientHost, EntityRef};

meteor_client::meteor_enum! {
    pub enum DrainMode { List => "LIST", Incremental => "INCREMENTAL" }
}

#[derive(Clone, Copy)]
enum Phase {
    Idle,
    StartDelay,
    ReturnDelay,
}

struct MaceKill {
    range: Setting<f64>,
    move_distance: Setting<f64>,
    swing_hand: Setting<bool>,
    require_full_cooldown: Setting<bool>,
    teleport_delay: Setting<i32>,
    spam_rotations: Setting<bool>,
    auto_totem: Setting<bool>,
    sync_client_pos: Setting<bool>,
    predict: Setting<bool>,
    predict_ticks: Setting<i32>,
    enable_armor_destroy: Setting<bool>,
    ignore_armor_value: Setting<i32>,
    destroy_heights: Setting<Vec<String>>,
    kill_heights: Setting<Vec<String>>,
    bypass_totem: Setting<bool>,
    detect_totem: Setting<bool>,
    totems_to_pop: Setting<i32>,
    target_players: Setting<bool>,
    target_hostiles: Setting<bool>,
    target_animals: Setting<bool>,
    target_others: Setting<bool>,
    sort_priority: Setting<SortPriority>,
    phase: Phase,
    delay_ticks: i32,
    original_pos: Option<[f64; 3]>,
    target_pos: [f64; 3],
    target: Option<EntityRef>,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(CATEGORY, "macemiss", "Teleport next to target and VClip jump attack. (Quzr Addon by Qazr1234)"),
        MaceKill::new,
    );
}

impl MaceKill {
    fn new(settings: &Settings) -> Self {
        let general = settings.default_group();
        let targeting = settings.group("Targeting");
        let kill = settings.group("Kill Heights");
        let destroy = settings.group("Armor Break Heights");
        let totem = settings.group("Totem Bypass");

        let range =
            general.add(double("Range", "Distance to detect nearby entities", 20.0).min(1).max(200).slider(1, 128));
        let move_distance =
            general.add(double("Move Step", "Max distance per move packet", 20.0).min(1).max(128).slider(1, 128));
        let swing_hand = general.add(boolean("Swing Hand", "Swing hand client-side on attack", false));
        let require_full_cooldown =
            general.add(boolean("Require Full Cooldown", "Only attack when weapon cooldown is full", false));
        let teleport_delay =
            general.add(int("Teleport Delay", "Ticks to wait after teleport, 0 = no delay", 5).range(0, 20));
        let spam_rotations =
            general.add(boolean("Spam Rotations", "Send 4 rotation packets before the first teleport", false));
        let auto_totem = general.add(boolean("Auto Totem", "Auto-switch back to a totem after attacking", false));
        let sync_client_pos =
            general.add(boolean("Sync Client Position", "Also update the client-side position", false));
        let predict = general.add(boolean("Predict Position", "Predict target position from velocity", true));
        let shown = predict.clone();
        let predict_ticks = general.add(
            int("Predict Ticks", "Ticks to predict ahead", 5).min(1).slider_max(20).visible(move || shown.get()),
        );
        let enable_armor_destroy = general.add(boolean(
            "Armor Break",
            "Attack with break heights until target armor is low",
            false,
        ));
        let shown = enable_armor_destroy.clone();
        let ignore_armor_value = general.add(
            int("Armor Threshold", "Switch to kill heights when target armor is at or below this", 0)
                .min(0)
                .max(4)
                .slider_max(4)
                .visible(move || shown.get()),
        );

        let target_players = targeting.add(boolean("Players", "Target players", true));
        let target_hostiles = targeting.add(boolean("Hostile Mobs", "Target hostile mobs", true));
        let target_animals = targeting.add(boolean("Animals", "Target animals", true));
        let target_others = targeting.add(boolean("Other Entities", "Target other entities", false));
        let sort_priority = targeting.add(SortPriority::setting(
            "Priority",
            "Nearest / crosshair angle / lowest health",
            SortPriority::Distance,
        ));

        let shown = enable_armor_destroy.clone();
        let destroy_heights = destroy.add(
            strings("Armor Break Heights", "Heights used for armor breaking", &["30", "60"])
                .visible(move || shown.get()),
        );
        let kill_heights = kill.add(strings("Kill Heights", "Heights used for kills", &["10", "20", "30"]));

        let bypass_totem = totem.add(boolean(
            "Totem Bypass",
            "Drain totems with multi-height hits, then kill at full height",
            false,
        ));
        let on = || {
            let b = bypass_totem.clone();
            move || b.get()
        };
        let detect_totem = totem.add(
            boolean("Detect Totem", "Only drain if the target is actually holding a totem", true).visible(on()),
        );
        // these five are shown but read by nothing in Java either
        let drain_mode = totem.add(
            DrainMode::setting(
                "Drain Mode",
                "List: use custom height list | Incremental: base + step per hit",
                DrainMode::List,
            )
            .visible(on()),
        );
        let mode = |wanted: DrainMode| {
            let (b, d) = (bypass_totem.clone(), drain_mode.clone());
            move || b.get() && d.get() == wanted
        };
        totem.add(
            strings("Drain Heights", "Heights used to drain totems before the kill", &["4", "8", "12", "16"])
                .visible(mode(DrainMode::List)),
        );
        totem.add(
            int("Base Drain Height", "Starting height for incremental drain attacks", 4)
                .min(1)
                .max(50)
                .slider_max(50)
                .visible(mode(DrainMode::Incremental)),
        );
        totem.add(
            int("Height Increment", "Added height per drain attack", 4)
                .min(1)
                .max(20)
                .slider_max(20)
                .visible(mode(DrainMode::Incremental)),
        );
        totem.add(
            int("Totem Attacks", "Number of drain attacks before the kill", 4).range(1, 15).slider_max(15).visible(on()),
        );
        let totems_to_pop = totem.add(
            int(
                "Totems To Pop",
                "How many totems to pop (1-198). Hits are fired across ticks so every totem pops reliably",
                24,
            )
            .range(1, 198)
            .slider_max(198)
            .visible(on()),
        );
        totem.add(
            boolean(
                "Single Tick",
                "Totem bypass always fires the whole hit list in one mace smash (required to beat AutoTotem)",
                true,
            )
            .visible(|| false),
        );
        totem.add(
            int("Hits Per Tick", "Unused - totem bypass is always a single smash", 1)
                .range(1, 20)
                .slider_max(20)
                .visible(|| false),
        );

        MaceKill {
            range,
            move_distance,
            swing_hand,
            require_full_cooldown,
            teleport_delay,
            spam_rotations,
            auto_totem,
            sync_client_pos,
            predict,
            predict_ticks,
            enable_armor_destroy,
            ignore_armor_value,
            destroy_heights,
            kill_heights,
            bypass_totem,
            detect_totem,
            totems_to_pop,
            target_players,
            target_hostiles,
            target_animals,
            target_others,
            sort_priority,
            phase: Phase::Idle,
            delay_ticks: 0,
            original_pos: None,
            target_pos: [0.0; 3],
            target: None,
        }
    }

    fn tp_to(&self, host: &dyn ClientHost, to: [f64; 3]) {
        combat::tp_to(host, to, self.move_distance.get(), self.sync_client_pos.get());
    }

    fn delay(&self) -> i32 {
        if self.bypass_totem.get() { 0 } else { self.teleport_delay.get() }
    }

    fn tick_idle(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let filter = TargetFilter {
            players: self.target_players.get(),
            hostiles: self.target_hostiles.get(),
            animals: self.target_animals.get(),
            others: self.target_others.get(),
        };
        self.target = targeting::find_best_target(host, self.range.get(), &filter, self.sort_priority.get());
        let Some(target) = self.target else { return };
        self.original_pos = Some(player::position(host));
        self.target_pos = targeting::predict_position(host, target, self.predict.get(), self.predict_ticks.get());
        if self.spam_rotations.get() {
            combat::send_rotations(4);
        }
        self.tp_to(host, self.target_pos);
        match self.delay() {
            0 => self.execute_and_return(m, host),
            delay => {
                self.phase = Phase::StartDelay;
                self.delay_ticks = delay;
            }
        }
    }

    fn tick_start_delay(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.tp_to(host, self.target_pos);
        self.delay_ticks -= 1;
        if self.delay_ticks > 0 {
            return;
        }
        let range = self.range.get();
        let there = |t: EntityRef| !player::is_dead(host, t) && distance_sq(host, t) <= range * range;
        if self.target.is_some_and(there) {
            self.execute_and_return(m, host);
        } else {
            // Java stays in this phase, and tries again the next tick
            self.return_back(host);
        }
    }

    fn execute_and_return(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if let Some(target) = self.target {
            self.execute_attack(m, host, target);
        }
        self.return_back(host);
        match self.delay() {
            0 => {
                self.phase = Phase::Idle;
                self.target = None;
            }
            delay => {
                self.phase = Phase::ReturnDelay;
                self.delay_ticks = delay;
            }
        }
    }

    fn execute_attack(&self, m: &Module, host: &mut dyn ClientHost, target: EntityRef) {
        let held = totems(host, target);
        let bypass = self.bypass_totem.get()
            && utils::is_player(host, target)
            && (!self.detect_totem.get() || held > 0);
        let mut kill_heights = self.kill_heights.get();
        if bypass {
            let mut count = self.totems_to_pop.get();
            if self.detect_totem.get() {
                count = count.min(held);
            }
            let count = (count + 3).min(combat::MAX_TOTEM_HITS);
            let clearance = utils::me(host).map_or(0, |me| combat::vclip_clearance(host, me));
            kill_heights = combat::totem_bypass_heights(count, clearance);
            if kill_heights.is_empty() {
                m.error(host, "Not enough headroom above target for a mace smash (need open space / taller cave)");
            } else if (kill_heights.len() as i32) < count + 1 {
                m.error(host, &format!("Limited headroom - can only pop ~{} totems here", kill_heights.len() - 1));
            }
        }
        let config = Config {
            move_distance: self.move_distance.get(),
            swing_hand: self.swing_hand.get(),
            auto_totem: self.auto_totem.get(),
            sync_client_pos: self.sync_client_pos.get(),
            enable_armor_destroy: !bypass && self.enable_armor_destroy.get(),
            ignore_armor_value: self.ignore_armor_value.get(),
            destroy_heights: self.destroy_heights.get(),
            kill_heights,
        };
        combat::execute_attack(host, &config, target, self.target_pos);
    }

    fn return_back(&self, host: &dyn ClientHost) {
        if let Some(at) = self.original_pos {
            self.tp_to(host, at);
        }
    }
}

impl Behaviour for MaceKill {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.phase = Phase::Idle;
        self.delay_ticks = 0;
        self.target = None;
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.auto_totem.get() {
            inv_helper::ensure_totem(host);
        }
        match self.phase {
            Phase::Idle => {
                let charged = || host.local_attack_strength_scale(0.0).unwrap_or(1.0) >= 1.0;
                if !self.require_full_cooldown.get() || self.bypass_totem.get() || charged() {
                    self.tick_idle(m, host);
                }
            }
            Phase::StartDelay => self.tick_start_delay(m, host),
            Phase::ReturnDelay => {
                self.return_back(host);
                self.delay_ticks -= 1;
                if self.delay_ticks <= 0 {
                    self.phase = Phase::Idle;
                    self.target = None;
                }
            }
        }
    }

    fn info_string(&self) -> Option<String> {
        if self.bypass_totem.get() {
            return Some("Totem Bypass".to_owned());
        }
        let priority = match self.sort_priority.get() {
            SortPriority::Distance => "Dist",
            SortPriority::Angle => "Angle",
            SortPriority::Health => "HP",
        };
        Some(match combat::parse_heights(&self.kill_heights.get()).len() {
            0 => "Not configured".to_owned(),
            count => format!("{count} hits | {priority}"),
        })
    }
}
