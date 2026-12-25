//! The Utility tab.
mod auto_farm;
mod auto_log_plus;
mod auto_repair;
mod auto_trade;
mod config_manager;
mod filterist;
mod inventory_organizer;
mod new_chunks;
mod safety_net;
mod sign_historian;
mod signs;
mod sculk_range_esp;
mod skeleton_esp;
mod spawner_esp;
mod villager_roller;
mod wax_aura;

use meteor_client::module::{Category, CustomCategory, Module, register_category};
use meteor_client::settings::{Setting, SettingGroup, Settings, boolean};
use meteor_client::utils;
use mod_api::ClientHost;

static TAB: CustomCategory = CustomCategory { name: "Utility", icon: "minecraft:emerald" };
pub const CATEGORY: Category = Category::Custom(&TAB);

pub fn register() {
    register_category(&TAB);
    auto_farm::register();
    auto_log_plus::register();
    filterist::init();
    auto_repair::register();
    auto_trade::register();
    inventory_organizer::register();
    new_chunks::register();
    safety_net::register();
    sign_historian::register();
    sculk_range_esp::register();
    skeleton_esp::register();
    spawner_esp::register();
    villager_roller::register();
    wax_aura::register();
}

/// Whether `pos` is within this many chunks of the player, heights left out.
fn within_chunks(host: &dyn ClientHost, pos: [i32; 3], chunks: i32) -> bool {
    let me = meteor_client::player::block_position(host);
    let far = f64::from(chunks) * 16.0;
    utils::squared_distance([me[0], 0, me[2]].map(f64::from), [pos[0], 0, pos[2]].map(f64::from)) < far * far
}

/// `Blaze3D.openPath`: a file or folder in the system's own program.
fn open_path(path: &std::path::Path) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(path).spawn();
}

/// `DebugLogger`: its setting, and what it says when that is on.
struct DebugLogger(Setting<bool>);

impl DebugLogger {
    fn new(settings: &Settings) -> Self {
        DebugLogger(settings.group("Debug").add(boolean("print-debug-info", "Prints debug information in the chat.", false)))
    }
    fn info(&self, m: &Module, host: &mut dyn ClientHost, message: impl FnOnce() -> String) {
        if self.0.get() {
            m.info(host, &message());
        }
    }
}

/// `moveUp` / `moveDown`: takes `list[from]` to the place `by` further.
fn shift<T>(list: &mut Vec<T>, from: usize, by: isize) {
    let to = from as isize + by;
    if from < list.len() && (0..list.len() as isize).contains(&to) {
        let one = list.remove(from);
        list.insert(to as usize, one);
    }
}

/// A switch that does something and turns itself off again.
fn button_setting(group: &SettingGroup, name: &'static str, description: &'static str, press: impl Fn() + 'static) {
    let own: std::rc::Rc<std::cell::OnceCell<Setting<bool>>> = Default::default();
    let me = own.clone();
    let setting = group.add(boolean(name, description, false).on_changed(move |on| {
        if *on {
            press();
            let me = me.clone();
            meteor_client::gui::later_quietly(move |_| {
                if let Some(s) = me.get() {
                    s.set(false);
                }
            });
        }
    }));
    let _ = own.set(setting);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_moves_one_entry() {
        let mut l = vec![1, 2, 3];
        shift(&mut l, 0, 1);
        assert_eq!(l, [2, 1, 3]);
        shift(&mut l, 2, -1);
        assert_eq!(l, [2, 3, 1]);
        shift(&mut l, 0, -1);
        shift(&mut l, 2, 1);
        assert_eq!(l, [2, 3, 1]);
    }
}
