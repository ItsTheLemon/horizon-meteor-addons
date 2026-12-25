//! `InventoryOrganizer`, `SlotRule` and `SlotRuleScreen` (Meteorist).
use super::config_manager::{self, Preset};
use super::filterist::{self, Expression};
use super::{CATEGORY, DebugLogger, shift};
use meteor_client::gui::controls::{button, icon_button, minus, separator};
use meteor_client::gui::settings_ui::{settings_widget, window_page};
use meteor_client::gui::textbox::{Number, number_edit, text_box};
use meteor_client::gui::widget::{Container, HList, Table, VList, dynamic};
use meteor_client::gui::{self, Page};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::nbt::{Compound, Tag};
use meteor_client::settings::{ListOf, Setting, Settings, boolean, int, list, string};
use meteor_client::{chat, client, inv};
use mod_api::{ClientHost, ItemStack};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

const NAME: &str = "inventory-organizer";
const TITLE: &str = "Inventory Organizer";

meteor_client::meteor_enum! {
    pub enum ExecutionMode { Continuous => "Continuous", OnEvent => "OnEvent", Once => "Once" }
}
meteor_client::meteor_enum! {
    pub enum Mode { Simple => "Simple", Advanced => "Advanced" }
}

struct SlotRule {
    settings: Settings,
    name: Setting<String>,
    target_slot: Setting<i32>,
    mode: Setting<Mode>,
    items: Setting<Vec<String>>,
    expression: Setting<String>,
    compiled: Expression,
}

impl SlotRule {
    fn new(mode: Mode) -> Self {
        let settings = Settings::default();
        let g = settings.default_group();
        let name = g.add(string("name", "The name of the rule.", ""));
        let target_slot = g.add(
            int(
                "target-slot",
                "Inventory slot index to place items into (0-8: Hotbar, 9-35: Main Inventory, 36-39: Armor, 40: Offhand).",
                0,
            )
            .slider(0, 40)
            .range(0, 40),
        );
        let kind = g.add(Mode::setting("mode", "Simple: list of items. Advanced: Starscript expression.", Mode::Simple));
        let (simple, advanced) = (kind.clone(), kind.clone());
        let items = g.add(
            list(
                ListOf::Item,
                "items",
                "Priority list of items for this slot.",
                &["minecraft:netherite_sword", "minecraft:diamond_sword"],
            )
            .visible(move || simple.get() == Mode::Simple),
        );
        let expression = g.add(
            string("expression", "Starscript expression per item; wrap it in {braces} and make it produce true/false.", "")
                .starscript()
                .visible(move || advanced.get() == Mode::Advanced),
        );
        kind.set(mode);
        SlotRule { settings, name, target_slot, mode: kind, items, expression, compiled: Expression::default() }
    }

    fn matches(&self, host: &dyn ClientHost, stack: &ItemStack) -> bool {
        match self.mode.get() {
            Mode::Simple => inv::id_of(host, stack.item()).is_some_and(|id| self.items.with(|l| l.contains(&id))),
            Mode::Advanced => self.expression.with(|e| self.compiled.matches(host, e, Some(stack), "SlotRule")),
        }
    }

    fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put("settings", Tag::Compound(self.settings.to_tag()));
        t
    }

    fn from_tag(t: &Compound) -> Self {
        let rule = SlotRule::new(Mode::Simple);
        if let Some(s) = t.get("settings").and_then(Tag::as_compound) {
            rule.settings.from_tag(s);
        }
        rule
    }
}

type Rules = Rc<RefCell<Vec<Rc<SlotRule>>>>;

struct InventoryOrganizer {
    rules: Rules,
    execution_mode: Setting<ExecutionMode>,
    trigger_on_container_close: Setting<bool>,
    trigger_on_pickup: Setting<bool>,
    delay: Setting<i32>,
    max_sorts_per_tick: Setting<i32>,
    prevent_drop_selected: Setting<bool>,
    search_hotbar: Setting<bool>,
    search_main_inventory: Setting<bool>,
    search_armor: Setting<bool>,
    search_offhand: Setting<bool>,
    debug: DebugLogger,
    delay_timer: i32,
    was_in_container: bool,
    pending: bool,
}

pub fn register() {
    client::watch_packets(NAME);
    meteor_client::modules::add(
        Info::new(CATEGORY, NAME, "Organizes inventory slots based on filters. (Meteorist by zgoly)"),
        InventoryOrganizer::new,
    );
}

