//! `MeteoristConfigManager` and `PresetsScreen` (Meteorist): named files with a module's settings.
use meteor_client::gui::containers::section;
use meteor_client::gui::controls::{button, label, minus, separator};
use meteor_client::gui::prompts::Prompt;
use meteor_client::gui::settings_ui::{unzipped, window_page, zipped};
use meteor_client::gui::textbox::text_box;
use meteor_client::gui::widget::{Container, HList, Table, VList, dynamic};
use meteor_client::gui::{self, Page};
use meteor_client::module::Module;
use meteor_client::modules;
use meteor_client::nbt::{Compound, Tag};
use mod_api::{ClientHost, ModToast, Text};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A ready-made set: its name, and what puts it in the module.
pub type Preset = (&'static str, Rc<dyn Fn()>);

thread_local! {
    /// Counts up when the folder is to be read again.
    static LISTED: Cell<u32> = const { Cell::new(0) };
}

fn reload() {
    LISTED.set(LISTED.get().wrapping_add(1));
    gui::relayout();
}

fn folder(module: &str) -> PathBuf {
    Path::new("meteorist").join(module)
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn toast(host: &mut dyn ClientHost, title: &str, message: String) {
    let _ = host.add_toast(ModToast::new(Text::literal(title)).description(Text::literal(message)));
}

/// `countEntries`: the settings saved, and the entries of every list beside them.
fn count_entries(tag: &Compound) -> usize {
    let settings = tag.compound("settings");
    let saved: usize = settings.list("groups").iter().filter_map(Tag::as_compound).map(|g| g.list("settings").len()).sum();
    let lists: usize = tag.0.iter().filter(|(k, _)| k != "settings").map(|(k, _)| tag.list(k).len()).sum();
    saved + lists
}

/// `toTag`: without what loading a config leaves as it is.
fn config(m: &Module) -> Compound {
    let mut tag = m.to_tag().unwrap_or_default();
    tag.0.retain(|(k, _)| !["name", "keybind", "toggleOnKeyRelease", "chatFeedback", "favorite", "active"].contains(&k.as_str()));
    tag
}

/// `fromTag`: the keybind and the switches of the module stay.
fn apply(m: &Module, tag: &Compound) {
    let bind = m.keybind.borrow().clone();
    let (release, feedback, favorite) = (m.toggle_on_bind_release.get(), m.chat_feedback.get(), m.favorite.get());
    m.from_tag(tag);
    *m.keybind.borrow_mut() = bind;
    m.toggle_on_bind_release.set(release);
    m.chat_feedback.set(feedback);
    m.favorite.set(favorite);
}

fn load(host: &mut dyn ClientHost, module: &str, file: &Path) {
    let Some(m) = modules::get(module) else { return };
    match std::fs::read(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            toast(host, "Failed to load config", "File not found. Did you delete/rename it?".to_owned());
        }
        Err(e) => toast(host, "Failed to load config", e.to_string()),
        Ok(data) => match unzipped(&data) {
            None => toast(host, "Failed to load config", "Not in GZIP format".to_owned()),
            Some(tag) => {
                apply(&m, &tag);
                let message = format!("Loaded as \"{}\" with {} entries.", file_name(file), count_entries(&tag));
                toast(host, "Config successfully loaded", message);
            }
        },
    }
    reload();
    gui::rebuild(host);
}

fn save(host: &mut dyn ClientHost, module: &'static str, file: &Path, overwrite: bool) {
    if file.exists() && !overwrite {
        let path = file.to_owned();
        Prompt::new("Overwrite Config")
            .message(format!("Are you sure you want to overwrite \"{}\"? This cannot be undone.", file_name(file)))
            .always()
            .yes_no(host, move |host| save(host, module, &path, true), |_| {});
        return;
    }
    let Some(m) = modules::get(module) else { return };
    let tag = config(&m);
    let written = zipped(&tag).ok_or_else(|| "Could not compress the config".to_owned());
    match written.and_then(|data| std::fs::write(file, data).map_err(|e| e.to_string())) {
        Ok(()) => {
            let message = format!("Saved as \"{}\" with {} entries.", file_name(file), count_entries(&tag));
            toast(host, "Config successfully saved", message);
        }
        Err(e) => toast(host, "Failed to save config", e),
    }
    reload();
}

/// `fillConfigTable`.
fn files(module: &'static str) -> Table {
    let mut table = Table::default();
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder(module))
        .map(|dir| dir.flatten().map(|e| e.path()).filter(|p| file_name(p).ends_with(".nbt")).collect())
        .unwrap_or_default();
    found.sort();
    for path in found {
        table.add(label(file_name(&path).replace(".nbt", ""))).expand_x();
        let file = path.clone();
        table.add(button("Save", move |cx, _| {
            let file = file.clone();
            cx.later(move |host| save(host, module, &file, false));
        }));
        let file = path.clone();
        table.add(button("Load", move |cx, _| {
            let file = file.clone();
            cx.later(move |host| load(host, module, &file));
        }));
        table.add(minus(move |cx, _| {
            let file = path.clone();
            cx.later(move |host| {
                Prompt::new("Delete Config")
                    .message(format!("Are you sure you want to delete \"{}\"? This cannot be undone.", file_name(&file)))
                    .always()
                    .yes_no(
                        host,
                        move |_| {
                            if std::fs::remove_file(&file).is_ok() {
                                reload();
                            }
                        },
                        |_| {},
                    );
            });
        }));
        table.row();
    }
    table
}

