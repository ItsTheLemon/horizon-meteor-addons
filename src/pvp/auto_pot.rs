//! `AutoPot` (Meteor Rejects).
use super::CATEGORY;
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::modules::player::auras;
use meteor_client::settings::{ListOf, Setting, Settings, boolean, int, list};
use meteor_client::{game, inv, mobs, modules, pathing, player, player_ops, utils};
use mod_api::ClientHost;

const HEALTH: &str = "minecraft:instant_health";
const OMEN: &str = "minecraft:bad_omen";
/// `Minecraft.rightClickDelay`: the ticks between two uses while the key is held.
const USE_DELAY: i32 = 4;

struct AutoPot {
    potions: Setting<Vec<String>>,
    splash: Setting<bool>,
    health: Setting<i32>,
    pause_auras: Setting<bool>,
    pause_baritone: Setting<bool>,
    look_down: Setting<bool>,
    prev_slot: i32,
    drinking: bool,
    using: bool,
    wait: i32,
    was_aura: Vec<&'static str>,
    was_baritone: bool,
}

pub fn register() {
    modules::add(Info::new(CATEGORY, "auto-pot", "Automatically Drinks Potions (Meteor Rejects)"), AutoPot::new);
}

impl AutoPot {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoPot {
            potions: g.add(list(
                ListOf::StatusEffect,
                "potions-to-use",
                "The potions to use.",
                &[HEALTH, "minecraft:strength", OMEN],
            )),
            splash: g.add(boolean("splash-potions", "Allow the use of splash potions", true)),
            health: g.add(
                int("health", "If health goes below this point, Healing potions will trigger.", 15).min(0).slider_max(20),
            ),
            pause_auras: g.add(boolean("pause-auras", "Pauses all auras when eating.", true)),
            pause_baritone: g.add(boolean("pause-baritone", "Pause baritone when eating.", true)),
            look_down: g.add(boolean(
                "rotate",
                "Forces you to rotate downwards when throwing splash potions.",
                true,
            )),
            prev_slot: 0,
            drinking: false,
            using: false,
            wait: 0,
            was_aura: Vec::new(),
            was_baritone: false,
        }
    }

    /// `potionSlot`: the hotbar slot with a potion of this effect.
    fn slot_of(&self, host: &dyn ClientHost, effect: &str) -> Option<i32> {
        (0..9).find(|&i| {
            let Some(stack) = inv::stack(host, i) else { return false };
            let is = |id| inv::is(host, Some(&stack), id);
            if is("minecraft:ominous_bottle") {
                return effect == OMEN;
            }
            (is("minecraft:potion") || is("minecraft:splash_potion") && self.splash.get())
                && inv::potion_effects(host, &stack).iter().any(|e| e == effect)
        })
    }

    fn start(&mut self, host: &mut dyn ClientHost, slot: i32) {
        self.prev_slot = inv::selected(host);
        self.using = true;
        inv::swap(host, slot, false);
        if inv::is(host, inv::stack(host, slot).as_ref(), "minecraft:splash_potion") {
            self.wait = USE_DELAY;
            if self.look_down.get() {
                // Java turns the player in the next movement packet, after the potion has been thrown
                // with the old look: the throw itself says where it goes
                let yaw = host.local_rotation().map_or(0.0, |r| r[0]);
                game::sync_carried();
                game::send_use(false, [yaw, 90.0]);
            } else {
                let _ = host.set_mapping_down("key.use", true);
            }
        } else {
            let _ = host.set_mapping_down("key.use", true);
            player_ops::right_click();
            self.drinking = true;
        }
        self.was_aura = if self.pause_auras.get() { auras::pause(host) } else { Vec::new() };
        self.was_baritone = self.pause_baritone.get() && pathing::is_pathing(host);
        if self.was_baritone {
            pathing::pause();
        }
    }

    /// `stopPotionUsage`.
    fn stop(&mut self, host: &mut dyn ClientHost) {
        self.using = false;
        self.drinking = false;
        inv::swap(host, self.prev_slot, false);
        let _ = host.set_mapping_down("key.use", false);
        if self.pause_auras.get() {
            auras::resume(host, &std::mem::take(&mut self.was_aura));
        }
        if self.pause_baritone.get() && self.was_baritone {
            pathing::resume();
        }
    }
}

impl Behaviour for AutoPot {
    fn on_deactivate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        if self.using {
            self.stop(host);
        }
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.wait -= 1;
        if player::is_using_item(host) {
            return;
        }
        // the addon only stops when it is switched off, and would hold the use key until then
        if self.using {
            self.stop(host);
        }
        if self.wait > 0 {
            return;
        }
        let Some(me) = utils::me(host) else { return };
        for effect in self.potions.get() {
            if player_ops::effect(&effect).is_some() {
                continue;
            }
            let Some(slot) = self.slot_of(host, &effect) else { continue };
            // the addon looks no further once it has a healing potion it does not need
            if effect == HEALTH && mobs::health(host, me).unwrap_or(20.0) >= self.health.get() as f32 {
                continue;
            }
            self.start(host, slot);
            return;
        }
    }

    fn item_use_no_target(&self, _m: &Module) -> bool {
        self.drinking
    }
}
