//! `TargetHud` (BlackOut): an element for Meteor's HUD.
use super::blackout::ui::COLOR;
use super::blackout::world;
use meteor_client::gui::vanilla_width;
use meteor_client::hud::renderer::HudRenderer;
use meteor_client::listeners::{self, Listener};
use meteor_client::renderer::{Color, rgba};
use meteor_client::settings::{Setting, SettingColor, SettingGroup, Settings, color, double};
use meteor_client::systems::hud::{self, Behaviour, Info, Place, in_editor};
use meteor_client::utils::{self, millis};
use meteor_client::mobs;
use mod_api::{ClientHost, EntityRef, EquipmentSlot, ItemStack};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

const YELLOW: Color = Color::new(204, 204, 0);
const ARMOR: [EquipmentSlot; 4] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];

meteor_client::meteor_enum! {
    pub enum Mode { Blackout => "Blackout", ExhibitionOld => "ExhibitionOld", Exhibition => "Exhibition" }
}

thread_local! {
    /// Ticks each player has been seen on the ground.
    static ON_GROUND: RefCell<HashMap<EntityRef, i32>> = RefCell::default();
    static POPPED: Cell<Option<u32>> = const { Cell::new(None) };
    static TICK: Cell<u64> = const { Cell::new(0) };
}

/// What it shows of its target, kept while it fades out.
#[derive(Clone)]
struct Shown {
    name: String,
    face: Option<u128>,
    health: f64,
    ping: i32,
}

struct TargetHud {
    mode: Setting<Mode>,
    scale: Setting<f64>,
    background: Setting<SettingColor>,
    text: Setting<SettingColor>,
    health: Setting<SettingColor>,
    absorption: Setting<SettingColor>,
    tilt: Setting<f64>,
    place: Rc<Place>,
    target: Option<EntityRef>,
    shown: Option<Shown>,
    progress: f64,
    damage_time: i64,
    last: Option<EntityRef>,
    last_hp: f64,
    ticked: u64,
}

pub fn register() {
    listeners::add(Listener {
        tick_pre: Some(tick),
        entity_event: Some(|_, id, event| {
            if event == 35 {
                POPPED.set(Some(id));
            }
        }),
        ..Listener::default()
    });
    hud::get().register(Info::new("TargetHud", "A target hud. (BlackOut by KassuK and OLEPOSSU)", create));
}

fn tick(host: &mut dyn ClientHost) {
    TICK.set(TICK.get() + 1);
    let players = world::players(host);
    ON_GROUND.with_borrow_mut(|all| {
        all.retain(|p, _| {
            players.contains(p) && !world::is_spectator(host, *p) && mobs::health(host, *p).is_none_or(|h| h > 0.0)
        });
        for p in players {
            if p.on_ground(host) == Some(true) {
                *all.entry(p).or_default() += 1;
            }
        }
    });
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let g = settings.default_group();
    let tint = |g: &SettingGroup, name, c| g.add(color(name, COLOR, c));
    Box::new(TargetHud {
        mode: g.add(Mode::setting("mode", "What mode to use for the TargetHud.", Mode::Blackout)),
        scale: g.add(double("scale", "Scale to render at", 2.0).range(0, 5).slider(0, 5)),
        background: tint(&g, "background-color", rgba(0, 0, 0, 200)),
        text: tint(&g, "text-color", rgba(255, 255, 255, 255)),
        health: tint(&g, "health-color", rgba(255, 0, 0, 255)),
        absorption: tint(&g, "absorption-color", rgba(255, 255, 0, 255)),
        tilt: g.add(
            double("damage-tilt", "How many degrees should the box be rotated when enemy takes damage.", 10.0)
                .min(0)
                .slider(0, 45),
        ),
        place: place.clone(),
        target: None,
        shown: None,
        progress: 0.0,
        damage_time: 0,
        last: None,
        last_hp: 0.0,
        ticked: 0,
    })
}

fn total_health(host: &dyn ClientHost, e: EntityRef) -> f64 {
    f64::from(mobs::health(host, e).unwrap_or(0.0) + mobs::absorption(host, e))
}

/// `Math.round(v * 10) / 10f`, as Java writes a float.
fn tenth(v: f64) -> String {
    format!("{:.1}", (v * 10.0 + 0.5).floor() / 10.0)
}