impl InventoryOrganizer {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let s = settings.group("Search");
        let execution_mode = g.add(ExecutionMode::setting(
            "execution-mode",
            "Continuous: organize every tick. OnEvent: on container close or item pickup. Once: run once and disable.",
            ExecutionMode::Continuous,
        ));
        let on_event = || {
            let mode = execution_mode.clone();
            move || mode.get() == ExecutionMode::OnEvent
        };
        InventoryOrganizer {
            rules: Rules::default(),
            trigger_on_container_close: g.add(
                boolean("trigger-on-container-close", "Automatically organize inventory when closing containers.", true)
                    .visible(on_event()),
            ),
            trigger_on_pickup: g.add(
                boolean("trigger-on-pickup", "Automatically organize inventory when items are picked up.", true).visible(on_event()),
            ),
            delay: g.add(int("delay", "Delay in ticks between sorts (1 = every tick).", 1).min(1).slider(1, 20)),
            max_sorts_per_tick: g.add(int("max-sorts-per-tick", "Maximum number of swaps to perform per tick.", 1).min(1)),
            prevent_drop_selected: g.add(boolean(
                "prevent-drop-selected",
                "Prevents dropping selected items (e.g., via Q key) that match active slot rules.",
                true,
            )),
            search_hotbar: s.add(boolean("hotbar", "Search for items to sort in the hotbar (slots 0-8).", true)),
            search_main_inventory: s.add(boolean(
                "main-inventory",
                "Search for items to sort in the main inventory (slots 9-35).",
                true,
            )),
            search_armor: s.add(boolean("armor", "Search for items to sort in the armor slots (36-39).", true)),
            search_offhand: s.add(boolean("offhand", "Search for items to sort in the offhand slot (40).", true)),
            debug: DebugLogger::new(settings),
            execution_mode,
            delay_timer: 0,
            was_in_container: false,
            pending: false,
        }
    }

    fn searches(&self, slot: i32) -> bool {
        match slot {
            0..=8 => self.search_hotbar.get(),
            9..=35 => self.search_main_inventory.get(),
            36..=39 => self.search_armor.get(),
            inv::OFFHAND => self.search_offhand.get(),
            _ => false,
        }
    }

    /// True when it stopped at the most swaps of a tick: there may be more to do.
    fn organize(&mut self, m: &Module, host: &mut dyn ClientHost) -> bool {
        let rules = self.rules.borrow().clone();
        let Some(menu) = inv::menu(host).filter(|_| !rules.is_empty()) else { return false };
        if menu.carried(host).flatten().is_some() {
            return false;
        }
        filterist::clear_nbt_cache();
        let targets: Vec<Option<usize>> = rules.iter().map(|r| inv::slot_id(host, r.target_slot.get())).collect();
        let stacks: Vec<(usize, ItemStack)> = (0..=inv::OFFHAND)
            .filter(|s| self.searches(*s))
            .filter_map(|s| inv::slot_id(host, s))
            .filter_map(|id| Some((id, menu.slot(host, id).flatten()?)))
            .collect();
        let there: Vec<bool> = rules
            .iter()
            .zip(&targets)
            .map(|(r, id)| id.and_then(|id| menu.slot(host, id).flatten()).is_some_and(|s| r.matches(host, &s)))
            .collect();
        let swaps = plan(&targets, &there, &stacks.iter().map(|s| s.0).collect::<Vec<_>>(), |rule, i| {
            rules[rule].matches(host, &stacks[i].1)
        });
        let most = self.max_sorts_per_tick.get().max(1) as usize;
        for (n, (rule, from, to)) in swaps.iter().copied().enumerate() {
            self.swap(m, host, from, to, rules[rule].target_slot.get());
            self.debug.info(m, host, || format!("Swapped slot (highlight){from}(default) for rule (highlight){rule}"));
            if n + 1 >= most {
                self.delay_timer = self.delay.get() - 1;
                return true;
            }
        }
        if !swaps.is_empty() && self.execution_mode.get() != ExecutionMode::Continuous {
            self.delay_timer = self.delay.get() - 1;
        }
        false
    }

    fn swap(&self, m: &Module, host: &mut dyn ClientHost, from: usize, to: usize, target: i32) {
        if (0..=8).contains(&target) || target == inv::OFFHAND {
            self.debug.info(m, host, || {
                format!("Hotbar-swapping item from slot (highlight){from}(default) into (highlight){target}(default)")
            });
            inv::quick_swap(host, target as u8, from);
            return;
        }
        self.debug.info(m, host, || format!("Swapping item from slot (highlight){from}(default) to slot (highlight){to}(default)"));
        for slot in [from, to, from] {
            inv::click(host, &[mod_api::MenuClick::Pickup { slot: Some(slot), button: mod_api::MouseButton::Left }]);
        }
    }
}

