//! The PvP tab.
mod aim_assist;
mod anchor_aura;
mod anti_bot;
mod auto_crystal;
pub mod auto_mine;
mod auto_pearl;
mod auto_pot;
pub mod blackout;
mod hole_fill;
mod hole_snap;
pub mod piston_crystal;
mod shield_bypass;
mod surround_plus;
mod target_hud;

use meteor_client::module::{Category, CustomCategory, register_category};

static TAB: CustomCategory = CustomCategory { name: "PvP", icon: "minecraft:end_crystal" };
pub const CATEGORY: Category = Category::Custom(&TAB);

pub fn register() {
    register_category(&TAB);
    blackout::register_managers();
    blackout::register_settings();
    aim_assist::register();
    anchor_aura::register();
    anti_bot::register();
    auto_crystal::register();
    auto_mine::register();
    auto_pearl::register();
    auto_pot::register();
    hole_fill::register();
    hole_snap::register();
    piston_crystal::register();
    shield_bypass::register();
    surround_plus::register();
    target_hud::register();
}
