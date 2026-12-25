//! `ServerSettings`.
use super::GlobalSettings;
use crate::pvp::CATEGORY;
use meteor_client::module::Info;
use meteor_client::settings::{Setting, boolean};
use std::cell::OnceCell;

struct Server {
    cc: Setting<bool>,
    old_crystals: Setting<bool>,
}

thread_local! {
    static SETTINGS: OnceCell<Server> = const { OnceCell::new() };
}

pub fn register() {
    meteor_client::modules::add(Info::new(CATEGORY, "server", "Global server settings for every blackout module. (BlackOut)"), |settings| {
        let g = settings.default_group();
        SETTINGS.with(|s| {
            _ = s.set(Server {
                cc: g.add(boolean("cc-hitboxes", "Newly placed crystals require 1 block tall space without entity hitboxes.", false)),
                old_crystals: g.add(boolean("1.12.2-crystals", "Requires 2 block tall space to place crystals.", false)),
            });
        });
        GlobalSettings
    });
}

/// `SettingUtils.cc`.
pub fn cc() -> bool {
    SETTINGS.with(|s| s.get().is_some_and(|s| s.cc.get()))
}
pub fn old_crystals() -> bool {
    SETTINGS.with(|s| s.get().is_some_and(|s| s.old_crystals.get()))
}
