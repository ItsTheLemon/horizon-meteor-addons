//! `AutoFarm` (Meteor Rejects).
use super::CATEGORY;
use meteor_client::listeners::{self, Listener};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::settings::{ListOf, Setting, Settings, boolean, int, list};
use meteor_client::{game, interact, inv, modules, motion, place, player, rotations, utils};
use mod_api::{BlockState, ClientHost, HostBlockStates};
use std::cell::RefCell;
use std::collections::HashMap;

const UP: [i32; 3] = [0, 1, 0];
/// `CropBlock` and its last age.
const CROPS: &[(&str, i32)] = &[
    ("minecraft:wheat", 7),
    ("minecraft:carrots", 7),
    ("minecraft:potatoes", 7),
    ("minecraft:beetroots", 3),
    // its last stage is a block of its own
    ("minecraft:torchflower_crop", 2),
];
const STEMS: &[&str] = &["minecraft:pumpkin_stem", "minecraft:melon_stem"];
const PLANTS: &[&str] = &[
    "minecraft:wheat_seeds",
    "minecraft:carrot",
    "minecraft:potato",
    "minecraft:beetroot_seeds",
    "minecraft:pumpkin_seeds",
    "minecraft:melon_seeds",
    WART,
    "minecraft:pitcher_pod",
    "minecraft:torchflower_seeds",
];
const WART: &str = "minecraft:nether_wart";

thread_local! {
    /// `replantMap`: what to plant again where the player broke a crop.
    static REPLANT: RefCell<HashMap<[i32; 3], &'static str>> = RefCell::default();
    static ONLY_REPLANT: RefCell<Option<Setting<bool>>> = const { RefCell::new(None) };
}

struct AutoFarm {
    range: Setting<i32>,
    per_tick: Setting<i32>,
    rotate: Setting<bool>,
    till: Setting<bool>,
    moist: Setting<bool>,
    harvest: Setting<bool>,
    harvest_blocks: Setting<Vec<String>>,
    plant: Setting<bool>,
    plant_items: Setting<Vec<String>>,
    only_replant: Setting<bool>,
    bonemeal: Setting<bool>,
    bonemeal_blocks: Setting<Vec<String>>,
}

pub fn register() {
    modules::add(Info::new(CATEGORY, "auto-farm", "All-in-one farm utility. (Meteor Rejects)"), AutoFarm::new);
    // a crop breaks inside this module's own tick too, where a module does not hear its events
    listeners::add(Listener { break_block: Some(broken), ..Listener::default() });
}

/// `onBreakBlock`.
fn broken(host: &dyn ClientHost, pos: [i32; 3]) {
    if !modules::is_active("auto-farm") || !ONLY_REPLANT.with_borrow(|s| s.as_ref().is_some_and(|s| s.get())) {
        return;
    }
    let item = match player::block_id(host, pos).as_str() {
        "minecraft:wheat" => "minecraft:wheat_seeds",
        "minecraft:carrots" => "minecraft:carrot",
        "minecraft:potatoes" => "minecraft:potato",
        "minecraft:beetroots" => "minecraft:beetroot_seeds",
        WART => WART,
        "minecraft:pitcher_crop" => "minecraft:pitcher_pod",
        "minecraft:torchflower" => "minecraft:torchflower_seeds",
        _ => return,
    };
    REPLANT.with_borrow_mut(|r| r.insert(pos, item));
}

fn is_crop(id: &str) -> bool {
    CROPS.iter().any(|c| c.0 == id)
}

/// `SaplingBlock`.
fn is_sapling(id: &str) -> bool {
    id.ends_with("_sapling") && id != "minecraft:bamboo_sapling" || id == "minecraft:mangrove_propagule"
}

fn harvestable(_: &dyn ClientHost, id: &str) -> bool {
    is_crop(id)
        || matches!(
            id,
            "minecraft:pumpkin"
                | "minecraft:melon"
                | WART
                | "minecraft:sweet_berry_bush"
                | "minecraft:cocoa"
                | "minecraft:pitcher_crop"
                | "minecraft:torchflower"
        )
}

