//! `VillagerRoller` and `EnchantmentSelectScreen` (Meteor Villager Roller by maxsuperman).
use super::CATEGORY;
use meteor_client::gui::containers::section;
use meteor_client::gui::controls::{button, checkbox, dropdown, item, label, minus};
use meteor_client::gui::settings_ui::window_page;
use meteor_client::gui::textbox::{Number, number_edit, text_box};
use meteor_client::gui::widget::{Container, Cx, HList, Table, VList, dynamic};
use meteor_client::gui::{self, Page};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::nbt::{self, Compound, Tag};
use meteor_client::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use meteor_client::{chat, client, interact, inv, listeners, modules, place, player, utils};
use mod_api::{ClientHost, EntityRef, Identifier, SoundPlay, Text};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const NAME: &str = "villager-roller";
const TITLE: &str = "Villager Roller";
const FOLDER: &str = "meteor-client/VillagerRoller";
const LECTERN: &str = "minecraft:lectern";
const NO_PROFESSION: &str = "minecraft:none";

/// `RollingEnchantment`.
#[derive(Clone, Debug, PartialEq)]
struct Rolling {
    enchantment: String,
    min_level: i32,
    max_cost: i32,
    enabled: bool,
}

impl Rolling {
    fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put_str("enchantment", self.enchantment.clone());
        t.put_int("minLevel", self.min_level);
        t.put_int("maxCost", self.max_cost);
        t.put_bool("enabled", self.enabled);
        t
    }
    /// None for a name that is no identifier.
    fn from_tag(t: &Compound) -> Option<Self> {
        Some(Rolling {
            enchantment: identifier(t.str_or("enchantment", ""))?,
            min_level: t.int_or("minLevel", 1),
            max_cost: t.int_or("maxCost", 64),
            enabled: t.bool_or("enabled", true),
        })
    }
}

/// `Identifier.tryParse(..).toString()`, and nothing for an empty text.
fn identifier(text: &str) -> Option<String> {
    let full = if text.contains(':') { text.to_owned() } else { format!("minecraft:{text}") };
    let id = Identifier::parse(&full).ok()?.to_string();
    (!id.ends_with(':')).then_some(id)
}

/// `Identifier.compareTo`: the path first.
fn order(id: &str) -> (&str, &str) {
    id.split_once(':').map_or((id, ""), |(space, path)| (path, space))
}

/// An enchantment of the server.
#[derive(Clone, Debug)]
struct Known {
    id: String,
    name: String,
    max_level: i32,
    tradeable: bool,
    double_price: bool,
}

impl Known {
    /// `getMinimumPrice`.
    fn price(&self) -> i32 {
        let price = 2 + 3 * self.max_level;
        if self.double_price { price * 2 } else { price }
    }
}

thread_local! {
    /// The server's enchantments, for the windows; none outside a world.
    static KNOWN: RefCell<Rc<[Known]>> = RefCell::new(Rc::from([]));
    static UNTIL_READ: Cell<u32> = const { Cell::new(0) };
}

fn known() -> Rc<[Known]> {
    KNOWN.with_borrow(Clone::clone)
}

fn find(id: &str) -> Option<Known> {
    known().iter().find(|k| k.id == id).cloned()
}

/// Reads the registry once a second: a window is built without the game at hand.
fn read_registry(host: &mut dyn ClientHost) {
    if host.local_player().is_none() {
        UNTIL_READ.set(0);
        if !known().is_empty() {
            KNOWN.set(Rc::from([]));
        }
        return;
    }
    if UNTIL_READ.get() > 0 {
        UNTIL_READ.set(UNTIL_READ.get() - 1);
        return;
    }
    UNTIL_READ.set(20);
    let host: &dyn ClientHost = host;
    let all = host.enchantments().into_iter().map(|e| {
        let entry = host.registry_entry("minecraft:enchantment", &e.id);
        let tagged = |tag: &str| entry.as_ref().and_then(|e| host.registry_entry_in_tag(e, tag)).unwrap_or(false);
        Known {
            name: utils::names::enchantment(host, &e.id),
            max_level: e.max_level as i32,
            tradeable: tagged("minecraft:tradeable"),
            double_price: tagged("minecraft:double_trade_price"),
            id: e.id,
        }
    });
    KNOWN.set(all.collect());
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Disabled,
    WaitingForTargetBlock,
    WaitingForTargetVillager,
    RollingBreakingBlock,
    RollingWaitingForVillagerProfessionClear,
    RollingPlacingBlock,
    RollingWaitingForVillagerProfessionNew,
    RollingWaitingForVillagerTrades,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::Disabled => "DISABLED",
            State::WaitingForTargetBlock => "WAITING_FOR_TARGET_BLOCK",
            State::WaitingForTargetVillager => "WAITING_FOR_TARGET_VILLAGER",
            State::RollingBreakingBlock => "ROLLING_BREAKING_BLOCK",
            State::RollingWaitingForVillagerProfessionClear => "ROLLING_WAITING_FOR_VILLAGER_PROFESSION_CLEAR",
            State::RollingPlacingBlock => "ROLLING_PLACING_BLOCK",
            State::RollingWaitingForVillagerProfessionNew => "ROLLING_WAITING_FOR_VILLAGER_PROFESSION_NEW",
            State::RollingWaitingForVillagerTrades => "ROLLING_WAITING_FOR_VILLAGER_TRADES",
        }
    }
}

