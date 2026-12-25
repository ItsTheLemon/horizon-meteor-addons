//! What the BlackOut modules share: the global settings of its "Settings" tab, its managers and its utilities.
//! Ported from BlackOut by OLEPOSSU and KassuK.
pub mod damage;
pub mod extrapolation;
pub mod facing;
pub mod geometry;
pub mod holes;
pub mod inventory;
pub mod managers;
pub mod module;
pub mod movement;
pub mod range;
pub mod placing;
pub mod raytrace;
pub mod rotate;
pub mod rotation;
pub mod server;
pub mod swing;
pub mod switching;
pub mod timers;
pub mod ui;
pub mod world;

use meteor_client::listeners::{self, Listener};
use meteor_client::module::Behaviour;

/// A settings module: switching it on does nothing.
pub struct GlobalSettings;
impl Behaviour for GlobalSettings {}

/// `initializeSettings`.
pub fn register_settings() {
    facing::register();
    range::register();
    raytrace::register();
    rotate::register();
    server::register();
    swing::register();
}

pub fn register_managers() {
    managers::register();
    listeners::add(Listener {
        tick_pre: Some(|_| {
            damage::forget_blocks();
            rotation::tick_pre();
        }),
        tick_post: Some(extrapolation::tick_post),
        send_movement: Some(rotation::send_movement),
        send_position: Some(rotation::send_position),
        sent: Some(rotation::sent),
        teleport_accepted: Some(rotation::told),
        frame: Some(|_, frame| {
            damage::forget_blocks();
            rotation::frame(frame);
        }),
        ..Listener::default()
    });
}