/// `MushroomBlock` and `AzaleaBlock`. The addon offers them for bone meal but takes them for grown.
fn is_shrub(id: &str) -> bool {
    matches!(id, "minecraft:brown_mushroom" | "minecraft:red_mushroom" | "minecraft:azalea" | "minecraft:flowering_azalea")
}

fn growable(_: &dyn ClientHost, id: &str) -> bool {
    is_crop(id)
        || STEMS.contains(&id)
        || is_shrub(id)
        || is_sapling(id)
        || matches!(id, "minecraft:cocoa" | "minecraft:sweet_berry_bush" | "minecraft:pitcher_crop" | "minecraft:torchflower")
}

/// `isMature`, by the block and its age.
fn mature(id: &str, age: i32) -> bool {
    if let Some((_, last)) = CROPS.iter().find(|c| c.0 == id) {
        return age >= *last;
    }
    match id {
        "minecraft:cocoa" | "minecraft:sweet_berry_bush" => age >= 2,
        WART => age >= 3,
        "minecraft:pitcher_crop" => age >= 4,
        _ if STEMS.contains(&id) => age == 7,
        _ => !is_sapling(id) && !is_shrub(id),
    }
}

impl AutoFarm {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let t = settings.group("Till");
        let h = settings.group("Harvest");
        let p = settings.group("Plant");
        let b = settings.group("Bonemeal");
        let only_replant = p.add(
            boolean("only-replant", "Only replant planted crops.", true)
                .on_changed(|_| REPLANT.with_borrow_mut(HashMap::clear)),
        );
        ONLY_REPLANT.set(Some(only_replant.clone()));
        AutoFarm {
            range: g.add(int("range", "Auto farm range.", 4).min(1)),
            per_tick: g.add(int("blocks-per-tick", "Amount of operations that can be applied in one tick.", 1).min(1)),
            rotate: g.add(boolean("rotate", "Whether or not to rotate towards block.", true)),
            till: t.add(boolean("till", "Turn nearby dirt into farmland.", true)),
            moist: t.add(boolean("moist", "Only till moist blocks.", true)),
            harvest: h.add(boolean("harvest", "Harvest crops.", true)),
            harvest_blocks: h.add(list(ListOf::Block, "harvest-blocks", "Which crops to harvest.", &[]).filter(harvestable)),
            plant: p.add(boolean("plant", "Plant crops.", true)),
            plant_items: p.add(list(ListOf::Item, "plant-items", "Which crops to plant.", &[]).filter(|_, id| PLANTS.contains(&id))),
            only_replant,
            bonemeal: b.add(boolean("bonemeal", "Bonemeal crops.", true)),
            bonemeal_blocks: b.add(list(ListOf::Block, "bonemeal-blocks", "Which crops to bonemeal.", &[]).filter(growable)),
        }
    }

    fn till(&self, host: &mut dyn ClientHost, pos: [i32; 3], id: &str) -> bool {
        let tillable = matches!(
            id,
            "minecraft:grass_block" | "minecraft:dirt_path" | "minecraft:dirt" | "minecraft:coarse_dirt" | "minecraft:rooted_dirt"
        );
        if !self.till.get() || !tillable || !motion::is_air(&player::block_id(host, player::add(pos, UP))) {
            return false;
        }
        if self.moist.get() && !water_nearby(host, pos) {
            return false;
        }
        let hoe = inv::find_in_hotbar(host, &|s| inv::in_tag(host, s, "minecraft:hoes"));
        use_on(host, pos, hoe, self.rotate.get())
    }

    fn harvest(&self, host: &mut dyn ClientHost, pos: [i32; 3], id: &str, age: i32) -> bool {
        if !self.harvest.get() || !self.harvest_blocks.with(|b| b.iter().any(|b| b == id)) || !mature(id, age) {
            return false;
        }
        if id == "minecraft:sweet_berry_bush" {
            interact::use_item_on(pos, UP, pos.map(f64::from), false);
        } else {
            interact::break_block(host, pos, true);
        }
        true
    }

    fn plant(&self, host: &mut dyn ClientHost, pos: [i32; 3], id: &str) -> bool {
        let above = player::add(pos, UP);
        if !self.plant.get() || !motion::is_air(&player::block_id(host, above)) {
            return false;
        }
        let listed = |s: Option<&mod_api::ItemStack>, wart: bool| {
            let Some(item) = s.and_then(|s| inv::id_of(host, s.item())) else { return false };
            (item == WART) == wart && self.plant_items.with(|p| p.contains(&item))
        };
        let found = if self.only_replant.get() {
            let Some(item) = REPLANT.with_borrow_mut(|r| r.remove(&above)) else { return false };
            inv::find_item(host, &[item])
        } else {
            match id {
                "minecraft:farmland" => inv::find(host, &|s| listed(s, false)),
                "minecraft:soul_sand" => inv::find(host, &|s| listed(s, true)),
                _ => return false,
            }
        };
        if !found.found() {
            return false;
        }
        place::place_at(host, above, found, self.rotate.get().then_some(-100), true, false, true);
        true
    }

    fn bonemeal(&self, host: &mut dyn ClientHost, pos: [i32; 3], id: &str, age: i32) -> bool {
        if !self.bonemeal.get() || !self.bonemeal_blocks.with(|b| b.iter().any(|b| b == id)) || mature(id, age) {
            return false;
        }
        let meal = inv::find_item_in_hotbar(host, &["minecraft:bone_meal"]);
        use_on(host, pos, meal, self.rotate.get())
    }
}

