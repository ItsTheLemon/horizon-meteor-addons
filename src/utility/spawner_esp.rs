//! `SpawnerEsp` (Numby Hack).
use super::{CATEGORY, within_chunks};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::modules::render::storage_esp::block_entities;
use meteor_client::renderer::{Renderer3D, ShapeMode};
use meteor_client::settings::{Setting, SettingColor, SettingGroup, Settings, boolean, color, int};
use meteor_client::chat;
use mod_api::{ClientHost, SubmitCustomGeometryEvent, Tag, Text};
use std::collections::HashSet;

/// What a spawner's mob is called in chat, the part of its id that tells it, and its settings.
struct Kind {
    name: &'static str,
    id: &'static str,
    find: Setting<bool>,
    side: Setting<SettingColor>,
    line: Setting<SettingColor>,
}

struct SpawnerEsp {
    /// In the order they are tried; the last takes every other mob.
    kinds: Vec<Kind>,
    coords: Setting<bool>,
    shape: Setting<ShapeMode>,
    distance: Setting<i32>,
    seen: HashSet<[i32; 3]>,
    found: Vec<(usize, [i32; 3])>,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(CATEGORY, "spawner-esp", "Shows spawners of different mobs in different colors. (Numby Hack by cqb13)"),
        SpawnerEsp::new,
    );
}

fn finder(g: &SettingGroup, name: &'static str, description: &'static str) -> Setting<bool> {
    g.add(boolean(name, description, true))
}

impl SpawnerEsp {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        let finds = [
            finder(&g, "find-zombie-spawners", "Will search for zombie spawners"),
            finder(&g, "find-skeleton-spawners", "Will search for skeleton spawners"),
            finder(&g, "find-spider-spawners", "Will search for spider spawners"),
            finder(&g, "find-cave-spider-spawners", "Will search for cave-spider spawners"),
            finder(&g, "find-silverfish-spawners", "Will search for silverfish spawners"),
            finder(&g, "find-blaze-spawners", "Will search for blaze spawners"),
            finder(&g, "find-magma-spawners", "Will search for magma spawners"),
            finder(&g, "find-dungeon-spawners", "Will search for all other spawners"),
        ];
        let coords = g.add(boolean("DisplayCoords", "Displays coords of found spawners in chat", true));
        let shape = r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
        let distance = r.add(
            int("render-distance", "How many chunks around the player to show detected spawners.", 32).min(6).slider(6, 1024),
        );
        let rgb = SettingColor::new;
        let looks = [
            ("zombie", "zombie", "zombie-spawner-side-color", "zombie-spawner-line-color", "Color of the zombie spawners.", rgb(146, 188, 98)),
            ("skeleton", "skeleton", "skeleton-spawner-side-color", "skeleton-spawner-line-color", "Color of the skeleton spawners.", rgb(255, 255, 255)),
            ("spider", ":spider", "spider-spawner-side-color", "spider-spawner-line-color", "Color of the spider spawners.", rgb(0, 0, 0)),
            ("cave spider", "cave_spider", "cave-spider-spawner-side-color", "cave-spider-spawner-line-color", "Color of the cave spider spawners.", rgb(79, 17, 17)),
            ("silverfish", "silverfish", "silverfish-spawner-side-color", "silverfish-spawner-line-color", "Color of the silverfish spawners.", rgb(176, 181, 181)),
            ("blaze", "blaze", "blaze-spawner-side-color", "blaze-spawner-line-color", "Color of the blaze spawners.", rgb(232, 144, 2)),
            ("magma", "magma", "magma-spawner-side-color", "magma-spawner-line-color", "Color of the magma spawners.", rgb(232, 40, 2)),
            ("dungeon", "", "dungeon-spawner-side-color", "dungeon-spawner-line-color", "Color of the dungeon spawners.", rgb(0, 0, 0).rainbow()),
        ];
        let kinds = finds
            .into_iter()
            .zip(looks)
            .map(|(find, (name, id, side, line, text, c))| {
                let (s, f) = (shape.clone(), find.clone());
                let side = r.add(color(side, text, c.with_alpha(75)).visible(move || s.get().sides() && f.get()));
                let (s, f) = (shape.clone(), find.clone());
                let line = r.add(color(line, text, c).visible(move || s.get().lines() && f.get()));
                Kind { name, id, find, side, line }
            })
            .collect();
        SpawnerEsp { kinds, coords, shape, distance, seen: HashSet::new(), found: Vec::new() }
    }

    fn clear(&mut self) {
        self.seen.clear();
        self.found.clear();
    }
}

/// `nextSpawnData.getEntityToSpawn().get("id")`.
fn monster(host: &dyn ClientHost, pos: [i32; 3]) -> Option<String> {
    let level = host.client_session().client_level()?;
    let data = host.block_entity(level, pos)?.data(host)?;
    let field = |c: &mod_api::Compound, name: &str| c.iter().find(|(k, _)| k.to_string_lossy() == name).map(|(_, v)| v.clone());
    let Tag::Compound(next) = field(&data, "SpawnData")? else { return None };
    let Tag::Compound(entity) = field(&next, "entity")? else { return None };
    let Tag::String(id) = field(&entity, "id")? else { return None };
    Some(id.to_string_lossy().to_string())
}

impl Behaviour for SpawnerEsp {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.clear();
    }
    fn game_left(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.clear();
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        for (pos, id) in block_entities(host) {
            if id != "minecraft:mob_spawner" || self.seen.contains(&pos) {
                continue;
            }
            let Some(mob) = monster(host, pos) else { continue };
            self.seen.insert(pos);
            let last = self.kinds.len() - 1;
            let Some(kind) = self.kinds.iter().enumerate().position(|(i, k)| (i == last || mob.contains(k.id)) && k.find.get()) else {
                continue;
            };
            if m.chat_feedback.get() {
                let (name, [x, y, z]) = (self.kinds[kind].name, pos);
                let at = if self.coords.get() { format!(" at {x}, {y}, {z}") } else { String::new() };
                chat::send_text(host, "", None, Text::literal(format!("Found {name} spawner{at}")));
            }
            self.found.push((kind, pos));
        }
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        for &(kind, pos) in &self.found {
            if within_chunks(host, pos, self.distance.get()) {
                let k = &self.kinds[kind];
                r.block(pos, k.side.get(), k.line.get(), self.shape.get(), 0);
            }
        }
        r.flush(&mut *event.draw);
    }
}
