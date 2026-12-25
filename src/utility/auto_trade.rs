//! `AutoTrade`, its offers and `OfferScreen` (Meteorist).
use super::filterist::{self, Expression};
use super::{CATEGORY, DebugLogger, config_manager, shift};
use meteor_client::gui::controls::{button, icon_button, item, label, minus, separator};
use meteor_client::gui::settings_ui::{settings_widget, window_page};
use meteor_client::gui::textbox::{Number, number_edit};
use meteor_client::gui::widget::{Container, Cx, HList, Table, VList, dynamic};
use meteor_client::gui::{self, Page};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::nbt::{Compound, Tag};
use meteor_client::settings::{ListOf, Setting, SettingGroup, Settings, boolean, id, int, string};
use meteor_client::{game, inv};
use mod_api::{ClientHost, ItemStack, MerchantOffer};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const NAME: &str = "auto-trade";

meteor_client::meteor_enum! {
    pub enum FilterMode { Simple => "Simple", Advanced => "Advanced" }
}

/// One of the three stacks an offer is known by.
struct Side {
    /// "First input", as the debug messages begin.
    title: &'static str,
    check: Setting<bool>,
    mode: Setting<FilterMode>,
    item: Setting<String>,
    check_count: Setting<bool>,
    /// `use-final-count`, only of the first input.
    final_count: Option<Setting<bool>>,
    min: Setting<i32>,
    max: Setting<i32>,
    expression: Setting<String>,
    compiled: Expression,
}

/// The texts of a side: its name in setting names, in descriptions and in messages.
macro_rules! side {
    ($g:expr, $name:literal, $text:literal, $title:literal, $item_text:literal, on $on:literal, item $item:literal, count $count:literal, final $final:expr, expression $expression:expr) => {{
        let g: &SettingGroup = &$g;
        let check = g.add(boolean(concat!("check-", $name, "-item"), concat!("Enable filtering for the ", $text, " item."), $on));
        let on = check.clone();
        let mode = g.add(
            FilterMode::setting(concat!($name, "-filter-mode"), concat!("How to filter the ", $text, " item."), FilterMode::Simple)
                .visible(move || on.get()),
        );
        let simple = || {
            let (on, mode) = (check.clone(), mode.clone());
            move || on.get() && mode.get() == FilterMode::Simple
        };
        let item = g.add(id(ListOf::Item, concat!($name, "-item"), $item_text, $item).visible(simple()));
        let check_count =
            g.add(boolean(concat!("check-", $name, "-item-count"), concat!("Check count of ", $text, " item."), $count).visible(simple()));
        let counted = || {
            let (simple, count) = (simple(), check_count.clone());
            move || simple() && count.get()
        };
        let final_count = $final.then(|| {
            g.add(boolean("use-final-count", "Use final count after discounts, or base count.", true).visible(counted()))
        });
        let min = g.add(
            int(concat!("min-", $name, "-item-count"), concat!("Minimum count of ", $text, " item."), 1)
                .slider(1, 64)
                .min(1)
                .visible(counted()),
        );
        let max = g.add(
            int(concat!("max-", $name, "-item-count"), concat!("Maximum count of ", $text, " item."), 16)
                .slider(1, 64)
                .min(1)
                .visible(counted()),
        );
        let (on, advanced) = (check.clone(), mode.clone());
        let expression = g.add(
            string(
                concat!($name, "-expression"),
                concat!("Starscript expression for the ", $text, " item; wrap in {braces} and produce true/false."),
                $expression,
            )
            .starscript()
            .visible(move || on.get() && advanced.get() == FilterMode::Advanced),
        );
        Side { title: $title, check, mode, item, check_count, final_count, min, max, expression, compiled: Expression::default() }
    }};
}

