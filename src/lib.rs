//! Modules of several Meteor Client addons, registered in the Meteor port as tabs of their own.
use mod_api::{ClientHost, Hooks};

pub mod mace;
mod packet_guard;
pub mod pvp;
pub mod utility;

#[derive(Default)]
struct MeteorAddons;

#[mod_api::horizon_mod]
impl Hooks for MeteorAddons {
    /// Meteor's own `client_setup` has run: a mod's dependencies come first.
    fn client_setup(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientSetupEvent) {
        packet_guard::register();
        meteor_client::modules::add_from_mod(host, mace::register);
        meteor_client::modules::add_from_mod(host, pvp::register);
        meteor_client::modules::add_from_mod(host, utility::register);
    }
}
