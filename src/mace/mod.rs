//! The Mace tab.
pub mod burst_heights;
pub mod combat;
pub mod inv_helper;
pub mod mace_combo;
pub mod mace_kill;
pub mod smasher;
pub mod targeting;
pub mod wind_charge_jump;

use meteor_client::module::{Category, CustomCategory, register_category};
use meteor_client::{inv, mobs, player};
use mod_api::{ClientHost, EntityRef, EquipmentSlot, HostBlockStates};

static TAB: CustomCategory = CustomCategory { name: "Mace", icon: "minecraft:mace" };
pub const CATEGORY: Category = Category::Custom(&TAB);

pub const MACE: &str = "minecraft:mace";
pub const TOTEM: &str = "minecraft:totem_of_undying";

pub fn register() {
    register_category(&TAB);
    smasher::register();
    mace_kill::register();
    mace_combo::register();
    wind_charge_jump::register();
}

/// Totems another player shows. Its inventory holds nothing but what it wears and has in its hands.
pub fn totems(host: &dyn ClientHost, e: EntityRef) -> i32 {
    let held = |slot| inv::is(host, mobs::equipment(host, e, slot).as_ref(), TOTEM);
    i32::from(held(EquipmentSlot::MainHand)) + i32::from(held(EquipmentSlot::OffHand))
}

/// `BlockState.isAir()`; a chunk that is not loaded is void air.
pub fn is_air(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let state = host.client_session().client_level().and_then(|l| l.block_state(host, pos));
    state.and_then(|s| host.block_states().is_air(s)).unwrap_or(true)
}

/// `Entity.distanceToSqr` from the player; far away once the entity is gone.
pub fn distance_sq(host: &dyn ClientHost, e: EntityRef) -> f64 {
    e.position(host).map_or(f64::MAX, |at| meteor_client::utils::squared_distance(player::position(host), at))
}
