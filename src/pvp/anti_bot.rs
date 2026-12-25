//! `AntiBot` (Meteor Rejects).
use super::CATEGORY;
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::settings::{Setting, Settings, boolean};
use meteor_client::{fakes, modules, motion, utils};
use mod_api::{ClientHost, EntityRef};

struct AntiBot {
    invisible: Setting<bool>,
    game_mode: Setting<bool>,
    entry: Setting<bool>,
    profile: Setting<bool>,
    latency: Setting<bool>,
    null_exception: Setting<bool>,
}

pub fn register() {
    modules::add(Info::new(CATEGORY, "anti-bot", "Detects and removes bots. (Meteor Rejects)"), AntiBot::new);
}

impl AntiBot {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let f = settings.group("Filters");
        AntiBot {
            invisible: g.add(boolean("remove-invisible", "Removes bot only if they are invisible.", true)),
            game_mode: f.add(boolean("null-gamemode", "Removes players without a gamemode", true)),
            entry: f.add(boolean("null-entry", "Removes players without a player entry", true)),
            profile: f.add(boolean("null-profile", "Removes players without a game profile", true)),
            latency: f.add(boolean("ping-check", "Removes players using ping check", false)),
            null_exception: f.add(boolean(
                "null-exception",
                "Removes players if a NullPointerException occurred",
                false,
            )),
        }
    }

    /// `isBot`. An entry of the player list always has its game mode and its profile.
    fn is_bot(&self, host: &dyn ClientHost, e: EntityRef) -> bool {
        match latency(host, e) {
            Some(ping) => self.latency.get() && ping > 1,
            None => {
                self.game_mode.get()
                    || self.entry.get()
                    || self.null_exception.get() && (self.profile.get() || self.latency.get())
            }
        }
    }
}

/// The ping of a player in the player list.
fn latency(host: &dyn ClientHost, e: EntityRef) -> Option<i32> {
    if fakes::get(e.id()).is_some() {
        return None;
    }
    let name = e.name(host)?;
    let list = host.client_session().client_tab_list()?;
    list.entries.iter().find(|p| p.name == name).map(|p| p.latency)
}

impl Behaviour for AntiBot {
    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let own = utils::me(host);
        let bots: Vec<u32> = utils::entities(host)
            .into_iter()
            .filter(|e| Some(*e) != own && utils::is_player(host, *e))
            .filter(|e| !self.invisible.get() || e.is_invisible(host) == Some(true))
            .filter(|e| self.is_bot(host, *e))
            .map(|e| e.id())
            .collect();
        if let Some(me) = motion::me() {
            bots.into_iter().for_each(|id| me.remove_entity(id));
        }
    }
}
