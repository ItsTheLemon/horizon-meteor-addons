//! `NewChunks` (Meteor Rejects, from BleachHack).
use super::CATEGORY;
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::renderer::{Renderer3D, ShapeMode};
use meteor_client::settings::{Setting, SettingColor, Settings, boolean, color, int};
use meteor_client::utils;
use mod_api::{ClientHost, SubmitCustomGeometryEvent};
use std::collections::HashSet;

struct NewChunks {
    remove: Setting<bool>,
    height: Setting<i32>,
    shape: Setting<ShapeMode>,
    new_side: Setting<SettingColor>,
    old_side: Setting<SettingColor>,
    new_line: Setting<SettingColor>,
    old_line: Setting<SettingColor>,
    new: HashSet<[i32; 2]>,
    old: HashSet<[i32; 2]>,
    /// The chunks of the last tick: one of these sent again is not looked at.
    loaded: HashSet<[i32; 2]>,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "new-chunks",
            "Detects completely new chunks using certain traits of them. (Meteor Rejects, from BleachHack)",
        ),
        NewChunks::new,
    );
}

impl NewChunks {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        let remove = g.add(boolean("remove", "Removes the cached chunks when disabling the module.", true));
        let height = r.add(int("render-height", "The height at which new chunks will be rendered", 0).min(-64).slider(-64, 319));
        let shape = r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
        let paint = |name, description, c: SettingColor, sides: bool| {
            let s = shape.clone();
            r.add(color(name, description, c).visible(move || if sides { s.get().sides() } else { s.get().lines() }))
        };
        let (new, old) = (
            "Color of the chunks that are (most likely) completely new.",
            "Color of the chunks that have (most likely) been loaded before.",
        );
        let new_side = paint("new-chunks-side-color", new, SettingColor::rgba(255, 0, 0, 75), true);
        let old_side = paint("old-chunks-side-color", old, SettingColor::rgba(0, 255, 0, 75), true);
        let new_line = paint("new-chunks-line-color", new, SettingColor::new(255, 0, 0), false);
        let old_line = paint("old-chunks-line-color", old, SettingColor::new(0, 255, 0), false);
        NewChunks {
            remove,
            height,
            shape,
            new_side,
            old_side,
            new_line,
            old_line,
            new: HashSet::new(),
            old: HashSet::new(),
            loaded: HashSet::new(),
        }
    }
}

/// Whether the block with this text (`minecraft:water[level=3]`) is a fluid that flows.
fn flows(block: &str) -> bool {
    let Some((id, properties)) = block.split_once('[') else { return false };
    matches!(id, "minecraft:water" | "minecraft:lava")
        && properties.trim_end_matches(']').split(',').any(|p| p.strip_prefix("level=").is_some_and(|l| l != "0"))
}

fn loaded(host: &dyn ClientHost) -> HashSet<[i32; 2]> {
    let level = host.client_session().client_level();
    level.and_then(|l| l.loaded_chunks(host)).unwrap_or_default().into_iter().map(|c| c.pos()).collect()
}

impl Behaviour for NewChunks {
    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.loaded = loaded(host);
    }
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        if self.remove.get() {
            self.new.clear();
            self.old.clear();
        }
    }
    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.loaded = loaded(host);
    }

    /// A fluid that starts to flow beside its source: nobody was here before.
    fn block_changed(&mut self, _m: &Module, host: &dyn ClientHost, pos: [i32; 3]) {
        let Some(level) = host.client_session().client_level() else { return };
        let fluid = |at| level.fluid_state(host, at).filter(|f| !f.is_empty());
        if fluid(pos).is_none_or(|f| f.source) {
            return;
        }
        let chunk = [pos[0] >> 4, pos[2] >> 4];
        if self.old.contains(&chunk) {
            return;
        }
        let beside = [[1, 0, 0], [0, 0, -1], [-1, 0, 0], [0, 0, 1], [0, 1, 0]];
        if beside.iter().any(|d| fluid(std::array::from_fn(|i| pos[i] + d[i])).is_some_and(|f| f.source)) {
            self.new.insert(chunk);
        }
    }

    /// A chunk that arrives with a flowing fluid in it has been loaded before. The addon looks for it under the heights
    /// of the chunk at 0 0 and before the chunk is read in; here the chunk itself is searched.
    fn chunk_load(&mut self, _m: &Module, host: &dyn ClientHost, chunk: [i32; 2]) {
        if self.new.contains(&chunk) || self.loaded.contains(&chunk) {
            return;
        }
        let Some(level) = host.client_session().client_level() else { return };
        let Some(c) = level.loaded_chunks(host).unwrap_or_default().into_iter().find(|c| c.pos() == chunk) else { return };
        let old = c.sections(host).unwrap_or_default().iter().any(|s| {
            let wanted: Vec<bool> = s.block_palette.iter().map(|b| flows(b)).collect();
            wanted.contains(&true) && s.blocks.iter().any(|&b| wanted.get(b as usize) == Some(&true))
        });
        if old {
            self.old.insert(chunk);
        }
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        let me = meteor_client::player::block_position(host).map(f64::from);
        for (chunks, side, line) in [(&self.new, self.new_side.get(), self.new_line.get()), (&self.old, self.old_side.get(), self.old_line.get())] {
            if side.a <= 5 && line.a <= 5 {
                continue;
            }
            for c in chunks {
                let from = [f64::from(c[0] * 16), 0.0, f64::from(c[1] * 16)];
                if utils::squared_distance(me, from) >= 1024.0 * 1024.0 {
                    continue;
                }
                let y = f64::from(self.height.get());
                r.boxed([from[0], y.min(0.0), from[2]], [from[0] + 16.0, y.max(0.0), from[2] + 16.0], side, line, self.shape.get(), 0);
            }
        }
        r.flush(&mut *event.draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_moving_fluids_flow() {
        assert!(flows("minecraft:water[level=3]") && flows("minecraft:lava[level=8]"));
        assert!(!flows("minecraft:water[level=0]") && !flows("minecraft:water") && !flows("minecraft:composter[level=3]"));
    }
}