/// The list and what its window counts up when it is to be built again.
#[derive(Clone, Default)]
struct Wanted {
    list: Rc<RefCell<Vec<Rolling>>>,
    version: Rc<Cell<u32>>,
}

impl Wanted {
    fn changed(&self) {
        self.version.set(self.version.get() + 1);
        gui::relayout();
    }
}

struct Feedback {
    setup: Setting<bool>,
    paused_on_screen: Setting<bool>,
    lower_level: Setting<bool>,
    too_expensive: Setting<bool>,
    ignored: Setting<bool>,
    profession_timeout: Setting<bool>,
    place_failed: Setting<bool>,
    discrepancy: Setting<bool>,
    sent_retry_interact: Setting<bool>,
    block_place_bounce: Setting<bool>,
    found_matching: Setting<bool>,
}

struct VillagerRoller {
    disable_if_found: Setting<bool>,
    disconnect_if_found: Setting<bool>,
    save_list_to_config: Setting<bool>,
    enable_sound: Setting<bool>,
    sound: Setting<Vec<String>>,
    sound_pitch: Setting<f64>,
    sound_volume: Setting<f64>,
    pause_on_screen: Setting<bool>,
    rotate_place: Setting<bool>,
    place_fail_delay: Setting<i32>,
    place_fail_disable: Setting<bool>,
    max_profession_wait_time: Setting<i32>,
    only_tradeable: Setting<bool>,
    sort_enchantments: Setting<bool>,
    civ_break: Setting<bool>,
    interact_retry: Setting<i32>,
    say: Feedback,
    wanted: Wanted,
    state: State,
    villager: Option<EntityRef>,
    pos: [i32; 3],
    /// The block at `pos`; None until the tick after it was chosen.
    block: Option<String>,
    place_failed_at: i64,
    waits_since: i64,
    ticks_without_trades: i32,
    /// The trades arrived and are to be looked at.
    trades_came: bool,
    /// The click that chose the villager is still going on: its other hand comes next.
    choosing: bool,
}

pub fn register() {
    listeners::add(listeners::Listener { tick_post: Some(read_registry), ..Default::default() });
    client::watch_packets(NAME);
    modules::add(Info::new(CATEGORY, NAME, "Rolls trades. (Villager Roller by maxsuperman)"), VillagerRoller::new);
}