impl Side {
    /// Whether this stack of a trade fits; the message says why not.
    fn fits(&self, host: &dyn ClientHost, stack: Option<ItemStack>, count: u32) -> Result<(), String> {
        let title = self.title;
        if self.mode.get() == FilterMode::Advanced {
            let fits = self.expression.with(|e| self.compiled.matches(host, e, stack.as_ref(), "Filterist"));
            return if fits { Ok(()) } else { Err(format!("{title} expression did not match")) };
        }
        let wanted = self.item.get();
        let got = stack.and_then(|s| inv::id_of(host, s.item())).unwrap_or_else(|| "minecraft:air".to_owned());
        if wanted != got {
            return Err(format!("{title} item mismatch: expected (highlight){wanted}(default), got (highlight){got}"));
        }
        let (min, max) = (self.min.get(), self.max.get());
        if self.check_count.get() && !(i64::from(min)..=i64::from(max)).contains(&i64::from(count)) {
            return Err(format!("{title} count mismatch: got (highlight){count}(default), expected [{min}, {max}]"));
        }
        Ok(())
    }

    /// The item and its count in the module's list, when it is known by those.
    fn picture(&self) -> Option<HList> {
        if !self.check.get() || self.mode.get() != FilterMode::Simple {
            return None;
        }
        let mut out = HList::default();
        out.add(item(self.item.get()));
        if self.check_count.get() {
            let (min, max) = (self.min.get(), self.max.get());
            out.add(label(if min == max { format!("x{min}") } else { format!("x{min} - x{max}") }));
        }
        Some(out)
    }
}

enum Kind {
    Items([Side; 3]),
    Id(Setting<i32>),
}

struct Offer {
    settings: Settings,
    enabled: Setting<bool>,
    kind: Kind,
}

impl Offer {
    fn base() -> (Settings, Setting<bool>) {
        let settings = Settings::default();
        let enabled = settings.default_group().add(boolean("enabled", "Enables this offer.", true));
        (settings, enabled)
    }

    fn items() -> Self {
        let (settings, enabled) = Self::base();
        let input = settings.group("Input");
        let first = side!(input, "first-input", "first input", "First input", "First item to input.",
            on true, item "minecraft:bread", count true, final true, expression "{true}");
        let second = side!(input, "second-input", "second input", "Second input", "Second item to input.",
            on false, item "minecraft:air", count false, final false, expression "{true}");
        let output = settings.group("Output");
        let result = side!(output, "output", "output", "Output", "Output item.",
            on true, item "minecraft:emerald", count false, final false, expression
            r#"{contains(item.id, "_book") and item.nbt_verbose.path("components.\"minecraft:stored_enchantments\"") != null}"#);
        Offer { settings, enabled, kind: Kind::Items([first, second, result]) }
    }

    fn id() -> Self {
        let (settings, enabled) = Self::base();
        let offer = settings.group("ID").add(int("offer-id", "ID of offer to select.", 0).min(0));
        Offer { settings, enabled, kind: Kind::Id(offer) }
    }

    fn type_name(&self) -> &'static str {
        match self.kind {
            Kind::Items(_) => "Items",
            Kind::Id(_) => "ID",
        }
    }

    fn to_tag(&self) -> Compound {
        let mut offer = Compound::new();
        offer.put("settings", Tag::Compound(self.settings.to_tag()));
        let mut t = Compound::new();
        t.put_str("type", self.type_name());
        t.put("offer", Tag::Compound(offer));
        t
    }

    fn from_tag(t: &Compound) -> Option<Self> {
        let offer = match t.str_or("type", "") {
            "Items" => Self::items(),
            "ID" => Self::id(),
            _ => return None,
        };
        if let Some(s) = t.compound("offer").get("settings").and_then(Tag::as_compound) {
            offer.settings.from_tag(s);
        }
        Some(offer)
    }