/// Which swaps to make, as (rule, from, to) in menu slots. `there` says which rules have their item already;
/// `matches(rule, i)` asks about the stack in `slots[i]`. A stack goes to the first rule that wants it.
fn plan(
    targets: &[Option<usize>],
    there: &[bool],
    slots: &[usize],
    matches: impl Fn(usize, usize) -> bool,
) -> Vec<(usize, usize, usize)> {
    let mut claimed: HashSet<usize> = targets.iter().zip(there).filter(|(_, t)| **t).filter_map(|(id, _)| *id).collect();
    let mut best: Vec<Option<usize>> = vec![None; targets.len()];
    for (i, slot) in slots.iter().enumerate() {
        if claimed.contains(slot) {
            continue;
        }
        for rule in 0..targets.len() {
            if there[rule] || best[rule].is_some() || targets[rule].is_some_and(|t| claimed.contains(&t)) {
                continue;
            }
            if matches(rule, i) {
                best[rule] = Some(*slot);
                break;
            }
        }
    }
    let mut out = Vec::new();
    for rule in 0..targets.len() {
        let (Some(to), Some(from)) = (targets[rule], best[rule]) else { continue };
        if there[rule] || claimed.contains(&to) || from == to || claimed.contains(&from) {
            continue;
        }
        out.push((rule, from, to));
        claimed.insert(to);
    }
    out
}

impl Behaviour for InventoryOrganizer {
    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if host.local_player().is_none() {
            return;
        }
        let mode = self.execution_mode.get();
        let in_container = host.current_screen().is_some_and(|s| s.id != "inventory" && s.menu.is_some());
        if self.was_in_container && !in_container && self.trigger_on_container_close.get() && mode == ExecutionMode::OnEvent {
            self.pending = true;
        }
        self.was_in_container = in_container;
        if self.delay_timer > 0 {
            self.delay_timer -= 1;
            return;
        }
        match mode {
            ExecutionMode::Continuous => {
                self.organize(m, host);
            }
            ExecutionMode::Once => {
                if !self.organize(m, host) {
                    m.queue_toggle();
                }
            }
            ExecutionMode::OnEvent => {
                if self.pending && !self.organize(m, host) {
                    self.pending = false;
                }
            }
        }
    }

    fn packet_arrives(&mut self, _m: &Module, name: &str, _data: &dyn Fn() -> String) -> bool {
        if name == "clientbound/minecraft:container_set_slot"
            && self.execution_mode.get() == ExecutionMode::OnEvent
            && self.trigger_on_pickup.get()
        {
            self.pending = true;
            self.delay_timer = self.delay.get() - 1;
        }
        false
    }

    fn drop_item(&mut self, m: &Module, host: &dyn ClientHost, stack: &ItemStack) -> bool {
        if !self.prevent_drop_selected.get() {
            return false;
        }
        filterist::clear_nbt_cache();
        let keep = self.rules.borrow().iter().any(|r| r.matches(host, stack));
        if keep && self.debug.0.get() {
            let title = m.title.clone();
            let item = inv::id_of(host, stack.item()).unwrap_or_default();
            gui::later_quietly(move |host| {
                chat::info_prefix(host, &title, &format!("Prevented dropping rule-matched item: (highlight){item}"));
            });
        }
        keep
    }

    fn save_extra(&self, t: &mut Compound) {
        let rules = self.rules.borrow();
        let list = rules.iter().map(|r| {
            let mut one = Compound::new();
            one.put("rule", Tag::Compound(r.to_tag()));
            Tag::Compound(one)
        });
        t.put("slotRules", Tag::list(list.collect()));
    }

    fn load_extra(&mut self, t: &Compound) {
        let rules = t.list("slotRules").iter().filter_map(Tag::as_compound);
        *self.rules.borrow_mut() = rules.map(|r| Rc::new(SlotRule::from_tag(&r.compound("rule")))).collect();
    }

    fn widget(&self) -> Option<VList> {
        let mut list = VList::default();
        let version = Rc::new(Cell::new(0));
        let (rules, key) = (self.rules.clone(), version.clone());
        list.add(dynamic(move || key.get().to_string(), move || Box::new(rules_widget(&rules, &version)))).expand_x();
        config_manager::add(&mut list, NAME, TITLE, presets(&self.rules));
        Some(list)
    }
}