impl VillagerRoller {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let s = settings.group("Sound");
        let c = settings.group_expanded("Chat feedback", false);
        let say = |name, description| c.add(boolean(name, description, true));
        VillagerRoller {
            disable_if_found: g.add(boolean("disable-when-found", "Disable enchantment from list if found", true)),
            disconnect_if_found: g.add(boolean(
                "disconnect-when-found",
                "Disconnect from server when enchantment from list if found",
                false,
            )),
            save_list_to_config: g.add(boolean(
                "save-list-to-config",
                "Toggles saving and loading of rolling list to config and copypaste buffer",
                true,
            )),
            enable_sound: g.add(boolean("enable-sound", "Plays sound when it finds desired trade", true)),
            sound: s.add(list(
                ListOf::SoundEvent,
                "sound-to-play",
                "Sound that will be played when desired trade is found if enabled",
                &["minecraft:block.amethyst_cluster.break"],
            )),
            sound_pitch: s.add(double("sound-pitch", "Playing sound pitch", 1.0).min(0).slider(0, 8)),
            sound_volume: s.add(double("sound-volume", "Playing sound volume", 1.0).min(0).slider(0, 1)),
            pause_on_screen: g.add(boolean("pause-on-screens", "Pauses rolling if any screen is open", true)),
            rotate_place: g.add(boolean("rotate-place", "Look to the block while placing it?", true)),
            place_fail_delay: g.add(
                int("place-fail-delay", "Delay after failed block place (milliseconds)", 1500).min(0).slider(0, 10000),
            ),
            place_fail_disable: g.add(boolean("place-fail-disable", "Disables roller if block placement fails", false)),
            max_profession_wait_time: g.add(
                int(
                    "max-profession-wait-time",
                    "Time to wait if villager does not take profession (milliseconds). Zero = unlimited.",
                    0,
                )
                .min(0)
                .slider(0, 10000),
            ),
            only_tradeable: g.add(boolean("only-tradeable", "Hide enchantments that are not marked as tradeable", false)),
            sort_enchantments: g.add(boolean("sort-enchantments", "Show enchantments sorted by their name", true)),
            civ_break: g.add(boolean(
                "CivBreak",
                "Uses CivBreak to mine the lectern instantly. Best to just stay over the lectern slot.",
                false,
            )),
            interact_retry: g.add(
                int(
                    "interact-retry",
                    "If server did not acknowledge villager interact packet, send another one after this many ticks. Zero = no retries.",
                    0,
                )
                .min(0)
                .slider(0, 200),
            ),
            say: Feedback {
                setup: say("setup", "Hints on what to do in the beginning (otherwise denoted in modules list state)"),
                paused_on_screen: say("paused-on-screen", "Rolling paused, interact with villager to continue"),
                lower_level: say("found-lower-level", "Found enchant %s but it is not max level: %d (max) > %d (found)"),
                too_expensive: say("found-too-expensive", "Found enchant %s but it costs too much: %s (max price) < %d (cost)"),
                ignored: say("found-not-on-the-list", "Found enchant %s but it is not in the list."),
                profession_timeout: say("profession-timeout", "Villager did not take profession within the specified time"),
                place_failed: say(
                    "place-failed",
                    "Failed placing, can't place or can't get lectern to hotbar (they still trigger place-failed settings)",
                ),
                discrepancy: say("discrepancy", "Somehow roller got into state it was not expecting (likely AC mess)"),
                sent_retry_interact: say(
                    "sent-retry-interact",
                    "Lets you know server dropping initial interact packets and additional was sent.",
                ),
                block_place_bounce: say(
                    "block-place-bounce",
                    "Lets you know if placement was momentarily reverted and then placed again.",
                ),
                found_matching: say("found-matching", "Lets you know what was found before stopping."),
            },
            wanted: Wanted::default(),
            state: State::Disabled,
            villager: None,
            pos: [0; 3],
            block: None,
            place_failed_at: utils::millis(),
            waits_since: 0,
            ticks_without_trades: 0,
            trades_came: false,
            choosing: false,
        }
    }

    /// `triggerInteract`.
    fn interact(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.pause_on_screen.get() && host.current_screen().is_some() {
            if self.say.paused_on_screen.get() {
                m.info(host, "Rolling paused, interact with villager to continue");
            }
            return;
        }
        if let Some(villager) = self.villager {
            interact::interact_entity(host, villager, false);
        }
        // the addon goes on counting, and after its first retry sends one every tick
        self.ticks_without_trades = 0;
    }

    fn place_failed(&mut self, m: &Module, host: &mut dyn ClientHost, message: &str) {
        let now = utils::millis();
        if self.place_failed_at + i64::from(self.place_fail_delay.get()) <= now {
            if self.say.place_failed.get() {
                m.info(host, message);
            }
            self.place_failed_at = now;
        }
        if self.place_fail_disable.get() {
            m.queue_toggle();
        }
    }

    fn profession(&self, host: &dyn ClientHost) -> Option<String> {
        host.client_merchant(self.villager?)?.profession(host)
    }

    /// `triggerTradeCheck`; false while the menu has no trades yet.
    fn check_trades(&mut self, m: &Module, host: &mut dyn ClientHost) -> bool {
        let Some(menu) = inv::menu(host) else { return false };
        let Ok(Some(offers)) = menu.merchant_offers(host) else { return false };
        let mut found_any = false;
        for offer in offers {
            if !inv::is(host, Some(&offer.result), "minecraft:enchanted_book") {
                continue;
            }
            let cost = offer.base_cost_a.stack.count() as i32;
            for (id, level) in offer.result.stored_enchantments() {
                let level = level as i32;
                let name = utils::names::enchantment(host, &id);
                let max = host.enchantments().iter().find(|e| e.id == id).map_or(1, |e| e.max_level as i32);
                let list = self.wanted.list.borrow().clone();
                let mut listed = false;
                for (i, e) in list.iter().enumerate().filter(|(_, e)| e.enabled && e.enchantment == id) {
                    listed = true;
                    match judge(e, level, max, cost) {
                        Verdict::NotMax => {
                            if self.say.lower_level.get() {
                                m.info(host, &format!("Found enchant {name} but it is not max level: {max} (max) > {level} (found)"));
                            }
                        }
                        Verdict::TooLow => {
                            if self.say.lower_level.get() {
                                m.info(host, &format!(
                                    "Found enchant {name} but it has too low level: {} (requested level) > {level} (rolled level)",
                                    e.min_level
                                ));
                            }
                        }
                        Verdict::TooExpensive => {
                            if self.say.too_expensive.get() {
                                m.info(host, &format!(
                                    "Found enchant {name} but it costs too much: {} (max price) < {cost} (cost)",
                                    e.max_cost
                                ));
                            }
                        }
                        Verdict::Good => {
                            if self.disable_if_found.get()
                                && let Some(own) = self.wanted.list.borrow_mut().get_mut(i)
                            {
                                own.enabled = false;
                            }
                            if self.say.found_matching.get() {
                                m.info(host, &format!(
                                    "Found matching enchant {name} (level {level}) for {cost} emeralds and stopped."
                                ));
                            }
                            found_any = true;
                            self.found(m, host, &name, level, max, cost);
                            break;
                        }
                    }
                }
                if !listed && self.say.ignored.get() {
                    m.info(host, &format!("Found enchant {name} but it is not in the list."));
                }
            }
        }
        menu.close(host);
        self.state = if found_any { State::Disabled } else { State::RollingBreakingBlock };
        if found_any {
            m.queue_toggle();
        }
        true
    }

    fn found(&self, m: &Module, host: &mut dyn ClientHost, name: &str, level: i32, max: i32, cost: i32) {
        if self.enable_sound.get()
            && let Some(id) = self.sound.with(|s| s.first().cloned())
        {
            let mut sound = SoundPlay::ui(&id);
            sound.pitch = self.sound_pitch.get() as f32;
            sound.volume = self.sound_volume.get() as f32;
            host.play_local_sound(&sound, 0);
        }
        if self.disconnect_if_found.get() {
            let level = if level > 1 || max > 1 { format!(" {level}") } else { String::new() };
            let message = format!(
                "§7[§a{}§7] Found enchant §f{name}{level}§7 for §f{cost}§7 emeralds and automatically disconnected.",
                m.title
            );
            let _ = host.disconnect(Some(Text::literal(message)));
        }
    }
}