    /// Whether this trade of a villager is meant; `say` hears what the debug setting prints.
    fn matches(&self, host: &dyn ClientHost, index: usize, trade: &MerchantOffer, say: &mut dyn FnMut(String)) -> bool {
        let sides = match &self.kind {
            Kind::Id(id) => {
                let fits = usize::try_from(id.get()).is_ok_and(|id| id == index) && !trade.out_of_stock();
                if fits {
                    say(format!("Matched trade offer (highlight)#{index}(default) by ID"));
                }
                return fits;
            }
            Kind::Items(sides) => sides,
        };
        let [first, second, output] = sides;
        let mut fits = true;
        let mut check = |result: Result<(), String>| {
            if let Err(why) = result {
                fits = false;
                say(why);
            }
        };
        if first.check.get() {
            let base = trade.base_cost_a.stack.count();
            let after = trade.cost_a(host);
            let count = match &first.final_count {
                Some(f) if !f.get() => base,
                _ => after.as_ref().map_or(base, ItemStack::count),
            };
            check(first.fits(host, after.or_else(|| Some(trade.base_cost_a.stack.clone())), count));
        }
        if second.check.get() {
            check(match trade.cost_b() {
                Some(b) => {
                    let count = b.count();
                    second.fits(host, Some(b), count)
                }
                None => Err("Second input expected but trade has no second cost".to_owned()),
            });
        }
        if output.check.get() {
            check(output.fits(host, Some(trade.result.clone()), trade.result.count()));
        }
        let fits = fits && !trade.out_of_stock();
        if fits {
            say(format!("Matched trade offer (highlight)#{index}"));
        }
        fits
    }
}

type Offers = Rc<RefCell<Vec<Rc<Offer>>>>;

struct AutoTrade {
    offers: Offers,
    one_offer_per_tick: Setting<bool>,
    close_when_done: Setting<bool>,
    debug: DebugLogger,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(CATEGORY, NAME, "Automatically trades items with villagers (idea by Hiradpi). (Meteorist by zgoly)"),
        |settings| {
            let g = settings.default_group();
            AutoTrade {
                offers: Offers::default(),
                one_offer_per_tick: g.add(boolean("one-offer-per-tick", "One offer per tick.", true)),
                close_when_done: g.add(boolean("close-when-done", "Closes the trade screen when done.", false)),
                debug: DebugLogger::new(settings),
            }
        },
    );
}

impl Behaviour for AutoTrade {
    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if host.current_screen().is_none() {
            return;
        }
        let Some(menu) = inv::menu(host) else { return };
        let Ok(Some(trades)) = menu.merchant_offers(host) else { return };
        filterist::clear_nbt_cache();
        let offers = self.offers.borrow().clone();
        let mut done = false;
        for (index, trade) in trades.iter().enumerate() {
            let mut said = Vec::new();
            let matched = offers.iter().filter(|o| o.enabled.get()).any(|o| o.matches(host, index, trade, &mut |s| said.push(s)));
            for line in said {
                self.debug.info(m, host, || line);
            }
            if matched {
                done = true;
                game::select_trade(index as i32);
                inv::shift_click_id(host, 2);
                if self.one_offer_per_tick.get() {
                    break;
                }
            }
        }
        if done && self.close_when_done.get() {
            menu.close(host);
        }
    }

    fn save_extra(&self, t: &mut Compound) {
        t.put("offers", Tag::list(self.offers.borrow().iter().map(|o| Tag::Compound(o.to_tag())).collect()));
    }

    fn load_extra(&mut self, t: &Compound) {
        let offers = t.list("offers").iter().filter_map(Tag::as_compound).filter_map(Offer::from_tag);
        *self.offers.borrow_mut() = offers.map(Rc::new).collect();
    }

    fn widget(&self) -> Option<VList> {
        let mut list = VList::default();
        let version = Rc::new(Cell::new(0));
        let (seen, offers, key) = (self.offers.clone(), self.offers.clone(), version.clone());
        // an offer's own window changes what the list shows of it; an ID is shown as it is typed
        let key = move || {
            let shown: Vec<_> = seen.borrow().iter().filter(|o| matches!(o.kind, Kind::Items(_))).map(|o| o.settings.to_tag()).collect();
            format!("{} {shown:?}", key.get())
        };
        list.add(dynamic(key, move || Box::new(offers_widget(&offers, &version)))).expand_x();
        config_manager::add(&mut list, NAME, "Auto Trade", Vec::new());
        Some(list)
    }
}

