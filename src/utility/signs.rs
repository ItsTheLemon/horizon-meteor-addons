//! What `WaxAura` and `SignHistorian` (Stardust) share: a sign's text, the point its tracer goes to and the
//! blacklist file.
use meteor_client::settings::{Generic, Setting};
use meteor_client::{chat, client, gui, inv, player, utils};
use meteor_client::modules::render::block_esp::EspData;
use meteor_client::modules::render::storage_esp::block_entities;
use meteor_client::renderer::{Color, Renderer3D};
use mod_api::{BlockEntityRef, BlockState, ClientHost, Compound, HostBlockStates, ItemStack, Tag};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

/// `SignText`.
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    pub lines: [String; 4],
    pub color: String,
    pub glowing: bool,
    /// The lines as old versions wrote them: `{"extra":[..],"text":""}`.
    pub old: bool,
}

impl Default for Side {
    fn default() -> Self {
        Side { lines: Default::default(), color: "black".to_owned(), glowing: false, old: false }
    }
}

impl Side {
    /// `hasText(player)`.
    pub fn has_text(&self) -> bool {
        self.lines.iter().any(|l| !l.is_empty())
    }
    pub fn joined(&self) -> String {
        self.lines.join(" ")
    }
}

/// `SignBlockEntity`.
#[derive(Clone)]
pub struct Sign {
    pub pos: [i32; 3],
    pub state: BlockState,
    pub block: String,
    /// The block entity it was read from: a sign that is broken and placed again is another.
    pub entity: Option<BlockEntityRef>,
    pub front: Side,
    pub back: Side,
    pub waxed: bool,
    pub data: Compound,
}

pub fn field(c: &Compound, name: &str) -> Option<Tag> {
    c.iter().find(|(k, _)| k.to_string_lossy() == name).map(|(_, v)| v.clone())
}

fn truthy(t: Option<Tag>) -> bool {
    matches!(t, Some(Tag::Byte(b)) if b != 0)
}

fn side(data: &Compound, name: &str) -> Side {
    let mut side = Side::default();
    let Some(Tag::Compound(text)) = field(data, name) else { return side };
    if let Some(Tag::List(messages)) = field(&text, "messages") {
        for (line, message) in side.lines.iter_mut().zip(&messages) {
            *line = client::plain(message).unwrap_or_default();
            side.old |= matches!(message, Tag::Compound(c) if field(c, "extra").is_some());
        }
    }
    if let Some(Tag::String(color)) = field(&text, "color") {
        side.color = color.to_string_lossy().to_string();
    }
    side.glowing = truthy(field(&text, "has_glowing_text"));
    side
}

impl Sign {
    pub fn from_data(pos: [i32; 3], state: BlockState, block: String, entity: Option<BlockEntityRef>, data: Compound) -> Self {
        let (front, back) = (side(&data, "front_text"), side(&data, "back_text"));
        Sign { pos, state, block, entity, front, back, waxed: truthy(field(&data, "is_waxed")), data }
    }
    pub fn read(host: &dyn ClientHost, pos: [i32; 3]) -> Option<Self> {
        let level = host.client_session().client_level()?;
        let state = level.block_state(host, pos)?;
        let block = state.block().id(host).to_string();
        if !is_sign(&block) {
            return None;
        }
        let entity = host.block_entity(level, pos)?;
        Some(Sign::from_data(pos, state, block, Some(entity), entity.data(host)?))
    }
    pub fn is_empty(&self) -> bool {
        !self.front.has_text() && !self.back.has_text()
    }
    pub fn is_hanging(&self) -> bool {
        self.block.ends_with("_hanging_sign")
    }
    /// `WoodType.name()`.
    pub fn wood(&self) -> &str {
        wood(&self.block)
    }
}

pub fn is_sign(block: &str) -> bool {
    block.ends_with("_sign")
}

pub fn wood(block: &str) -> &str {
    let name = block.split_once(':').map_or(block, |(_, n)| n);
    ["_wall_hanging_sign", "_hanging_sign", "_wall_sign", "_sign"].iter().find_map(|s| name.strip_suffix(s)).unwrap_or(name)
}

/// Every sign of the loaded chunks.
pub fn all(host: &dyn ClientHost) -> Vec<Sign> {
    block_entities(host)
        .into_iter()
        .filter(|(_, id)| matches!(id.as_str(), "minecraft:sign" | "minecraft:hanging_sign"))
        .filter_map(|(pos, _)| Sign::read(host, pos))
        .collect()
}

/// `pos.isWithinDistance(player.getBlockPos(), distance)`.
pub fn near(host: &dyn ClientHost, pos: [i32; 3], distance: f64) -> bool {
    apart(pos, player::block_position(host)) < distance * distance
}

/// The squared distance of two blocks.
pub fn apart(a: [i32; 3], b: [i32; 3]) -> f64 {
    utils::squared_distance(a.map(f64::from), b.map(f64::from))
}

/// `mc.player.getHorizontalFacing().getOpposite()`.
pub fn facing_back() -> [i32; 3] {
    let yaw = meteor_client::game::look()[0];
    match (f64::from(yaw) / 90.0 + 0.5).floor() as i64 & 3 {
        0 => [0, 0, -1],
        1 => [1, 0, 0],
        2 => [0, 0, 1],
        _ => [-1, 0, 0],
    }
}