/// Back to the module's window, which is to show the new entries.
fn back_to_list(host: &mut dyn ClientHost) {
    gui::back(host);
    gui::rebuild(host);
}

/// `PresetsScreen`.
fn presets_page(module: &'static str, title: &str, presets: Rc<[Preset]>) -> Page {
    window_page(format!("{title} Presets"), move |_, _, view| {
        let mut table = Table::default();
        for (name, put) in presets.iter() {
            table.add(label(*name)).expand_x();
            let (name, put) = (*name, put.clone());
            table.add(button("Load", move |cx, _| {
                let put = put.clone();
                cx.later(move |host| {
                    let Some(m) = modules::get(module) else { return };
                    let done = move |host: &mut dyn ClientHost| {
                        put();
                        toast(host, "Preset successfully loaded", format!("Loaded preset \"{name}\""));
                    };
                    let entries = count_entries(&config(&m));
                    if entries == 0 {
                        done(host);
                        return back_to_list(host);
                    }
                    Prompt::new("Apply Preset")
                        .message(format!(
                            "Are you sure you want to load preset \"{name}\"? This will overwrite {entries} config entry(ies)."
                        ))
                        .always()
                        .yes_no(
                            host,
                            move |host| {
                                done(host);
                                // the prompt closes first, then this window
                                gui::later(back_to_list);
                            },
                            |_| {},
                        );
                });
            }));
            table.row();
        }
        view.add(table).expand_x();
    })
}

/// `configManager`: the part below a module's own list.
pub fn add(list: &mut VList, module: &'static str, title: &'static str, presets: Vec<Preset>) {
    list.add(separator("")).expand_x();
    let mut control = Table::default();
    control.add(dynamic(|| LISTED.get().to_string(), move || Box::new(files(module)))).expand_x();
    control.row();

    let mut buttons = HList::default();
    if !presets.is_empty() {
        let presets: Rc<[Preset]> = presets.into();
        buttons
            .add(button("Presets", move |cx, _| {
                let presets = presets.clone();
                cx.later(move |host| gui::open(host, presets_page(module, title, presets)));
            }))
            .expand_x();
    }
    buttons.add(button("Reload", |_, _| reload())).expand_x();
    buttons
        .add(button("Open Folder", move |_, _| {
            let folder = folder(module);
            if std::fs::create_dir_all(&folder).is_ok() {
                super::open_path(&folder);
            }
        }))
        .expand_x();
    control.add(buttons).expand_x();
    control.row();
    control.add(separator("")).expand_x();
    control.row();

    let name: Rc<RefCell<String>> = Rc::default();
    let (get, set) = (name.clone(), name.clone());
    let mut typed = text_box(move || get.borrow().clone(), move |_, t| t.clone_into(&mut set.borrow_mut()));
    typed.placeholder = "Config Name".to_owned();
    control.add(typed).expand_x();
    control.add(button("Save", move |cx, _| {
        let folder = folder(module);
        if std::fs::create_dir_all(&folder).is_ok() {
            let file = folder.join(format!("{}.nbt", name.borrow()));
            cx.later(move |host| save(host, module, &file, false));
        }
    }));
    list.add(section("Config Manager", true, control, |_| {})).expand_x();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_entries_adds_settings_and_lists() {
        let entry = || Tag::Compound(Compound::new());
        let mut group = Compound::new();
        group.put("settings", Tag::list(vec![entry(), entry()]));
        let mut settings = Compound::new();
        settings.put("groups", Tag::list(vec![Tag::Compound(group)]));
        let mut tag = Compound::new();
        tag.put("settings", Tag::Compound(settings));
        tag.put("slotRules", Tag::list(vec![entry(), entry(), entry()]));
        tag.put_int("other", 4);
        assert_eq!(count_entries(&tag), 5);
        assert_eq!(count_entries(&Compound::new()), 0);
    }
}