fn age(host: &dyn ClientHost, state: BlockState) -> i32 {
    state.property(&host.block_states(), "age").ok().flatten().and_then(|a| a.parse().ok()).unwrap_or(0)
}

/// `isWaterNearby`: as farmland looks for it.
fn water_nearby(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let low = [pos[0] - 4, pos[1], pos[2] - 4].map(f64::from);
    let high = [pos[0] + 4, pos[1] + 1, pos[2] + 4].map(f64::from);
    player::blocks_in(host, [low, high])
        .iter()
        .any(|(_, s)| host.state_fluid_state(*s).is_some_and(|f| f.amount > 0 && f.fluid.id(host).to_string().contains("water")))
}

/// `WorldUtils.interact`: a click with the item on the top of the block, standing.
fn use_on(host: &mut dyn ClientHost, pos: [i32; 3], item: inv::Found, rotate: bool) -> bool {
    if !item.found() {
        return false;
    }
    let point = player::center(pos);
    let click = move |host: &mut dyn ClientHost| {
        inv::swap(host, item.slot, true);
        interact::use_item_on(pos, UP, point, false);
        game::interact_swing(false, game::SwingMode::of(true));
        inv::swap_back(host);
    };
    if rotate {
        let (yaw, pitch) = interact::angles_to_point(host, point).unwrap_or_default();
        rotations::rotate_then(yaw, pitch, -100, click);
    } else {
        click(host);
    }
    true
}

impl Behaviour for AutoFarm {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        REPLANT.with_borrow_mut(HashMap::clear);
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let range = self.range.get();
        let eye = player::eye(host);
        let mut blocks = Vec::new();
        utils::block_iterator(host, range, range, |pos, _| {
            let distance = utils::squared_distance(eye, player::center(pos)).sqrt();
            if distance <= f64::from(range) {
                blocks.push((distance, pos));
            }
        });
        blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut actions = 0;
        for (_, pos) in blocks {
            let Some(state) = host.client_session().client_level().and_then(|l| l.block_state(host, pos)) else { continue };
            let (id, age) = (state.block().id(host).to_string(), age(host, state));
            if self.till(host, pos, &id) || self.harvest(host, pos, &id, age) || self.plant(host, pos, &id) || self.bonemeal(host, pos, &id, age) {
                actions += 1;
            }
            if actions >= self.per_tick.get() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grown_at_the_last_age() {
        assert!(mature("minecraft:wheat", 7) && !mature("minecraft:wheat", 6));
        assert!(mature("minecraft:beetroots", 3) && mature("minecraft:nether_wart", 3) && !mature("minecraft:nether_wart", 2));
        assert!(mature("minecraft:pumpkin", 0) && mature("minecraft:torchflower", 0) && !mature("minecraft:torchflower_crop", 1));
        assert!(!mature("minecraft:cherry_sapling", 0) && !mature("minecraft:azalea", 0));
    }
}