/// Where the tracer goes: a sign on a wall hangs at the back of its block.
pub fn tracer_point(pos: [i32; 3], facing: Option<&str>) -> [f64; 3] {
    let at = |x: f64, z: f64| [f64::from(pos[0]) + x, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + z];
    match facing {
        Some("north") => at(0.5, 0.937),
        Some("east") => at(0.1337, 0.5),
        Some("south") => at(0.5, 0.1337),
        Some("west") => at(0.937, 0.5),
        _ => at(0.5, 0.5),
    }
}

/// The box around the sign's outline, and the line to it.
pub fn draw(r: &mut Renderer3D, host: &dyn ClientHost, center: [f64; 3], (pos, state): ([i32; 3], BlockState), esp: &EspData, side: Color) {
    let boxes = host.state_outline(state).unwrap_or_default();
    if !boxes.is_empty() && (side.a > 0 || esp.line.a > 0) {
        let low = |i: usize| f64::from(pos[i]) + boxes.iter().map(|b| b[i]).fold(f64::INFINITY, f64::min);
        let high = |i: usize| f64::from(pos[i]) + boxes.iter().map(|b| b[i + 3]).fold(f64::NEG_INFINITY, f64::max);
        r.boxed([0, 1, 2].map(low), [0, 1, 2].map(high), side, esp.line, esp.shape, 0);
    }
    if esp.tracer && esp.tracer_color.a > 0 {
        let facing = state.property(&host.block_states(), "facing").ok().flatten().map(str::to_owned);
        r.line(center, tracer_point(pos, facing.as_deref()), esp.tracer_color);
    }
}

pub fn esp(setting: &Setting<Generic>) -> EspData {
    EspData::from_tag(&setting.get().0)
}

/// `Utils.isThrowable(item)` or something to eat, in use.
pub fn using(host: &dyn ClientHost) -> bool {
    const THROWN: [&str; 13] = [
        "experience_bottle", "bow", "crossbow", "snowball", "egg", "blue_egg", "brown_egg", "ender_pearl", "splash_potion",
        "lingering_potion", "fishing_rod", "trident", "wind_charge",
    ];
    let held = |s: &ItemStack| {
        host.item_default_component(s.item(), "minecraft:food").is_some()
            || inv::id_of(host, s.item()).is_some_and(|id| THROWN.iter().any(|t| id.strip_prefix("minecraft:") == Some(t)))
    };
    let Some(using) = host.local_item_use().filter(|u| u.ticks_used > 0) else { return false };
    let stack = if using.hand == mod_api::Hand::Off { inv::off_hand(host) } else { inv::main_hand(host) };
    stack.as_ref().is_some_and(held)
}

/// The words of a file, one to a line.
#[derive(Clone)]
pub struct Blacklist {
    pub path: &'static str,
    module: &'static str,
    words: Rc<RefCell<HashSet<String>>>,
}

impl Blacklist {
    pub fn new(path: &'static str, module: &'static str) -> Self {
        Blacklist { path, module, words: Rc::default() }
    }

    /// `StardustUtil.checkOrCreateFile`.
    fn create(&self) -> bool {
        let path = std::path::Path::new(self.path);
        if path.exists() {
            return true;
        }
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, ""));
        if let Err(e) = made {
            eprintln!("[meteor-addons] Error creating {}: {e}", self.path);
            return false;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.say(format!("Created {name} in your meteor-client folder."));
        true
    }

    pub fn load(&self) {
        if !self.create() {
            return;
        }
        match std::fs::read_to_string(self.path) {
            // an empty line is in every text: the addon ignores every sign then
            Ok(text) => {
                *self.words.borrow_mut() = text.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect();
            }
            Err(e) => eprintln!("[meteor-addons] Failed to read from {}: {e}", self.path),
        }
    }

    /// The setting was switched on.
    pub fn enabled(&self, last_line: &str) {
        self.load();
        self.say("Please write one blacklisted item for each line of the file.".to_owned());
        self.say("Spaces and other punctuation will be treated literally.".to_owned());
        self.say(last_line.to_owned());
    }

    pub fn open(&self) {
        if self.create() {
            super::open_path(std::path::Path::new(self.path));
        }
    }

    pub fn has(&self, sign: &Sign) -> bool {
        self.matches(&sign.front, &sign.back)
    }

    fn matches(&self, front: &Side, back: &Side) -> bool {
        let (front, back) = (front.joined().to_lowercase(), back.joined().to_lowercase());
        self.words.borrow().iter().any(|w| front.contains(w.as_str()) || back.contains(w.as_str()))
    }

    fn say(&self, message: String) {
        let module = self.module;
        gui::later_quietly(move |host| chat::info_prefix(host, module, &message));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wood_of_every_kind_of_sign() {
        for id in ["minecraft:dark_oak_sign", "minecraft:dark_oak_wall_sign", "minecraft:dark_oak_hanging_sign", "minecraft:dark_oak_wall_hanging_sign"] {
            assert!(is_sign(id));
            assert_eq!(wood(id), "dark_oak");
        }
        assert!(!is_sign("minecraft:oak_planks"));
    }

    #[test]
    fn tracers_end_at_the_wall() {
        let north = tracer_point([10, 64, -3], Some("north"));
        assert!(north.iter().zip([10.5, 64.5, -2.063]).all(|(a, b)| (a - b).abs() < 1e-9), "{north:?}");
        assert_eq!(tracer_point([10, 64, -3], None), [10.5, 64.5, -2.5]);
    }
}
