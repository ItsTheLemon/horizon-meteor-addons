//! `WaxAura` (Stardust).
use super::CATEGORY;
use super::signs::{self, Blacklist, Sign};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::modules::render::block_esp::EspData;
use meteor_client::renderer::{Renderer3D, ShapeMode, rgba};
use meteor_client::settings::{Generic, Setting, Settings, boolean, generic, int};
use meteor_client::{interact, inv, motion, player, rotations, utils};
use mod_api::{BlockState, ClientHost, SubmitCustomGeometryEvent};

const COMB: &str = "minecraft:honeycomb";

struct WaxAura {
    hotbar_only: Setting<bool>,
    swap_back: Setting<bool>,
    standing_still: Setting<bool>,
    hanging: Setting<bool>,
    use_blacklist: Setting<bool>,
    show: Setting<bool>,
    range: Setting<i32>,
    look: Setting<Generic>,
    tick_rate: Setting<i32>,
    blacklist: Blacklist,
    timer: i32,
    comb_slot: Option<i32>,
    priority: i32,
    current: Option<[i32; 3]>,
    to_wax: Vec<[i32; 3]>,
    shown: Vec<([i32; 3], BlockState)>,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(CATEGORY, "wax-aura", "Automatically waxes signs within your reach. (Stardust by 0xTas)"),
        WaxAura::new,
    );
}

impl WaxAura {
    fn new(settings: &Settings) -> Self {
        let wax = settings.group("Wax Settings");
        let esp = settings.group("ESP Settings");
        let words = settings.group("Blacklist Settings");
        let blacklist = Blacklist::new("meteor-client/waxaura-blacklist.txt", "Wax Aura");
        let hotbar_only = wax.add(boolean("hotbar-only", "Only use honeycombs if they're already in your hotbar.", false));
        let swap_back = wax.add(boolean(
            "swap-back",
            "Swap honeycombs back to where they came from in your inventory after using.",
            true,
        ));
        let standing_still = wax.add(boolean(
            "standing-still",
            "Wait until you are standing still to wax signs. Prevents rubberbanding with a low tick-rate value.",
            false,
        ));
        let hanging = wax.add(boolean("hanging-signs", "Wax hanging signs in addition to other types of signs.", true));
        let b = blacklist.clone();
        let use_blacklist = words.add(
            boolean(
                "content-blacklist",
                "Ignore waxing signs that contain specific words or phrases (line-separated list in waxaura-blacklist.txt)",
                false,
            )
            .on_changed(move |on| {
                if *on {
                    b.enabled("Toggle the module after updating the file's contents.");
                }
            }),
        );
        let b = blacklist.clone();
        super::button_setting(&words, "open-blacklist-file", "Open the waxaura-blacklist.txt file.", move || b.open());
        let show = esp.add(boolean("ESP-unwaxed-signs", "Render signs which aren't yet waxed through walls.", false));
        let range = esp.add(int("ESP-range", "Range in blocks to render unwaxed signs.", 128).range(6, 512).slider(16, 256));
        let default =
            EspData::new(ShapeMode::Both, rgba(234, 255, 42, 255), rgba(255, 41, 0, 44), true, rgba(239, 255, 59, 200));
        let look = esp.add(generic("ESP-settings", "", Generic(default.to_tag())));
        let tick_rate = settings.default_group().add(int("tick-rate", "", 2).range(2, 200).slider(2, 20));
        WaxAura {
            hotbar_only,
            swap_back,
            standing_still,
            hanging,
            use_blacklist,
            show,
            range,
            look,
            tick_rate,
            blacklist,
            timer: 0,
            comb_slot: None,
            priority: 69420,
            current: None,
            to_wax: Vec::new(),
            shown: Vec::new(),
        }
    }

    fn wanted(&self, sign: &Sign) -> bool {
        !sign.waxed && !sign.is_empty() && !(self.use_blacklist.get() && self.blacklist.has(sign))
    }