/// `fillWidget`; `version` counts up when the list is to be built again.
fn rules_widget(rules: &Rules, version: &Rc<Cell<u32>>) -> VList {
    let change = |f: Rc<dyn Fn(&mut Vec<Rc<SlotRule>>)>| {
        let (rules, version) = (rules.clone(), version.clone());
        move |_: &mut gui::widget::Cx, _: i32| {
            f(&mut rules.borrow_mut());
            version.set(version.get() + 1);
            gui::relayout();
        }
    };
    let mut list = VList::default();
    let mut table = Table::default();
    let all = rules.borrow().clone();
    for (index, rule) in all.iter().enumerate() {
        let (get, set) = (rule.clone(), rule.clone());
        let mut name = text_box(move || get.name.get(), |_, _| {}).on_unfocus(move |_, t| {
            set.name.set(t.to_owned());
        });
        name.placeholder = format!("Rule #{}", index + 1);
        name.base.tooltip = Some("The name of the rule.".to_owned());
        table.add(name).expand_x();

        let (get, set) = (rule.clone(), rule.clone());
        let slots = Number { min: 0.0, max: 40.0, slider_min: 0.0, slider_max: 0.0, places: None, no_slider: true, on_release: true };
        let mut slot = number_edit(slots, move || f64::from(get.target_slot.get()), move |v| set.target_slot.set(v as i32));
        slot.base.tooltip = Some(
            "Inventory slot index to place items into (0-8: Hotbar, 9-35: Main Inventory, 36-39: Armor, 40: Offhand).".to_owned(),
        );
        table.add(slot).expand_x();

        let open = rule.clone();
        table.add(icon_button("edit", "Edit the rule.", move |cx, _| {
            let rule = open.clone();
            cx.later(move |host| gui::open(host, rule_page(rule)));
        }));
        if all.len() > 1 {
            let mut moves = HList::default();
            if index > 0 {
                moves.add(icon_button("meteor_addons:arrow_up", "Move rule up.", change(Rc::new(move |l| shift(l, index, -1))))).expand_x();
            }
            if index + 1 < all.len() {
                moves
                    .add(icon_button("meteor_addons:arrow_down", "Move rule down.", change(Rc::new(move |l| shift(l, index, 1)))))
                    .expand_x();
            }
            table.add(moves).expand_x();
        }
        table.add(icon_button("copy", "Duplicate rule.", change(Rc::new(move |l| {
            if let Some(copy) = l.get(index).map(|r| SlotRule::from_tag(&r.to_tag())) {
                l.insert(index + 1, Rc::new(copy));
            }
        }))));
        let mut remove = minus(change(Rc::new(move |l| {
            if index < l.len() {
                l.remove(index);
            }
        })));
        remove.base.tooltip = Some("Remove rule.".to_owned());
        table.add(remove);
        table.row();
    }
    list.add(table).expand_x();
    if !all.is_empty() {
        list.add(separator("")).expand_x();
    }

    let mut controls = Table::default();
    let new = |mode: Mode| change(Rc::new(move |l| l.push(Rc::new(SlotRule::new(mode)))));
    let mut simple = button("New Simple Rule", new(Mode::Simple));
    simple.base.tooltip = Some("Add a new simple rule.".to_owned());
    controls.add(simple).expand_x();
    let mut advanced = button("New Advanced Rule", new(Mode::Advanced));
    advanced.base.tooltip = Some("Add a new advanced rule.".to_owned());
    controls.add(advanced).expand_x();
    let mut none = button("Remove All Rules", change(Rc::new(Vec::clear)));
    none.base.tooltip = Some("Remove all rules.".to_owned());
    controls.add(none).expand_x();
    list.add(controls).expand_x();
    list
}

/// `SlotRuleScreen`.
fn rule_page(rule: Rc<SlotRule>) -> Page {
    let title = format!("Edit Slot Rule (Slot {})", rule.target_slot.get());
    window_page(title, move |th, win, view| {
        view.add(settings_widget(th, &rule.settings, win)).expand_x();
    })
}

/// What a preset's rule looks for.
#[derive(Clone, Copy)]
enum Want {
    Items(&'static [&'static str]),
    Script(&'static str),
}