/// `fillWidget`; `version` counts up when the list is to be built again.
fn offers_widget(offers: &Offers, version: &Rc<Cell<u32>>) -> VList {
    let change = |f: Rc<dyn Fn(&mut Vec<Rc<Offer>>)>| {
        let (offers, version) = (offers.clone(), version.clone());
        move |_: &mut Cx, _: i32| {
            f(&mut offers.borrow_mut());
            version.set(version.get() + 1);
            gui::relayout();
        }
    };
    const GAP: f64 = 16.0;
    let mut list = VList::default();
    let mut table = Table::default();
    let all = offers.borrow().clone();
    for (index, offer) in all.iter().enumerate() {
        table.add(label(offer.type_name())).expand_x();
        let mut shown = HList::default();
        match &offer.kind {
            Kind::Items([first, second, output]) => {
                if let Some(p) = first.picture() {
                    shown.add(p).pad_right(GAP);
                }
                if first.check.get() && second.check.get() {
                    shown.add(label(" + ")).pad_right(GAP);
                }
                if let Some(p) = second.picture() {
                    shown.add(p).pad_right(GAP);
                }
                shown.add(label(">")).pad_right(GAP);
                if let Some(p) = output.picture() {
                    shown.add(p);
                }
            }
            Kind::Id(id) => {
                let (get, set) = (id.clone(), id.clone());
                let ids = Number {
                    min: 0.0,
                    max: f64::from(i32::MAX),
                    slider_min: 0.0,
                    slider_max: 0.0,
                    places: None,
                    no_slider: true,
                    on_release: true,
                };
                let mut edit = number_edit(ids, move || f64::from(get.get()), move |v| set.set(v as i32));
                edit.base.tooltip = Some("ID of offer to select.".to_owned());
                shown.add(edit).expand_x();
            }
        }
        table.add(shown).expand_x();
        let open = offer.clone();
        table.add(icon_button("edit", "Edit the offer.", move |cx, _| {
            let offer = open.clone();
            cx.later(move |host| gui::open(host, offer_page(offer)));
        }));
        if all.len() > 1 {
            let mut moves = HList::default();
            if index > 0 {
                moves.add(icon_button("meteor_addons:arrow_up", "Move offer up.", change(Rc::new(move |l| shift(l, index, -1))))).expand_x();
            }
            if index + 1 < all.len() {
                moves
                    .add(icon_button("meteor_addons:arrow_down", "Move offer down.", change(Rc::new(move |l| shift(l, index, 1)))))
                    .expand_x();
            }
            table.add(moves).expand_x();
        }
        table.add(icon_button("copy", "Copy offer.", change(Rc::new(move |l| {
            if let Some(copy) = l.get(index).and_then(|o| Offer::from_tag(&o.to_tag())) {
                l.insert(index, Rc::new(copy));
            }
        }))));
        let mut remove = minus(change(Rc::new(move |l| {
            if index < l.len() {
                l.remove(index);
            }
        })));
        remove.base.tooltip = Some("Remove offer.".to_owned());
        table.add(remove);
        table.row();
    }
    list.add(table).expand_x();
    if !all.is_empty() {
        list.add(separator("")).expand_x();
    }
    let mut controls = Table::default();
    controls.add(button("New Items Offer", change(Rc::new(|l| l.push(Rc::new(Offer::items())))))).expand_x();
    controls.add(button("New ID Offer", change(Rc::new(|l| l.push(Rc::new(Offer::id())))))).expand_x();
    controls.add(button("Remove All Offers", change(Rc::new(Vec::clear))));
    list.add(controls).expand_x();
    list
}

/// `OfferScreen`.
fn offer_page(offer: Rc<Offer>) -> Page {
    window_page(offer.type_name().to_owned(), move |th, win, view| {
        view.add(settings_widget(th, &offer.settings, win)).expand_x();
    })
}