    /// `waxSign`.
    fn wax(&mut self, host: &mut dyn ClientHost, pos: [i32; 3]) {
        if !inv::is(host, inv::main_hand(host).as_ref(), COMB) {
            let end = if self.hotbar_only.get() { 8 } else { 35 };
            let found = inv::find_range(host, &|s| inv::is(host, s, COMB), 0, end);
            if found.found() {
                self.comb_slot = Some(found.slot);
                self.timer = (self.tick_rate.get() - 5).max(0);
                if found.slot < 9 {
                    inv::swap(host, found.slot, true);
                } else {
                    let selected = inv::selected(host);
                    inv::move_(host, found.slot, selected);
                }
            }
            return;
        }
        let (point, face) = (player::center(pos), signs::facing_back());
        let (yaw, pitch) = interact::angles_to_point(host, point).unwrap_or_default();
        rotations::rotate_then(yaw, pitch, self.priority, move |_| {
            interact::use_item_on(pos, face, point, false);
        });
        self.priority += 1;
        self.current = None;
        if self.swap_back.get() {
            self.timer = -1;
        }
    }
}

impl Behaviour for WaxAura {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        if self.use_blacklist.get() {
            self.blacklist.load();
        }
    }
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.timer = 0;
        self.comb_slot = None;
        self.current = None;
        self.to_wax.clear();
        self.shown.clear();
        self.priority = 69420;
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let Some(me) = motion::me() else { return };
        self.shown.clear();
        if self.show.get() {
            let range = f64::from(self.range.get());
            let all = signs::all(host).into_iter();
            let seen = all.filter(|s| signs::near(host, s.pos, range) && self.wanted(s) && (self.hanging.get() || !s.is_hanging()));
            self.shown = seen.map(|s| (s.pos, s.state)).collect();
        }
        if self.standing_still.get() && me.body().velocity.iter().map(|v| v * v).sum::<f64>().sqrt() >= 0.08 {
            return;
        }
        if self.timer % 2 == 0 && host.current_screen().is_none() {
            // `BlockPos.iterateOutwards`
            let at = player::block_position(host);
            let mut found = Vec::new();
            utils::block_iterator(host, 5, 5, |pos, _| found.push(pos));
            found.sort_by_key(|p| (0..3).map(|i| (p[i] - at[i]).abs()).sum::<i32>());
            for pos in found {
                if !self.to_wax.contains(&pos) && Sign::read(host, pos).is_some_and(|s| self.wanted(&s)) {
                    self.to_wax.push(pos);
                }
            }
        }
        self.timer += 1;
        if signs::using(host) || self.timer < self.tick_rate.get() {
            return;
        }
        self.timer = 0;
        if let Some(pos) = self.current {
            self.wax(host, pos);
            return;
        }
        let mut left = std::mem::take(&mut self.to_wax);
        left.retain(|pos| {
            signs::near(host, *pos, 6.0)
                && Sign::read(host, *pos).is_some_and(|s| self.wanted(&s) && (self.hanging.get() || !s.is_hanging()))
        });
        self.to_wax = left;
        match self.to_wax.first().copied() {
            Some(pos) => {
                self.current = Some(pos);
                self.wax(host, pos);
            }
            None => {
                if let Some(slot) = self.comb_slot.filter(|_| self.swap_back.get()) {
                    if slot < 9 {
                        inv::swap_back(host);
                    } else {
                        let selected = inv::selected(host);
                        inv::move_(host, selected, slot);
                    }
                    self.comb_slot = None;
                }
            }
        }
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        if self.shown.is_empty() {
            return;
        }
        let (esp, center) = (signs::esp(&self.look), utils::screen_center(host, event.view));
        let mut r = Renderer3D::default();
        for sign in &self.shown {
            signs::draw(&mut r, host, center, *sign, &esp, esp.side);
        }
        r.flush(&mut *event.draw);
    }
}