const FOOD: Want = Want::Script(r#"{item.nbt_verbose.path("components.\"minecraft:food\"") != null}"#);
const SWORD: Want = Want::Script(r#"{contains(item.id, "_sword")}"#);
const SILK: Want = Want::Script(
    r#"{contains(item.id, "_pickaxe") and item.nbt.path("components.\"minecraft:enchantments\".\"minecraft:silk_touch\"") != null}"#,
);
const FORTUNE: Want = Want::Script(
    r#"{contains(item.id, "_pickaxe") and item.nbt.path("components.\"minecraft:enchantments\".\"minecraft:fortune\"") != null}"#,
);
const AXE: Want = Want::Script(r#"{contains(item.id, "_axe")}"#);
const SHOVEL: Want = Want::Script(r#"{contains(item.id, "_shovel")}"#);
const CHESTPLATE: Want = Want::Script(r#"{contains(item.id, "_chestplate")}"#);
const FIREWORKS: Want = Want::Script(
    r#"{contains(item.id, "firework_rocket") and item.nbt.path("components.\"minecraft:fireworks\".flight_duration").number == 3}"#,
);

/// The rules of each preset, for slots 0 to 8.
static PRESETS: [(&str, [(&str, Want); 9]); 3] = [
    ("fr13nd001's grief", [
        ("Any Food", FOOD),
        ("Sword", SWORD),
        ("Silk pick", SILK),
        ("Axe", AXE),
        ("Shovel", SHOVEL),
        ("Lighter", Want::Items(&["minecraft:flint_and_steel"])),
        ("TNT", Want::Items(&["minecraft:tnt"])),
        ("Lava", Want::Items(&["minecraft:lava_bucket"])),
        ("Water", Want::Items(&["minecraft:water_bucket"])),
    ]),
    ("Zgoly's Anarchy", [
        ("Any Food", FOOD),
        ("Any Sword", SWORD),
        ("Fortune Pickaxe", FORTUNE),
        ("Silk Touch Pickaxe", SILK),
        ("Any Axe", AXE),
        ("Any Shovel", SHOVEL),
        ("Bow", Want::Items(&["minecraft:bow"])),
        ("Obsidian", Want::Items(&["minecraft:obsidian"])),
        ("End Crystal", Want::Items(&["minecraft:end_crystal"])),
    ]),
    ("Zgoly's PvE", [
        ("Any Food", FOOD),
        ("Any Sword", SWORD),
        ("Fortune Pickaxe", FORTUNE),
        ("Silk Touch Pickaxe", SILK),
        ("Any Axe", AXE),
        ("Any Chestplate", CHESTPLATE),
        ("Fireworks Level 3", FIREWORKS),
        ("Cobblestone", Want::Items(&["minecraft:cobblestone"])),
        ("Water Bucket or Empty Bucket", Want::Items(&["minecraft:water_bucket", "minecraft:bucket"])),
    ]),
];

fn presets(rules: &Rules) -> Vec<Preset> {
    let one = |(name, wants): &'static (&'static str, [(&'static str, Want); 9])| -> Preset {
        let rules = rules.clone();
        (*name, Rc::new(move || {
            *rules.borrow_mut() = wants
                .iter()
                .enumerate()
                .map(|(slot, (name, want))| {
                    let rule = SlotRule::new(if matches!(want, Want::Items(_)) { Mode::Simple } else { Mode::Advanced });
                    rule.name.set((*name).to_owned());
                    rule.target_slot.set(slot as i32);
                    match want {
                        Want::Items(ids) => rule.items.set(ids.iter().map(|i| (*i).to_owned()).collect()),
                        Want::Script(text) => rule.expression.set((*text).to_owned()),
                    };
                    Rc::new(rule)
                })
                .collect();
        }))
    };
    PRESETS.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_gives_each_stack_to_the_first_rule_that_wants_it() {
        // two rules for the same item: slots 36 and 37 want what is in 9 and 10
        let all = |_: usize, _: usize| true;
        assert_eq!(plan(&[Some(36), Some(37)], &[false, false], &[9, 10], all), [(0, 9, 36), (1, 10, 37)]);
        // satisfied: nothing to do, and its stack is not taken for the other rule
        assert_eq!(plan(&[Some(36), Some(37)], &[true, false], &[36, 9], all), [(1, 9, 37)]);
        assert_eq!(plan(&[Some(36), Some(37)], &[true, false], &[36], all), []);
        // a slot that is not in the open menu
        assert_eq!(plan(&[None], &[false], &[9], all), []);
        // the second rule for a slot that is taken waits
        assert_eq!(plan(&[Some(36), Some(36)], &[false, false], &[9, 10], all), [(0, 9, 36)]);
        assert_eq!(plan(&[Some(36)], &[false], &[9], |_, _| false), []);
    }
}