#[derive(Debug, PartialEq)]
enum Verdict {
    NotMax,
    TooLow,
    TooExpensive,
    Good,
}

/// Whether a book of this level and price is what `e` asks for.
fn judge(e: &Rolling, level: i32, max: i32, cost: i32) -> Verdict {
    if e.min_level <= 0 {
        if level < max {
            return Verdict::NotMax;
        }
    } else if e.min_level > level {
        return Verdict::TooLow;
    }
    if e.max_cost > 0 && cost > e.max_cost { Verdict::TooExpensive } else { Verdict::Good }
}

impl Behaviour for VillagerRoller {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if m.toggle_on_bind_release.replace(false) && self.say.setup.get() {
            m.warning(
                host,
                "You had 'Toggle on bind release' set to true, I just saved you some troubleshooting by turning it off",
            );
        }
        self.state = State::WaitingForTargetBlock;
        (self.villager, self.block, self.trades_came, self.ticks_without_trades) = (None, None, false, 0);
        if self.say.setup.get() {
            m.info(host, "Attack block you want to roll");
        }
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.state = State::Disabled;
    }

    fn info_string(&self) -> Option<String> {
        Some(self.state.name().to_owned())
    }

    fn packet_arrives(&mut self, _m: &Module, name: &str, _data: &dyn Fn() -> String) -> bool {
        if self.state == State::RollingWaitingForVillagerTrades && name == "clientbound/minecraft:merchant_offers" {
            self.trades_came = true;
        }
        false
    }

    fn interact_entity(&mut self, m: &Module, host: &dyn ClientHost, e: EntityRef, _offhand: bool) -> bool {
        if self.choosing && self.villager == Some(e) {
            // the addon lets this one through, which opens the trades and pauses the rolling at once
            return true;
        }
        if self.state != State::WaitingForTargetVillager || utils::kind(host, e) != "minecraft:villager" {
            return false;
        }
        self.villager = Some(e);
        self.choosing = true;
        self.state = State::RollingBreakingBlock;
        if self.say.setup.get() {
            say_later(&m.title, "We got your villager");
        }
        true
    }

    fn start_breaking_high(&mut self, m: &Module, pos: [i32; 3], _breakable: bool) -> bool {
        if self.state != State::WaitingForTargetBlock {
            return false;
        }
        self.pos = pos;
        self.block = None;
        self.state = State::WaitingForTargetVillager;
        if self.civ_break.get() {
            interact::destroy_action(pos, [0, 1, 0], 0);
        }
        if self.say.setup.get() {
            say_later(&m.title, "Rolling block selected, now interact with villager you want to roll");
        }
        false
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.choosing = false;
        let here = player::block_id(host, self.pos);
        if self.state == State::WaitingForTargetVillager && self.block.is_none() {
            self.block = Some(here.clone());
        }
        match self.state {
            State::RollingBreakingBlock => {
                if self.civ_break.get() {
                    interact::destroy_action(self.pos, [0, -1, 0], 3);
                }
                if here == "minecraft:air" {
                    self.state = State::RollingWaitingForVillagerProfessionClear;
                } else if !self.civ_break.get() && !interact::break_block(host, self.pos, true) {
                    m.error(host, "Can not break specified block");
                    m.queue_toggle();
                }
            }
            State::RollingWaitingForVillagerProfessionClear => {
                if here == LECTERN {
                    if self.say.discrepancy.get() {
                        m.info(host, "Rolling block mining reverted?");
                    }
                    self.state = State::RollingBreakingBlock;
                } else if self.profession(host).is_some_and(|p| p == NO_PROFESSION) {
                    self.state = State::RollingPlacingBlock;
                }
            }
            State::RollingPlacingBlock => {
                if here == LECTERN {
                    if self.say.block_place_bounce.get() {
                        m.info(host, "Lectern placement bounced?");
                    }
                    self.state = State::RollingWaitingForVillagerProfessionNew;
                    return;
                }
                let found = inv::find_item_in_hotbar(host, &[self.block.as_deref().unwrap_or(LECTERN)]);
                if !found.found() {
                    return self.place_failed(m, host, "Lectern not found in hotbar");
                }
                if !place::can_place(host, self.pos, true) {
                    return self.place_failed(m, host, "Can't place lectern");
                }
                if !place::place(host, self.pos, found, self.rotate_place.get(), true, true) {
                    return self.place_failed(m, host, "Failed to place lectern");
                }
                self.state = State::RollingWaitingForVillagerProfessionNew;
                self.waits_since = utils::millis();
            }
            State::RollingWaitingForVillagerProfessionNew => {
                let most = i64::from(self.max_profession_wait_time.get());
                if most > 0 && self.waits_since + most <= utils::millis() {
                    if self.say.profession_timeout.get() {
                        m.info(host, "Villager did not take profession within the specified time");
                    }
                    self.state = State::RollingBreakingBlock;
                } else if here == "minecraft:air" {
                    if self.say.discrepancy.get() {
                        m.info(host, "Lectern placement reverted by server (AC?)");
                    }
                    self.state = State::RollingPlacingBlock;
                } else if here != LECTERN {
                    if self.say.discrepancy.get() {
                        m.info(host, "Placed wrong block?!");
                    }
                    self.state = State::RollingBreakingBlock;
                } else if self.profession(host).is_some_and(|p| p != NO_PROFESSION) {
                    self.state = State::RollingWaitingForVillagerTrades;
                    self.trades_came = false;
                    self.interact(m, host);
                }
            }
            State::RollingWaitingForVillagerTrades => {
                if self.trades_came {
                    if self.check_trades(m, host) {
                        self.trades_came = false;
                    }
                    return;
                }
                let retry = self.interact_retry.get();
                if retry > 0 {
                    if self.ticks_without_trades >= retry {
                        if self.say.sent_retry_interact.get() {
                            m.info(host, "Sending another interact packet");
                        }
                        self.interact(m, host);
                    } else {
                        self.ticks_without_trades += 1;
                    }
                }
            }
            State::Disabled | State::WaitingForTargetBlock | State::WaitingForTargetVillager => {}
        }
    }

    fn save_extra(&self, t: &mut Compound) {
        if self.save_list_to_config.get() {
            t.put("rolling", rolling_tag(&self.wanted.list.borrow()));
        }
    }

    fn load_extra(&mut self, t: &Compound) {
        if self.save_list_to_config.get() {
            *self.wanted.list.borrow_mut() = read_rolling(t);
        }
    }

    fn widget(&self) -> Option<VList> {
        let mut out = VList::default();
        let window = Window {
            wanted: self.wanted.clone(),
            only_tradeable: self.only_tradeable.clone(),
            sort: self.sort_enchantments.clone(),
            typed: Rc::new(RefCell::new("default".to_owned())),
        };
        let (version, sort) = (self.wanted.version.clone(), self.sort_enchantments.clone());
        let key = move || format!("{} {} {}", version.get(), known().len(), sort.get());
        out.add(dynamic(key, move || Box::new(window.build()))).expand_x();
        Some(out)
    }
}