impl TargetHud {
    fn update_target(&mut self, host: &dyn ClientHost) {
        let me = world::me(host);
        self.target = world::players(host)
            .into_iter()
            .filter(|p| Some(*p) != me && !utils::is_friend(host, *p))
            .map(|p| (world::distance_to(host, p), p))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|p| p.1)
            .or(me.filter(|_| in_editor()));
        let Some(e) = self.target else { return };
        let name = utils::entity_name(host, e);
        let entry = host
            .client_session()
            .client_tab_list()
            .and_then(|list| list.entries.iter().find(|p| p.name == name).map(|p| (p.uuid, p.latency)));
        self.shown = Some(Shown {
            health: total_health(host, e),
            face: entry.map(|p| p.0),
            ping: entry.map_or(-1, |p| p.1),
            name,
        });
    }

    /// The part of the tick event that looks at the target.
    fn follow(&mut self, host: &dyn ClientHost) {
        let popped = POPPED.take();
        let Some(e) = self.target else {
            (self.last, self.last_hp, self.damage_time) = (None, 0.0, 0);
            return;
        };
        let hp = total_health(host, e);
        if self.last == Some(e) && self.last_hp - hp > 1.0 {
            self.damage_time = millis();
        }
        self.last = Some(e);
        self.last_hp = if popped == Some(e.id()) { 0.0 } else { hp };
    }

    fn blackout(&mut self, r: &mut HudRenderer) {
        let (width, height) = (200.0, 100.0);
        let own = self.scale.get();
        self.place.set_size(width * own, height * own);
        self.update_target(r.host);
        let Some(shown) = self.shown.clone() else { return };
        let by = if self.target.is_some() { r.delta } else { -r.delta };
        self.progress = (self.progress + by).clamp(0.0, 1.0);
        let grown = self.progress.powi(3);
        if grown < 0.01 {
            return;
        }
        let [x, y, w, h] = self.place.rect();
        let (x, y, s) = (x + (1.0 - grown) * w / 2.0, y + (1.0 - grown) * h / 2.0, grown * own);
        let tint = self.text.get();
        r.quad(x, y, width * s, height * s, self.background.get());
        if let Some(face) = shown.face {
            let hurt = (500 - millis() + self.damage_time).max(0) as f64 / 500.0;
            // the addon hands the degrees to a function that takes radians
            let tilt = (hurt * self.tilt.get()) as f32;
            r.post(move |r| r.face(face, x + 40.0, y + 36.0, 32.0 * s, tilt));
        }
        r.text(&shown.name, x + 60.0 * s, y + 20.0 * s, tint, false, s / 2.0);
        r.text(&format!("{}ms", shown.ping), x + 60.0 * s, y + 30.0 * s, tint, false, s / 2.0);
        let half = r.text_height(false, s / 2.0) / 2.0;
        r.text(&format!("{:.1}", shown.health), x + 20.0 * s, y + 81.0 * s - half, tint, false, s / 2.0);

        let bar = self.last_hp + (shown.health - self.last_hp) * f64::from(r.partial / 10.0);
        let start = vanilla_width(&tenth(shown.health)).max(vanilla_width("36.0")) + 25.0;
        let mut part = |filled: f64, c: Color| {
            let long = filled.clamp(0.0, 1.0) * (width - 24.0 - start) * s;
            r.quad(x + start * s, y + 77.0 * s, long, 8.0 * s, c);
        };
        if bar > 0.0 {
            part(bar / 20.0, self.health.get());
        }
        if bar > 20.0 {
            part((bar - 20.0) / 16.0, self.absorption.get());
        }
    }

    /// The target and its data, for the modes that only show while there is one.
    fn current(&mut self, r: &HudRenderer) -> Option<(EntityRef, Shown)> {
        self.update_target(r.host);
        self.target.zip(self.shown.clone())
    }

    fn exhibition_old(&mut self, r: &mut HudRenderer) {
        let s = self.scale.get();
        self.place.set_size(240.0 * s, 64.0 * s);
        let Some((e, shown)) = self.current(r) else { return };
        let [x, y, ..] = self.place.rect();
        r.quad(x, y, 240.0 * s, 64.0 * s, self.background.get());
        r.quad(x + s, y + s, 58.0 * s, 58.0 * s, Color::new(102, 102, 102));
        if let Some(face) = shown.face {
            r.post(move |r| r.face(face, x, y, 32.0 * s, 0.0));
        }
        let half = r.text_height(false, s / 2.0) / 2.0;
        let host = r.host;
        let [yaw, pitch] = e.rotation(host).unwrap_or_default().map(f64::from);
        let body = f64::from(e.body_yaw(host).unwrap_or(0.0));
        let turned = format!("Yaw: {} Pitch: {} BodyYaw: {}", tenth(yaw), tenth(pitch), tenth(body));
        let ground = ON_GROUND.with_borrow(|all| all.get(&e).copied().unwrap_or(0));
        let hurt = f64::from(e.hurt_time(host).unwrap_or(0));
        let age = e.tick_count(host).unwrap_or(0);
        let lines = [
            (shown.name.clone(), 4.0 * s),
            (health_line(host, e, shown.health), 35.0 * s - half),
            (turned, 45.0 * s - half),
            (format!("TOG: {ground} HURT: {} TE: {age}", tenth(hurt)), 55.0 * s - half),
        ];
        for (text, down) in lines {
            r.text(&text, x + 66.0 * s, y + down, self.text.get(), false, s / 2.0);
        }
        hearts(r, shown.health, 6.0 * s, |i| [x + (66.0 + i * 16.0) * s, y + 22.0 * s]);
    }

    fn exhibition(&mut self, r: &mut HudRenderer) {
        let s = self.scale.get();
        let (w, h) = (190.0 * s, 60.0 * s);
        self.place.set_size(w, h);
        let Some((e, shown)) = self.current(r) else { return };
        let [x, y, ..] = self.place.rect();
        for (out, gray) in [(2.0, 52), (1.0, 32), (0.0, 52)] {
            let out = out * s;
            r.quad(x - out, y - out, w + 2.0 * out, h + 2.0 * out, Color::new(gray, gray, gray));
        }
        let tint = self.text.get();
        r.text(&shown.name, x + 61.5 * s, y + 3.0 * s, tint, false, 0.75 * s);
        let half = r.text_height(false, 0.375 * s) / 2.0;
        let health = health_line(r.host, e, shown.health);
        r.text(&health, x + 62.25 * s, y + 30.0 * s - half, tint, false, 0.375 * s);
        hearts(r, shown.health, 4.5 * s, |i| [x + (41.0 + i * 8.0) * 1.5 * s, y + 18.0 * s]);

        // the addon shows the player's own armour here, and scales the items twice
        let mut items: Vec<(Option<ItemStack>, f64)> =
            ARMOR.iter().zip([42.0, 62.0, 82.0, 102.0]).map(|(slot, at)| (mobs::equipment(r.host, e, *slot), at)).collect();
        items.push((mobs::equipment(r.host, e, EquipmentSlot::MainHand), 122.0));
        let by = 1.35 * s;
        r.post(move |r| {
            for (stack, at) in &items {
                r.item(stack.as_ref(), (x + at * by) as i32, (y + 25.0 * by) as i32, by as f32, false, None);
            }
        });
    }
}

fn health_line(host: &dyn ClientHost, e: EntityRef, health: f64) -> String {
    format!("{} Dist: {}", tenth(health), tenth(world::distance_to(host, e)))
}

/// Ten boxes of two health each.
fn hearts(r: &mut HudRenderer, health: f64, size: f64, at: impl Fn(f64) -> [f64; 2]) {
    let mut left = health.clamp(0.0, 20.0).ceil() as i32;
    for i in 0..10 {
        let [x, y] = at(f64::from(i));
        r.quad(x, y, size * f64::from(left.min(2)), size, YELLOW);
        left -= 2;
        if left <= 0 {
            break;
        }
    }
}

impl Behaviour for TargetHud {
    fn render(&mut self, r: &mut HudRenderer) {
        let tick = TICK.get();
        if tick != self.ticked {
            self.ticked = tick;
            self.follow(r.host);
        }
        match self.mode.get() {
            Mode::Blackout => self.blackout(r),
            Mode::ExhibitionOld => self.exhibition_old(r),
            Mode::Exhibition => self.exhibition(r),
        }
    }
}