fn say_later(title: &str, message: &'static str) {
    let title = title.to_owned();
    gui::later_quietly(move |host| chat::info_prefix(host, &title, message));
}

fn rolling_tag(list: &[Rolling]) -> Tag {
    Tag::list(list.iter().map(|e| Tag::Compound(e.to_tag())).collect())
}

fn read_rolling(t: &Compound) -> Vec<Rolling> {
    t.list("rolling").iter().filter_map(Tag::as_compound).filter_map(Rolling::from_tag).collect()
}

fn file(name: &str) -> PathBuf {
    Path::new(FOLDER).join(format!("{name}.nbt"))
}

/// The module's own part of its settings window.
struct Window {
    wanted: Wanted,
    only_tradeable: Setting<bool>,
    sort: Setting<bool>,
    typed: Rc<RefCell<String>>,
}

impl Window {
    /// A button's work on the list.
    fn change(&self, f: impl Fn(&mut Vec<Rolling>) + 'static) -> impl FnMut(&mut Cx, i32) + 'static {
        let wanted = self.wanted.clone();
        move |_, _| {
            f(&mut wanted.list.borrow_mut());
            wanted.changed();
        }
    }

    fn build(&self) -> VList {
        let mut out = VList::default();
        out.add(section("Config Saving", true, self.files(), |_| {})).expand_x();
        if self.sort.get() {
            self.wanted.list.borrow_mut().sort_by(|a, b| order(&a.enchantment).cmp(&order(&b.enchantment)));
        }
        out.add(section("Enchantments", true, self.table(), |_| {})).expand_x();
        out.add(self.controls()).expand_x();
        out
    }

    fn files(&self) -> Table {
        let mut control = Table::default();
        let (get, set) = (self.typed.clone(), self.typed.clone());
        control.add(text_box(move || get.borrow().clone(), move |_, t| t.clone_into(&mut set.borrow_mut()))).expand_x();
        let (wanted, typed) = (self.wanted.clone(), self.typed.clone());
        control
            .add(button("Save", move |cx, _| {
                let mut tag = Compound::new();
                tag.put("rolling", rolling_tag(&wanted.list.borrow()));
                let path = file(&typed.borrow());
                let done = std::fs::create_dir_all(FOLDER).and_then(|()| std::fs::write(path, nbt::write(&tag)));
                wanted.changed();
                cx.later(move |host| match done {
                    Ok(()) => chat::info_prefix(host, TITLE, "Saved successfully"),
                    Err(_) => chat::error_prefix(host, TITLE, "Save failed"),
                });
            }))
            .expand_x();
        control.row();

        let _ = std::fs::create_dir_all(FOLDER);
        let mut names: Vec<String> = std::fs::read_dir(FOLDER)
            .map(|dir| dir.flatten().filter_map(|e| Some(e.path().file_stem()?.to_string_lossy().into_owned())).collect())
            .unwrap_or_default();
        names.sort();
        if !names.is_empty() {
            let chosen = Rc::new(Cell::new(names.iter().position(|n| n == "default").unwrap_or(0)));
            let (get, set) = (chosen.clone(), chosen.clone());
            control.add(dropdown(names.clone(), move || get.get(), move |_, i| set.set(i))).expand_x();
            let wanted = self.wanted.clone();
            control
                .add(button("Load", move |cx, _| {
                    let data = names.get(chosen.get()).and_then(|n| std::fs::read(file(n)).ok());
                    let read = data.and_then(|d| nbt::read(&d));
                    if let Some(tag) = &read {
                        *wanted.list.borrow_mut() = read_rolling(tag);
                        wanted.changed();
                    }
                    let loaded = read.is_some();
                    cx.later(move |host| {
                        if loaded {
                            chat::info_prefix(host, TITLE, "Loaded successfully");
                        } else {
                            chat::error_prefix(host, TITLE, "Failed to load file.");
                        }
                    });
                }))
                .expand_x();
        }
        control
    }

    fn table(&self) -> Table {
        let mut table = Table::default();
        table.add(item("minecraft:book"));
        for title in ["Enchantment", "Level", "Cost", "Enabled", "Remove"] {
            table.add(label(title));
        }
        table.row();
        let all = self.wanted.list.borrow().clone();
        for (i, e) in all.iter().enumerate() {
            let own = find(&e.enchantment);
            // the value of this row, and how to set it; the list may be another by then
            let number = |max: i32, get: fn(&Rolling) -> i32, set: fn(&mut Rolling, i32)| {
                let (a, b) = (self.wanted.list.clone(), self.wanted.list.clone());
                let n = Number {
                    min: 0.0,
                    max: f64::from(max),
                    slider_min: 0.0,
                    slider_max: 0.0,
                    places: None,
                    no_slider: true,
                    on_release: false,
                };
                number_edit(n, move || a.borrow().get(i).map_or(0.0, |e| f64::from(get(e))), move |v| {
                    b.borrow_mut().get_mut(i).map(|e| set(e, v as i32)).is_some()
                })
            };
            table.add(item("minecraft:enchanted_book"));
            let mut names = HList::default();
            let (wanted, only) = (self.wanted.clone(), self.only_tradeable.clone());
            names.add(button("Change", move |cx, _| {
                let (wanted, only) = (wanted.clone(), only.get());
                cx.later(move |host| {
                    gui::open(host, select_page(only, move |new| {
                        if let Some(e) = wanted.list.borrow_mut().get_mut(i) {
                            *e = new;
                        }
                        wanted.changed();
                    }));
                });
            }));
            names.add(label(own.as_ref().map_or_else(|| e.enchantment.clone(), |k| k.name.clone())));
            table.add(names);

            let mut level = number(own.as_ref().map_or(255, |k| k.max_level), |e| e.min_level, |e, v| e.min_level = v);
            level.base.min_width = 40.0;
            level.base.tooltip =
                Some("Minimum enchantment level, 0 acts as maximum possible only (for custom 0 acts like 1)".to_owned());
            table.add(level).expand_x();

            let mut costs = HList::default();
            costs.base.min_width = 50.0;
            let mut cost = number(64, |e| e.max_cost, |e, v| e.max_cost = v);
            cost.base.min_width = 40.0;
            cost.base.tooltip = Some("Maximum cost in emeralds, 0 means no limit".to_owned());
            costs.add(cost).expand_x();
            let price = own.as_ref().map(Known::price);
            let mut best = button("O", self.change(move |l| {
                if let (Some(e), Some(p)) = (l.get_mut(i), price) {
                    e.max_cost = p;
                }
            }));
            best.base.tooltip = Some("Set to optimal price (2 + maxLevel*3) (double if treasure) (if known)".to_owned());
            costs.add(best);
            table.add(costs).expand_x();

            let (a, b) = (self.wanted.list.clone(), self.wanted.list.clone());
            let mut enabled = checkbox(move || a.borrow().get(i).is_some_and(|e| e.enabled), move |_, on| {
                if let Some(e) = b.borrow_mut().get_mut(i) {
                    e.enabled = on;
                }
            });
            enabled.base.tooltip = Some("Enabled?".to_owned());
            table.add(enabled);
            table.add(minus(self.change(move |l| {
                if i < l.len() {
                    l.remove(i);
                }
            })));
            table.row();
        }
        table
    }

    fn controls(&self) -> Table {
        let mut c = Table::default();
        c.add(button("Remove all", self.change(Vec::clear))).expand_x();
        let (wanted, only) = (self.wanted.clone(), self.only_tradeable.clone());
        c.add(button("Add", move |cx, _| {
            let (wanted, only) = (wanted.clone(), only.get());
            cx.later(move |host| {
                gui::open(host, select_page(only, move |e| {
                    let new = Rolling { min_level: 1, max_cost: 64, enabled: true, ..e };
                    wanted.list.borrow_mut().push(new);
                    wanted.changed();
                }));
            });
        }))
        .expand_x();
        let only = self.only_tradeable.clone();
        c.add(button("Add all", self.change(move |l| {
            *l = known()
                .iter()
                .filter(|k| k.tradeable || !only.get())
                .map(|k| Rolling { enchantment: k.id.clone(), min_level: k.max_level, max_cost: k.price(), enabled: true })
                .collect();
        })))
        .expand_x();
        c.row();
        c.add(button("Set optimal for all", self.change(|l| {
            for e in l {
                if let Some(k) = find(&e.enchantment) {
                    e.max_cost = k.price();
                }
            }
        })))
        .expand_x();
        let each = |f: fn(&mut Rolling)| self.change(move |l| l.iter_mut().for_each(f));
        c.add(button("+1 to price for all", each(|e| e.max_cost += i32::from(e.max_cost < 64)))).expand_x();
        c.add(button("-1 to price for all", each(|e| e.max_cost -= i32::from(e.max_cost > 0)))).expand_x();
        c.row();
        c.add(button("Set zero price for all", each(|e| e.max_cost = 0))).expand_x();
        c.add(button("Enable all", each(|e| e.enabled = true))).expand_x();
        c.add(button("Disable all", each(|e| e.enabled = false))).expand_x();
        c.row();
        c
    }
}

/// `EnchantmentSelectScreen`: `chosen` hears which one was picked.
fn select_page(only_tradeable: bool, chosen: impl Fn(Rolling) + 'static) -> Page {
    let chosen: Rc<dyn Fn(Rolling)> = Rc::new(chosen);
    let filter: Rc<RefCell<String>> = Rc::default();
    let custom: Rc<RefCell<String>> = Rc::default();
    window_page("Select enchantment".to_owned(), move |_, _, view| {
        let (get, set) = (filter.clone(), filter.clone());
        let mut search =
            text_box(move || get.borrow().clone(), move |_, t| t.trim().clone_into(&mut set.borrow_mut())).focused();
        search.placeholder = "Search".to_owned();
        search.base.min_width = 400.0;
        view.add(search).expand_x();

        let mut own = HList::default();
        let (get, set) = (custom.clone(), custom.clone());
        let mut typed = text_box(move || get.borrow().clone(), move |_, t| t.clone_into(&mut set.borrow_mut()));
        typed.placeholder = "Custom".to_owned();
        own.add(typed).expand_x();
        let (custom, pick) = (custom.clone(), chosen.clone());
        own.add(button("Select", move |cx, _| {
            let text = custom.borrow().clone();
            if text.is_empty() {
                return;
            }
            if let Some(id) = identifier(&text) {
                pick(Rolling { enchantment: id, min_level: 0, max_cost: 0, enabled: true });
                cx.later(gui::back);
            }
        }));
        view.add(own).expand_x();

        let (filter, key, chosen) = (filter.clone(), filter.clone(), chosen.clone());
        view.add(dynamic(move || key.borrow().clone(), move || {
            let mut table = Table::default();
            table.base.min_width = 400.0;
            let mut all: Vec<Known> = known().iter().filter(|k| k.tradeable || !only_tradeable).cloned().collect();
            all.sort_by_key(|k| k.name.to_lowercase());
            let wanted = filter.borrow().to_lowercase();
            for k in all.into_iter().filter(|k| k.name.to_lowercase().starts_with(&wanted)) {
                table.add(label(k.name.clone())).expand_cell_x();
                let chosen = chosen.clone();
                table.add(button("Select", move |cx, _| {
                    chosen(Rolling { enchantment: k.id.clone(), min_level: k.max_level, max_cost: k.price(), enabled: true });
                    cx.later(gui::back);
                }));
                table.row();
            }
            Box::new(table)
        }))
        .expand_x();
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(min_level: i32, max_cost: i32) -> Rolling {
        Rolling { enchantment: "minecraft:mending".to_owned(), min_level, max_cost, enabled: true }
    }
    #[test]
    fn judge_looks_at_level_then_price() {
        assert_eq!(judge(&want(0, 0), 2, 3, 64), Verdict::NotMax);
        assert_eq!(judge(&want(0, 0), 3, 3, 64), Verdict::Good);
        assert_eq!(judge(&want(3, 0), 2, 5, 1), Verdict::TooLow);
        assert_eq!(judge(&want(2, 10), 2, 5, 11), Verdict::TooExpensive);
        assert_eq!(judge(&want(2, 10), 3, 5, 10), Verdict::Good);
    }
    #[test]
    fn order_puts_the_path_first() {
        assert!(order("zzz:aqua_affinity") < order("minecraft:mending"));
        assert!(order("a:mending") < order("minecraft:mending"));
    }
    #[test]
    fn price_doubles_for_treasure() {
        let known = |max_level, double_price| Known {
            id: String::new(),
            name: String::new(),
            max_level,
            tradeable: true,
            double_price,
        };
        assert_eq!(known(5, false).price(), 17);
        assert_eq!(known(1, true).price(), 10);
    }
}
