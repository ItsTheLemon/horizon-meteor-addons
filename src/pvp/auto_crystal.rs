//! `AutoCrystalPlus` (BlackOut).
use super::CATEGORY;
use super::blackout::damage::{self, Terrain};
use super::blackout::extrapolation;
use super::blackout::facing::{PlaceData, place_on_direction};
use super::blackout::geometry::{B, Bb, P, above, below, block_box, bottom, containing, corner, crystal_box, crystal_box_at, intersects, middle, offset};
use super::blackout::module::{attack, place_against};
use super::blackout::rotate::{RotationType, should_rotate};
use super::blackout::switching::{SwitchMode, hand};
use super::blackout::timers::TimerList;
use super::blackout::ui::{BoxStyle, SwingSetting};
use super::blackout::{managers, range, rotation, server, world};
use super::{auto_mine, piston_crystal};
use meteor_client::module::{Behaviour, Frame, Info, Module};
use meteor_client::motion::{self, Me, Out};
use meteor_client::renderer::Renderer3D;
use meteor_client::settings::{Setting, SettingGroup, Settings, boolean, double, int};
use meteor_client::utils::{self, millis};
use meteor_client::{game, inv, mobs, player};
use mod_api::{ClientHost, EntityRef, ItemStack, SubmitCustomGeometryEvent};
use std::collections::HashMap;

const PRIORITY: f64 = 10.0;
const PLACING: rotation::Key = "Auto Crystal+ placing";
const ATTACKING: rotation::Key = "Auto Crystal+ attacking";
const CRYSTAL: &str = "minecraft:end_crystal";
const GAPPLES: [&str; 2] = ["minecraft:golden_apple", "minecraft:enchanted_golden_apple"];

meteor_client::meteor_enum! {
    pub enum DmgCheckMode { Normal => "Normal", Safe => "Safe" }
}
meteor_client::meteor_enum! {
    pub enum RenderMode { BlackOut => "BlackOut", Future => "Future", Earthhack => "Earthhack" }
}
meteor_client::meteor_enum! {
    pub enum CrystalSwitch {
        Disabled => "Disabled", Simple => "Simple", Gapple => "Gapple", Silent => "Silent", InvSilent => "InvSilent",
        PickSilent => "PickSilent"
    }
}
meteor_client::meteor_enum! {
    pub enum Sequential { Disabled => "Disabled", Weak => "Weak", Strong => "Strong", Strict => "Strict" }
}
meteor_client::meteor_enum! {
    pub enum ExplodeMode {
        FullCheck => "FullCheck", SelfDmgCheck => "SelfDmgCheck", SelfDmgOwn => "SelfDmgOwn", AlwaysOwn => "AlwaysOwn",
        Always => "Always"
    }
}
meteor_client::meteor_enum! {
    pub enum DelayMode { Seconds => "Seconds", Ticks => "Ticks" }
}
meteor_client::meteor_enum! {
    pub enum EarthFadeMode { Normal => "Normal", Up => "Up", Down => "Down", Shrink => "Shrink" }
}
meteor_client::meteor_enum! {
    pub enum FadeMode { Up => "Up", Down => "Down", Normal => "Normal" }
}
meteor_client::meteor_enum! {
    pub enum MineBroken { Near => "Near", Broken => "Broken", Never => "Never", Always => "Always" }
}

impl CrystalSwitch {
    /// The modes that switch only for the placing packet.
    fn silent(self) -> Option<SwitchMode> {
        match self {
            CrystalSwitch::Silent => Some(SwitchMode::Silent),
            CrystalSwitch::PickSilent => Some(SwitchMode::PickSilent),
            CrystalSwitch::InvSilent => Some(SwitchMode::InvSwitch),
            _ => None,
        }
    }
}
impl Sequential {
    fn ticks(self) -> i32 {
        match self {
            Sequential::Disabled => 0,
            Sequential::Weak => 1,
            Sequential::Strong => 2,
            Sequential::Strict => 3,
        }
    }
}
impl MineBroken {
    /// Whether to place on the mined block: before it is nearly mined, near its end, once mined.
    fn allows(self) -> [bool; 3] {
        match self {
            MineBroken::Near => [true, false, false],
            MineBroken::Broken => [true, true, false],
            MineBroken::Never => [false; 3],
            MineBroken::Always => [true; 3],
        }
    }
}

/// The damage a crystal does, and the health of those it does it to.
#[derive(Clone, Copy, Debug)]
struct Damage {
    enemy: f64,
    friend: f64,
    own: f64,
    enemy_hp: f64,
    friend_hp: f64,
}

struct PlaceSettings {
    instant: Setting<bool>,
    speed_limit: Setting<f64>,
    speed: Setting<f64>,
    delay_mode: Setting<DelayMode>,
    delay: Setting<f64>,
    delay_ticks: Setting<i32>,
    slow_damage: Setting<f64>,
    slow_speed: Setting<f64>,
}

struct ExplodeSettings {
    only_own: Setting<bool>,
    inhibit: Setting<bool>,
    existed_mode: Setting<DelayMode>,
    existed: Setting<f64>,
    existed_ticks: Setting<i32>,
    sequential: Setting<Sequential>,
    instant: Setting<bool>,
    speed_limit: Setting<f64>,
    speed: Setting<f64>,
    set_dead: Setting<bool>,
    set_dead_delay: Setting<f64>,
}

struct DamageSettings {
    check: Setting<DmgCheckMode>,
    min_place: Setting<f64>,
    max_place: Setting<f64>,
    min_place_ratio: Setting<f64>,
    max_friend_place: Setting<f64>,
    min_friend_place_ratio: Setting<f64>,
    mode: Setting<ExplodeMode>,
    min_explode: Setting<f64>,
    max_explode: Setting<f64>,
    min_explode_ratio: Setting<f64>,
    max_friend_explode: Setting<f64>,
    min_friend_explode_ratio: Setting<f64>,
    force_pop: Setting<f64>,
    anti_friend_pop: Setting<f64>,
    anti_self_pop: Setting<f64>,
}

struct Predicting {
    on: Setting<bool>,
    start_offset: Setting<i32>,
    offset: Setting<i32>,
    packets: Setting<i32>,
    delay: Setting<f64>,
    packet_delay: Setting<f64>,
}

struct Extrapolating {
    own: Setting<i32>,
    enemies: Setting<i32>,
    range: Setting<i32>,
    hitbox: Setting<i32>,
    smoothness: Setting<i32>,
}

struct Look {
    on: Setting<bool>,
    mode: Setting<RenderMode>,
    time: Setting<f64>,
    fade: Setting<FadeMode>,
    earth_fade: Setting<EarthFadeMode>,
    fade_time: Setting<f64>,
    move_speed: Setting<f64>,
    move_exponent: Setting<f64>,
    exponent: Setting<f64>,
    style: BoxStyle,
}

struct Compatibility {
    mine_damage: Setting<f64>,
    mine_place: Setting<bool>,
    mine_progress: Setting<f64>,
    mine_spam: Setting<bool>,
    mine_broken: Setting<MineBroken>,
    piston_attack: Setting<bool>,
    piston_place: Setting<bool>,
}

struct AutoCrystal {
    place: Setting<bool>,
    explode: Setting<bool>,
    pause_eat: Setting<bool>,
    performance: Setting<bool>,
    smart_rot: Setting<bool>,
    ignore_terrain: Setting<bool>,
    placing: PlaceSettings,
    exploding: ExplodeSettings,
    switch: Setting<CrystalSwitch>,
    switch_penalty: Setting<f64>,
    damage: DamageSettings,
    predicting: Predicting,
    extrapolating: Extrapolating,
    place_swing: SwingSetting,
    attack_swing: SwingSetting,
    look: Look,
    with: Compatibility,
    render_ext: Setting<bool>,
    render_self_ext: Setting<bool>,

    ticks_enabled: i64,
    place_timer: f64,
    place_limit_timer: f64,
    delay_timer: f64,
    delay_ticks: i32,
    /// The block the crystal goes in, and the side of the block under it to click.
    spot: Option<(B, B)>,
    attacked: TimerList<u32>,
    inhibited: TimerList<u32>,
    existed: HashMap<B, i64>,
    existed_ticks: HashMap<B, i64>,
    own: HashMap<B, i64>,
    boxes: HashMap<EntityRef, Bb>,
    hitboxes: HashMap<EntityRef, Bb>,
    range_pos: Option<P>,
    blocked: Vec<Bb>,
    earth: HashMap<B, [f64; 2]>,
    switch_timer: f64,
    confirmed: i64,
    last_millis: i64,
    last_attack: i64,
    placed: i32,
    cps: f64,
    explosions: Vec<i64>,
    predicts: Vec<(u32, P, i64)>,
    set_deads: Vec<(u32, i64)>,
    shown_at: Option<P>,
    shown_target: Option<P>,
    progress: f64,
    /// The boxes to draw and how much of their colours' alpha they have.
    drawn: Vec<(Bb, f64)>,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "auto-crystal+",
            "Breaks and places crystals automatically (but better). (BlackOut by OLEPOSSU and KassuK)",
        ),
        AutoCrystal::new,
    );
}

/// A number from 0 up, with a slider.
fn amount(g: &SettingGroup, name: &'static str, description: &'static str, default: f64, slider: f64) -> Setting<f64> {
    g.add(double(name, description, default).min(0).slider(0, slider))
}
fn ticks_ahead(g: &SettingGroup, name: &'static str, description: &'static str) -> Setting<i32> {
    g.add(int(name, description, 0).range(0, 100).slider_max(20))
}

impl PlaceSettings {
    fn new(g: &SettingGroup) -> Self {
        let instant = g.add(boolean("instant-place", "Ignores delay after crystal has disappeared.", true));
        let on = instant.clone();
        let speed_limit = g.add(
            double("speed-limit", "Maximum amount of place packets every second. 0 = no limit.", 0.0)
                .min(0)
                .slider(0, 20)
                .visible(move || on.get()),
        );
        let speed = amount(g, "place-speed", "How many times should the module place per second.", 10.0, 20.0);
        let delay_mode = g.add(DelayMode::setting(
            "place-delay-mode",
            "Should we count the delay in seconds or ticks.",
            DelayMode::Seconds,
        ));
        let (a, b) = (delay_mode.clone(), delay_mode.clone());
        PlaceSettings {
            instant,
            speed_limit,
            speed,
            delay_mode,
            delay: g.add(
                double("place-delay", "How many seconds after attacking a crystal should we place.", 0.0)
                    .min(0)
                    .slider(0, 1)
                    .visible(move || a.get() == DelayMode::Seconds),
            ),
            delay_ticks: g.add(
                int("place-delay-ticks", "How many ticks after attacking a crystal should we place.", 0)
                    .min(0)
                    .slider(0, 20)
                    .visible(move || b.get() == DelayMode::Ticks),
            ),
            slow_damage: amount(
                g,
                "slow-damage",
                "Switches to slow speed when the target would take under this amount of damage.",
                3.0,
                20.0,
            ),
            slow_speed: amount(
                g,
                "slow-speed",
                "How many times should the module place per second when damage is under slow damage.",
                2.0,
                20.0,
            ),
        }
    }
}

impl ExplodeSettings {
    fn new(g: &SettingGroup) -> Self {
        let only_own = g.add(boolean("only-own", "Only attacks own crystals.", false));
        let inhibit = g.add(boolean("inhibit", "Stops targeting attacked crystals.", false));
        let existed_mode = g.add(DelayMode::setting(
            "existed-mode",
            "Should crystal existed times be counted in seconds or ticks.",
            DelayMode::Seconds,
        ));
        let (a, b) = (existed_mode.clone(), existed_mode.clone());
        let existed = g.add(
            double("existed", "How many seconds should the crystal exist before attacking.", 0.0)
                .min(0)
                .slider(0, 1)
                .visible(move || a.get() == DelayMode::Seconds),
        );
        let existed_ticks = g.add(
            int("existed-ticks", "How many ticks should the crystal exist before attacking.", 0)
                .min(0)
                .slider(0, 20)
                .visible(move || b.get() == DelayMode::Ticks),
        );
        let sequential = g.add(Sequential::setting(
            "sequential",
            "Doesn't place and attack during the same tick.",
            Sequential::Disabled,
        ));
        let instant = g.add(boolean("instant-attack", "Delay isn't calculated for first attack.", true));
        let on = instant.clone();
        let speed_limit = g.add(
            double("explode-speed-limit", "How many times to hit any crystal each second. 0 = no limit", 0.0)
                .min(0)
                .slider(0, 20)
                .visible(move || on.get()),
        );
        let speed = g.add(
            double("explode-speed", "How many times to hit crystal each second.", 4.0).range(0.01, 20.0).slider(0.01, 20.0),
        );
        let set_dead = g.add(boolean(
            "set-dead",
            "Hides the crystal after hitting it. Not needed since the module already is smart enough.",
            false,
        ));
        let on = set_dead.clone();
        ExplodeSettings {
            only_own,
            inhibit,
            existed_mode,
            existed,
            existed_ticks,
            sequential,
            instant,
            speed_limit,
            speed,
            set_dead,
            set_dead_delay: g.add(
                double("set-dead-delay", "How long after hitting should the crystal disappear.", 0.05)
                    .range(0, 1)
                    .slider(0, 1)
                    .visible(move || on.get()),
            ),
        }
    }
}

impl DamageSettings {
    fn new(g: &SettingGroup) -> Self {
        let n = |name, description, default, slider| amount(g, name, description, default, slider);
        DamageSettings {
            check: g.add(DmgCheckMode::setting(
                "dmg-check-mode",
                "How safe are the placements (normal is good).",
                DmgCheckMode::Normal,
            )),
            min_place: n("min-place", "Minimum damage to place.", 4.0, 20.0),
            max_place: n("max-place", "Max self damage for placing.", 8.0, 20.0),
            min_place_ratio: n("min-place-ratio", "Max self damage ratio for placing (enemy / self).", 1.4, 5.0),
            max_friend_place: n("max-friend-place", "Max friend damage for placing.", 8.0, 20.0),
            min_friend_place_ratio: n(
                "min-friend-place-ratio",
                "Max friend damage ratio for placing (enemy / friend).",
                2.0,
                5.0,
            ),
            mode: g.add(ExplodeMode::setting(
                "explode-damage-mode",
                "Which things should be checked for exploding.",
                ExplodeMode::FullCheck,
            )),
            min_explode: n("min-explode", "Minimum enemy damage for exploding a crystal.", 2.5, 20.0),
            max_explode: n("max-explode", "Max self damage for exploding a crystal.", 9.0, 20.0),
            min_explode_ratio: n(
                "min-explode-ratio",
                "Max self damage ratio for exploding a crystal (enemy / self).",
                1.1,
                5.0,
            ),
            max_friend_explode: n("max-friend-explode", "Max friend damage for exploding a crystal.", 12.0, 20.0),
            min_friend_explode_ratio: n(
                "min-friend-explode-ratio",
                "Min friend damage ratio for exploding a crystal (enemy / friend).",
                2.0,
                5.0,
            ),
            force_pop: n("force-pop", "Ignores damage checks if any enemy will be popped in x hits.", 1.0, 10.0),
            anti_friend_pop: n(
                "anti-friend-pop",
                "Cancels any action if any friend will be popped in x hits.",
                1.0,
                10.0,
            ),
            anti_self_pop: n("anti-self-pop", "Cancels any action if you will be popped in x hits.", 1.0, 10.0),
        }
    }
}

impl Look {
    fn new(g: &SettingGroup) -> Self {
        let on = g.add(boolean("render", "Renders box on placement.", true));
        let mode = g.add(RenderMode::setting("render-mode", "What should the render look like.", RenderMode::BlackOut));
        let is = |all: &'static [RenderMode]| {
            let mode = mode.clone();
            move || all.contains(&mode.get())
        };
        const TIMED: &[RenderMode] = &[RenderMode::Earthhack, RenderMode::Future];
        const MOVING: &[RenderMode] = &[RenderMode::BlackOut];
        let slide = |name, description, default: f64, modes| {
            g.add(double(name, description, default).min(0).slider(0, 10).visible(is(modes)))
        };
        Look {
            time: slide("render-time", "How long the box should remain in full alpha value.", 0.3, TIMED),
            fade: g.add(
                FadeMode::setting("fade-mode", "How the box should appear and go.", FadeMode::Normal).visible(is(MOVING)),
            ),
            earth_fade: g.add(
                EarthFadeMode::setting("earth-fade-mode", "How the box should go.", EarthFadeMode::Normal)
                    .visible(is(&[RenderMode::Earthhack])),
            ),
            fade_time: slide("fade-time", "How long the fading should take.", 1.0, TIMED),
            move_speed: slide("animation-move-speed", "How fast should blackout mode box move.", 1.0, MOVING),
            move_exponent: slide(
                "animation-move-exponent",
                "Moves faster when longer away from the target.",
                2.0,
                MOVING,
            ),
            exponent: slide("animation-exponent", "How fast should blackout mode box grow.", 3.0, MOVING),
            style: BoxStyle::red(g),
            on,
            mode,
        }
    }
}

impl Compatibility {
    fn new(g: &SettingGroup) -> Self {
        let mine_damage =
            g.add(double("auto-mine-damage", "Prioritizes placing on automine target block.", 1.1).min(1).slider(1, 5));
        let mine_place =
            g.add(boolean("auto-mine-place", "Ignores automine block before if actually breaks.", true));
        let (a, b) = (mine_place.clone(), mine_place.clone());
        Compatibility {
            mine_damage,
            mine_place,
            mine_progress: g.add(
                double("auto-mine-progress", "Ignores the block after it has reached this progress.", 0.95)
                    .range(0, 1)
                    .slider(0, 1)
                    .visible(move || a.get()),
            ),
            mine_spam: g.add(
                boolean("auto-mine-spam", "Spams crystals before the block breaks.", false).visible(move || b.get()),
            ),
            mine_broken: g.add(MineBroken::setting(
                "auto-mine-broken",
                "Doesn't place on automine block.",
                MineBroken::Near,
            )),
            piston_attack: g.add(boolean(
                "piston-crystal-attack",
                "Doesn't attack the crystal placed by piston crystal.",
                true,
            )),
            piston_place: g.add(boolean(
                "piston-crystal-placing",
                "Doesn't place crystals when piston crystal is enabled.",
                true,
            )),
        }
    }
}

impl AutoCrystal {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let place = settings.group("Place");
        let explode = settings.group("Explode");
        let switch = settings.group("Switch");
        let damage = settings.group("Damage");
        let id = settings.group("ID Predict");
        let ahead = settings.group("Extrapolation");
        let render = settings.group("Render");
        let compatibility = settings.group("Compatibility");
        let debug = settings.group("Debug");
        AutoCrystal {
            place: g.add(boolean("place", "Places crystals.", true)),
            explode: g.add(boolean("explode", "Explodes crystals.", true)),
            pause_eat: g.add(boolean("pause-eat", "Pauses while eating.", false)),
            performance: g.add(boolean("performance-mode", "Doesn't calculate placements as often.", false)),
            smart_rot: g.add(boolean(
                "smart-rotations",
                "Looks at the top of placement block to make the ca faster.",
                true,
            )),
            ignore_terrain: g.add(boolean("ignore-terrain", "Spams trough terrain to kill your enemy.", true)),
            placing: PlaceSettings::new(&place),
            exploding: ExplodeSettings::new(&explode),
            switch: switch.add(CrystalSwitch::setting(
                "switch-mode",
                "Mode for switching to crystal in main hand.",
                CrystalSwitch::Disabled,
            )),
            switch_penalty: amount(
                &switch,
                "switch-penalty",
                "Time to wait after switching before hitting crystals.",
                0.25,
                1.0,
            ),
            damage: DamageSettings::new(&damage),
            predicting: Predicting {
                on: id.add(boolean("id-predict", "Hits the crystal before it spawns.", false)),
                start_offset: id.add(
                    int("id-start-offset", "How many id's ahead should we attack.", 1).min(0).slider_max(10),
                ),
                offset: id.add(
                    int("id-packet-offset", "How many id's ahead should we attack between id packets.", 1)
                        .min(1)
                        .slider_max(10),
                ),
                packets: id.add(int("id-packets", "How many packets to send.", 1).min(1).slider_max(10)),
                delay: amount(
                    &id,
                    "id-start-delay",
                    "Starts sending id predict packets after this many seconds.",
                    0.05,
                    1.0,
                ),
                packet_delay: amount(
                    &id,
                    "id-packet-delay",
                    "Waits this many seconds between sending ID packets.",
                    0.05,
                    1.0,
                ),
            },
            extrapolating: Extrapolating {
                own: ticks_ahead(
                    &ahead,
                    "self-extrapolation",
                    "How many ticks of movement should be predicted for self damage checks.",
                ),
                enemies: ticks_ahead(
                    &ahead,
                    "extrapolation",
                    "How many ticks of movement should be predicted for enemy damage checks.",
                ),
                range: ticks_ahead(
                    &ahead,
                    "range-extrapolation",
                    "How many ticks of movement should be predicted for attack ranges before placing.",
                ),
                hitbox: ticks_ahead(
                    &ahead,
                    "hitbox-extrapolation",
                    "How many ticks of movement should be predicted for hitboxes in placing checks.",
                ),
                smoothness: ahead.add(
                    int(
                        "extrapolation-smoothening",
                        "How many earlier ticks should be used in average calculation for extrapolation motion.",
                        2,
                    )
                    .range(1, 20)
                    .slider(1, 20),
                ),
            },
            place_swing: SwingSetting::new(
                &render,
                ["place-swing", "Renders swing animation when placing a crystal.", "place-hand"],
            ),
            attack_swing: SwingSetting::new(
                &render,
                ["attack-swing", "Renders swing animation when attacking a crystal.", "attack-hand"],
            ),
            look: Look::new(&render),
            with: Compatibility::new(&compatibility),
            render_ext: debug.add(boolean(
                "render-extrapolation",
                "Renders boxes at players' predicted positions.",
                false,
            )),
            render_self_ext: debug.add(boolean(
                "render-self-extrapolation",
                "Renders box at your predicted position.",
                false,
            )),
            ticks_enabled: 0,
            place_timer: 0.0,
            place_limit_timer: 0.0,
            delay_timer: 0.0,
            delay_ticks: 0,
            spot: None,
            attacked: TimerList::default(),
            inhibited: TimerList::default(),
            existed: HashMap::new(),
            existed_ticks: HashMap::new(),
            own: HashMap::new(),
            boxes: HashMap::new(),
            hitboxes: HashMap::new(),
            range_pos: None,
            blocked: Vec::new(),
            earth: HashMap::new(),
            switch_timer: 0.0,
            confirmed: i64::from(i32::MIN),
            last_millis: millis(),
            last_attack: 0,
            placed: 0,
            cps: 0.0,
            explosions: Vec::new(),
            predicts: Vec::new(),
            set_deads: Vec::new(),
            shown_at: None,
            shown_target: None,
            progress: 0.0,
            drawn: Vec::new(),
        }
    }

    // --- one frame ---

    fn update(&mut self, host: &mut dyn ClientHost) {
        let Some(crystal) = inv::key(host, CRYSTAL) else { return };
        let good = move |s: Option<&ItemStack>| s.is_some_and(|s| s.item() == crystal);
        let held = hand(host, &good);
        if !self.performance.get() {
            self.update_placement(host);
        }
        let to_use = self.switch_hand(host, held, &good);
        if let Some((pos, dir)) = self.spot {
            self.place_step(host, pos, dir, to_use, &good);
        }
        let target = self.find_target(host, held.is_some());
        let rotates = should_rotate(RotationType::Attacking);
        let Some(target) = target else {
            if rotates {
                rotation::end(ATTACKING);
            }
            return;
        };
        let at = world::position(host, target);
        if self.placed >= self.exploding.sequential.get().ticks()
            && !self.attacked.contains(&target.id())
            && self.attack_delay_passed()
            && self.existed_long_enough(containing(at))
            && (!rotates || self.turn_to(host, target, at))
        {
            self.hit(host, target.id(), at);
        }
    }

    /// The switching that stays: `Simple` and `Gapple`. The hand to place with.
    fn switch_hand(&mut self, host: &dyn ClientHost, held: Option<bool>, good: &dyn Fn(Option<&ItemStack>) -> bool) -> Option<bool> {
        let to_crystal = |s: &mut Self| {
            let slot = inv::find_in_hotbar(host, good).slot;
            if s.spot.is_some() && held.is_none() && slot >= 0 {
                s.swap(host, slot, false);
                return Some(false);
            }
            held
        };
        match self.switch.get() {
            CrystalSwitch::Simple => to_crystal(self),
            CrystalSwitch::Gapple if managers::is_holding(host, &[CRYSTAL, GAPPLES[0], GAPPLES[1]]) => {
                let is_gapple = |s: Option<&ItemStack>| GAPPLES.iter().any(|id| inv::is(host, s, id));
                let slot = inv::find_in_hotbar(host, &is_gapple).slot;
                if !game::use_key() || slot < 0 {
                    return to_crystal(self);
                }
                if hand(host, &is_gapple).is_none() {
                    self.swap(host, slot, false);
                }
                hand(host, good)
            }
            _ => held,
        }
    }

    /// `InvUtils.swap`: the module's own packet for it counts for the switch penalty too.
    fn swap(&mut self, host: &dyn ClientHost, slot: i32, back: bool) {
        if managers::slot() != slot {
            self.switch_timer = self.switch_penalty.get();
        }
        inv::swap(host, slot, back);
    }

    fn place_step(&mut self, host: &dyn ClientHost, pos: B, dir: B, held: Option<bool>, good: &dyn Fn(Option<&ItemStack>) -> bool) {
        if self.paused(host) || self.with.piston_place.get() && piston_crystal::is_active() {
            return;
        }
        let silent = self.switch.get().silent().filter(|_| held.is_none());
        let slot = silent.and_then(|mode| mode.find(host, good)).map(|f| f.slot);
        if held.is_none() && slot.is_none() {
            return;
        }
        let rotates = should_rotate(RotationType::Interact);
        let at = self.smart_rot.get().then(|| bottom(pos));
        if rotates && !rotation::start_block(host, below(pos), at, PRIORITY, RotationType::Interact, PLACING)
            || !self.speed_check(host, pos)
            || !self.delay_check()
        {
            return;
        }
        self.place_crystal(host, pos, dir, held, silent.zip(slot));
    }

    fn place_crystal(&mut self, host: &dyn ClientHost, pos: B, dir: B, held: Option<bool>, silent: Option<(SwitchMode, i32)>) {
        let under = below(pos);
        let fade = self.look.fade_time.get();
        if self.look.mode.get() == RenderMode::Earthhack {
            self.earth.insert(under, [fade + self.look.time.get(), fade]);
        }
        let [x, y, z] = corner(pos);
        self.blocked.push([[x - 0.5, y, z - 0.5], [x + 1.5, y + 1.0, z + 1.5]]);
        if let Some((mode, slot)) = silent {
            if mode == SwitchMode::Silent {
                self.swap(host, slot, true);
            } else {
                if mode == SwitchMode::InvSwitch && managers::slot() != inv::selected(host) {
                    // the slot the game has not sent yet goes out with the click
                    self.switch_timer = self.switch_penalty.get();
                }
                if !mode.to(host, slot) {
                    return;
                }
            }
        }
        self.place_limit_timer = 0.0;
        self.place_timer = 1.0;
        self.placed = 0;
        self.note_placed(pos);
        let offhand = held.unwrap_or(false);
        place_against(host, offhand, PlaceData { pos: under, dir });
        self.place_swing.play(offhand);
        if should_rotate(RotationType::Interact) {
            rotation::end(PLACING);
        }
        if let Some((mode, _)) = silent {
            mode.back(host);
        }
        if self.predicting.on.get() {
            self.predict(host, bottom(pos));
        }
    }

    /// A crystal was put here, by this module or by hand.
    fn note_placed(&mut self, pos: B) {
        self.own.insert(pos, millis());
        self.blocked.push(crystal_box(pos));
        match self.exploding.existed_mode.get() {
            DelayMode::Seconds => self.existed.entry(pos).or_insert_with(millis),
            DelayMode::Ticks => self.existed_ticks.entry(pos).or_insert(self.ticks_enabled),
        };
    }

    fn predict(&mut self, host: &dyn ClientHost, at: P) {
        let highest = utils::entities(host).into_iter().map(|e| i64::from(e.id())).fold(self.confirmed, i64::max);
        self.confirmed = highest;
        let s = &self.predicting;
        let step = s.offset.get();
        for n in 0..s.packets.get() {
            let i = i64::from(n) * i64::from(step);
            let when = s.delay.get() + s.packet_delay.get() * i as f64;
            if let Ok(id) = u32::try_from(highest + i64::from(s.start_offset.get()) + i) {
                self.predicts.push((id, at, millis() + (when * 1000.0).round() as i64));
            }
        }
    }

    /// The crystal to blow up.
    fn find_target(&self, host: &dyn ClientHost, held: bool) -> Option<EntityRef> {
        if self.paused(host)
            || !held && self.switch.get().silent().is_none()
            || !self.explode.get()
            || self.switch_timer > 0.0
        {
            return None;
        }
        let pistons = piston_crystal::crystal_pos().filter(|_| self.with.piston_attack.get());
        let mut best: Option<(EntityRef, Damage)> = None;
        for e in utils::entities(host) {
            if !world::is_crystal(host, e) || self.inhibited.contains(&e.id()) {
                continue;
            }
            let at = world::position(host, e);
            if pistons == Some(containing(at)) {
                continue;
            }
            let Some(dmg) = self.can_explode(host, at, true) else { continue };
            let better = best.is_none_or(|(_, b)| match self.damage.check.get() {
                DmgCheckMode::Normal => dmg.enemy > b.enemy,
                // both by this one's damage to the enemy, as in the addon
                DmgCheckMode::Safe => dmg.own / dmg.enemy < b.own / dmg.enemy,
            });
            if better {
                best = Some((e, dmg));
            }
        }
        best.map(|b| b.0)
    }

    fn turn_to(&self, host: &dyn ClientHost, target: EntityRef, at: P) -> bool {
        let Some(bb) = target.bounding_box(host) else { return false };
        let in_the_way = self.spot.is_some_and(|(pos, _)| intersects(bb, space(pos)));
        let by = if in_the_way { -0.1 } else { 0.1 };
        let at = self.smart_rot.get().then_some(at);
        rotation::start(host, bb, at, PRIORITY + by, RotationType::Attacking, ATTACKING)
    }

    /// `attackEntity`.
    fn hit(&mut self, host: &dyn ClientHost, id: u32, at: P) {
        self.last_attack = millis();
        self.attacked.add(id, 1.0 / self.exploding.speed.get());
        if self.exploding.inhibit.get() {
            self.inhibited.add(id, 0.5);
        }
        self.delay_timer = 0.0;
        self.delay_ticks = 0;
        match self.exploding.existed_mode.get() {
            DelayMode::Seconds => self.existed.remove(&containing(at)),
            DelayMode::Ticks => self.existed_ticks.remove(&containing(at)),
        };
        range::register_attack(host, crystal_box_at(at));
        attack(id);
        self.attack_swing.play(false);
        self.blocked.clear();
        if self.exploding.set_dead.get() && utils::entities(host).iter().any(|e| e.id() == id) {
            self.set_deads.push((id, millis() + (self.exploding.set_dead_delay.get() * 1000.0).round() as i64));
        }
    }

    /// `checkDelayed`.
    fn run_delayed(&mut self, host: &dyn ClientHost) {
        let now = millis();
        let (due, later) = std::mem::take(&mut self.predicts).into_iter().partition(|p| now >= p.2);
        self.predicts = later;
        let due: Vec<(u32, P, i64)> = due;
        for (id, at, _) in due {
            self.hit(host, id, at);
        }
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.set_deads).into_iter().partition(|d| now >= d.1);
        self.set_deads = later;
        if let Some(me) = motion::me() {
            due.into_iter().for_each(|(id, _)| me.remove_entity(id));
        }
    }

    // --- checks ---

    fn paused(&self, host: &dyn ClientHost) -> bool {
        self.pause_eat.get() && player::is_using_item(host)
    }
    fn attack_delay_passed(&self) -> bool {
        let s = &self.exploding;
        let speed = if s.instant.get() { &s.speed_limit } else { &s.speed }.get();
        s.instant.get() && speed <= 0.0 || millis() as f64 > self.last_attack as f64 + 1000.0 / speed
    }
    fn existed_long_enough(&self, pos: B) -> bool {
        let s = &self.exploding;
        match s.existed_mode.get() {
            DelayMode::Seconds => {
                self.existed.get(&pos).is_none_or(|t| millis() as f64 > *t as f64 + s.existed.get() * 1000.0)
            }
            DelayMode::Ticks => {
                self.existed_ticks.get(&pos).is_none_or(|t| self.ticks_enabled >= t + i64::from(s.existed_ticks.get()))
            }
        }
    }
    fn delay_check(&self) -> bool {
        match self.placing.delay_mode.get() {
            DelayMode::Seconds => self.delay_timer >= self.placing.delay.get(),
            DelayMode::Ticks => self.delay_ticks >= self.placing.delay_ticks.get(),
        }
    }
    fn speed_check(&self, host: &dyn ClientHost, pos: B) -> bool {
        let limit = self.placing.speed_limit.get();
        if limit > 0.0 && self.place_limit_timer < 1.0 / limit {
            return false;
        }
        let free = || !self.blocked.iter().any(|b| intersects(*b, block_box(pos, 2.0)));
        self.placing.instant.get() && !self.slow(host) && free() || self.place_timer <= 0.0
    }
    /// `shouldSlow`.
    fn slow(&self, host: &dyn ClientHost) -> bool {
        self.spot.is_some_and(|(pos, _)| self.damage_at(host, bottom(pos), false).enemy <= self.placing.slow_damage.get())
    }
    fn holds_crystals(&self, host: &dyn ClientHost) -> bool {
        let Some(crystal) = inv::key(host, CRYSTAL) else { return false };
        let good = move |s: Option<&ItemStack>| s.is_some_and(|s| s.item() == crystal);
        match self.switch.get().silent() {
            Some(mode) => mode.find(host, &good).is_some(),
            None => hand(host, &good).is_some(),
        }
    }

    /// `canExplode`, or with `attack` off `canExplodePlacing`: the damage if so.
    fn can_explode(&self, host: &dyn ClientHost, at: P, attack: bool) -> Option<Damage> {
        let own = self.own.contains_key(&containing(at));
        if self.exploding.only_own.get() && !own || !self.in_attack_range(host, at, attack) {
            return None;
        }
        let dmg = self.damage_at(host, at, attack);
        self.explode_check(host, dmg, own).then_some(dmg)
    }
    fn in_attack_range(&self, host: &dyn ClientHost, at: P, now: bool) -> bool {
        range::in_attack_range(host, crystal_box_at(at), if now { None } else { self.range_pos })
    }

    /// `getDmg`.
    fn damage_at(&self, host: &dyn ClientHost, at: P, attack: bool) -> Damage {
        let terrain =
            Terrain { ignore: self.mined_away(attack), obsidian: None, ignore_terrain: self.ignore_terrain.get() };
        let mut out = Damage { enemy: -1.0, friend: -1.0, own: 0.0, enemy_hp: -1.0, friend_hp: -1.0 };
        let Some(me) = world::me(host) else { return out };
        let mine = self.boxes.get(&me).copied().unwrap_or_else(|| world::my_box(host));
        out.own = damage::crystal(host, me, mine, at, terrain);
        let mined = auto_mine::target_pos() == Some(below(containing(at)));
        for (&p, &bb) in &self.boxes {
            let health = mobs::health(host, p).unwrap_or(0.0);
            if health <= 0.0 || p == me {
                continue;
            }
            let mut dmg = damage::crystal(host, p, bb, at, terrain);
            if mined {
                dmg *= self.with.mine_damage.get();
            }
            let (most, hp) = if utils::is_friend(host, p) {
                (&mut out.friend, &mut out.friend_hp)
            } else {
                (&mut out.enemy, &mut out.enemy_hp)
            };
            if dmg > *most {
                *most = dmg;
                *hp = f64::from(health + mobs::absorption(host, p));
            }
        }
        out
    }

    /// `placeDamageCheck`.
    fn place_check(&self, host: &dyn ClientHost, d: Damage, best: Option<Damage>) -> bool {
        let s = &self.damage;
        if best.is_some_and(|b| match s.check.get() {
            DmgCheckMode::Normal => d.enemy < b.enemy,
            DmgCheckMode::Safe => d.own / d.enemy > b.own / b.enemy,
        }) {
            return false;
        }
        let hp = f64::from(player::total_health(host));
        if hp >= 0.0 && d.own * s.anti_self_pop.get() >= hp
            || d.friend_hp >= 0.0 && d.friend * s.anti_friend_pop.get() >= d.friend_hp
        {
            return false;
        }
        if d.enemy_hp >= 0.0 && d.enemy * s.force_pop.get() >= d.enemy_hp {
            return true;
        }
        !(d.enemy < s.min_place.get()
            || d.friend > s.max_friend_place.get()
            || d.friend >= 0.0 && d.enemy / d.friend < s.min_friend_place_ratio.get()
            || d.own > s.max_place.get())
            && (d.own < 0.0 || d.enemy / d.own >= s.min_place_ratio.get())
    }

    /// `explodeDamageCheck`.
    fn explode_check(&self, host: &dyn ClientHost, d: Damage, own: bool) -> bool {
        let s = &self.damage;
        let mode = s.mode.get();
        let check_self = mode != ExplodeMode::Always;
        let check_enemy = match mode {
            ExplodeMode::FullCheck => true,
            ExplodeMode::SelfDmgOwn | ExplodeMode::AlwaysOwn => !own,
            _ => false,
        };
        let hp = f64::from(player::total_health(host));
        // the addon has "force pop" here where placing has "anti self pop"
        if check_self
            && (hp >= 0.0 && d.own * s.force_pop.get() >= hp
                || d.friend_hp >= 0.0 && d.friend * s.anti_friend_pop.get() >= d.friend_hp)
        {
            return false;
        }
        if check_enemy {
            if d.enemy_hp >= 0.0 && d.enemy * s.force_pop.get() >= d.enemy_hp {
                return true;
            }
            if d.enemy < s.min_explode.get()
                || d.friend >= 0.0 && d.enemy / d.friend < s.min_friend_explode_ratio.get()
                || d.own >= 0.0 && d.enemy / d.own < s.min_explode_ratio.get()
            {
                return false;
            }
        }
        !check_self || d.friend <= s.max_friend_explode.get() && d.own <= s.max_explode.get()
    }

    /// `ignorePos`: the block Auto Mine is about to break.
    fn mined_away(&self, attack: bool) -> Option<B> {
        let c = &self.with;
        if !c.mine_place.get() || !c.mine_spam.get() && attack || auto_mine::mine_progress() <= c.mine_progress.get() {
            return None;
        }
        auto_mine::target_pos()
    }
    /// `blockBroken`: not to place on the block Auto Mine is at.
    fn block_broken(&self, pos: B) -> bool {
        if !self.with.mine_place.get() || auto_mine::target_pos() != Some(pos) {
            return false;
        }
        let progress = auto_mine::mine_progress();
        let near = self.with.mine_progress.get();
        let [normal, nearly, broken] = self.with.mine_broken.get().allows();
        progress >= 1.0 && !broken || progress >= near && !nearly || progress < near && !normal
    }

    // --- where ---

    fn update_placement(&mut self, host: &dyn ClientHost) {
        self.spot = if self.place.get() { self.find_spot(host) } else { None };
    }

    /// `getPlacePos`.
    fn find_spot(&self, host: &dyn ClientHost) -> Option<(B, B)> {
        let r = range::place_range().ceil() as i32;
        let eye = containing(player::eye(host));
        let mut best = None;
        let mut highest: Option<Damage> = None;
        for x in -r..=r {
            for y in -r..=r {
                for z in -r..=r {
                    let pos = offset(eye, [x, y, z]);
                    let under = below(pos);
                    if !world::is_air(host, pos)
                        || server::old_crystals() && !world::is_air(host, above(pos))
                        || !matches!(world::block(host, under).as_str(), "minecraft:obsidian" | "minecraft:bedrock")
                        || self.block_broken(under)
                    {
                        continue;
                    }
                    let Some(dir) = place_on_direction(host, under) else { continue };
                    if !range::in_place_range(host, under) || !self.in_attack_range(host, bottom(pos), false) {
                        continue;
                    }
                    let dmg = self.damage_at(host, bottom(pos), false);
                    if !self.place_check(host, dmg, highest)
                        || world::entity_in(host, space(pos), Some(&self.hitboxes), |e| self.in_the_way(host, e))
                    {
                        continue;
                    }
                    best = Some((pos, dir));
                    highest = Some(dmg);
                }
            }
        }
        best
    }

    /// `validForIntersect`: a crystal that will be blown up does not count.
    fn in_the_way(&self, host: &dyn ClientHost, e: EntityRef) -> bool {
        if world::is_crystal(host, e) && self.can_explode(host, world::position(host, e), false).is_some() {
            return false;
        }
        !(utils::is_player(host, e) && world::is_spectator(host, e))
    }

    // --- the shown box ---

    fn animate(&mut self, host: &dyn ClientHost, delta: f64) {
        self.drawn.clear();
        if self.look.on.get() {
            let target = self.spot.map(|s| corner(s.0)).filter(|_| !self.paused(host) && self.holds_crystals(host));
            match self.look.mode.get() {
                RenderMode::BlackOut => self.animate_blackout(target, delta),
                RenderMode::Future => {
                    let fade = self.look.fade_time.get();
                    if target.is_some() {
                        self.shown_at = target;
                        self.progress = fade + self.look.time.get();
                    } else {
                        self.progress = (self.progress - delta).max(0.0);
                    }
                    if let Some([x, y, z]) = self.shown_at.filter(|_| self.progress > 0.0) {
                        let alpha = (self.progress / fade).min(1.0);
                        self.drawn.push(([[x, y - 1.0, z], [x + 1.0, y, z + 1.0]], alpha));
                    }
                }
                RenderMode::Earthhack => {
                    self.earth.retain(|_, left| left[0] > delta);
                    let fade = self.look.earth_fade.get();
                    for (pos, left) in &mut self.earth {
                        let alpha = (left[0] / left[1]).min(1.0);
                        let (down, up, width) = match fade {
                            EarthFadeMode::Normal => (0.0, 1.0, 0.5),
                            EarthFadeMode::Up => (1.0 - alpha, 1.0, 0.5),
                            EarthFadeMode::Down => (0.0, alpha, 0.5),
                            EarthFadeMode::Shrink => (0.5 - alpha / 2.0, 0.5 + alpha / 2.0, alpha / 2.0),
                        };
                        self.drawn.push((column(corner(*pos), down, up, width), alpha));
                        left[0] -= delta;
                    }
                }
            }
        }
        if self.render_ext.get() {
            let me = world::me(host);
            let own = self.render_self_ext.get();
            self.drawn.extend(self.boxes.iter().filter(|(p, _)| own || Some(**p) != me).map(|(_, bb)| (*bb, 1.0)));
        }
    }

    /// The box that glides from place to place.
    fn animate_blackout(&mut self, target: Option<P>, delta: f64) {
        self.progress = if target.is_some() { (self.progress + delta).min(1.0) } else { (self.progress - delta).max(0.0) };
        self.shown_target = target.or(self.shown_target);
        if let Some(to) = self.shown_target {
            self.shown_at = Some(match self.shown_at {
                None => to,
                Some(at) => glide(at, to, delta * self.look.move_speed.get() * 5.0, self.look.move_exponent.get() - 1.0),
            });
        }
        let r = 0.5 - (1.0 - self.progress).powf(self.look.exponent.get()) / 2.0;
        let Some(at) = self.shown_at.filter(|_| r >= 0.001) else { return };
        let (down, up, width) = match self.look.fade.get() {
            FadeMode::Up => (-(r * 2.0), 0.0, 0.5),
            FadeMode::Down => (-1.0, -1.0 + r * 2.0, 0.5),
            FadeMode::Normal => (-0.5 - r, -0.5 + r, r),
        };
        self.drawn.push((column(at, down, up, width), 1.0));
    }
}

/// The space a new crystal needs free of entities.
fn space(pos: B) -> Bb {
    block_box(pos, if server::cc() { 1.0 } else { 2.0 })
}

/// A box around the middle of the block at `at`.
fn column([x, y, z]: P, down: f64, up: f64, width: f64) -> Bb {
    [[x + 0.5 - width, y + down, z + 0.5 - width], [x + 0.5 + width, y + up, z + 0.5 + width]]
}

/// `smoothMove`; every axis goes by the distance in x too, as in the addon.
fn glide(at: P, to: P, delta: f64, exponent: f64) -> P {
    let far_x = (at[0] - to[0]).abs();
    std::array::from_fn(|i| {
        let step = (far_x + (at[i] - to[i]).abs().powf(exponent)) * delta;
        if at[i] > to[i] { (at[i] - step).max(to[i]) } else { (at[i] + step).min(to[i]) }
    })
}

impl Behaviour for AutoCrystal {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.ticks_enabled = 0;
        self.earth.clear();
        self.existed.clear();
        self.existed_ticks.clear();
        self.blocked.clear();
        self.boxes.clear();
        self.own.clear();
        self.shown_at = None;
        self.progress = 0.0;
        self.last_millis = millis();
        self.attacked.clear();
        self.last_attack = 0;
        self.predicts.clear();
        self.set_deads.clear();
    }

    fn info_string(&self) -> Option<String> {
        Some(format!("{:.1}", self.cps))
    }

    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.delay_ticks += 1;
        self.ticks_enabled += 1;
        self.placed += 1;
        let Some(me) = world::me(host) else { return };
        let s = &self.extrapolating;
        let smooth = s.smoothness.get();
        let (own, enemies, hitbox) = (s.own.get(), s.enemies.get(), s.hitbox.get());
        self.boxes = extrapolation::all(host, |p| if p == me { own } else { enemies }, smooth);
        self.hitboxes = extrapolation::all(host, |_| hitbox, smooth);
        self.range_pos = Some(match extrapolation::extrapolate(host, me, s.range.get(), smooth) {
            None => player::eye(host),
            Some(bb) => {
                let [x, _, z] = middle(bb);
                [x, bb[0][1] + world::eye_height(host), z]
            }
        });
        let now = millis();
        let keep = 5000.0 + self.exploding.existed.get() * 1000.0;
        self.existed.retain(|_, t| ((now - *t) as f64) < keep);
        let (ticks, keep) = (self.ticks_enabled, 100 + i64::from(self.exploding.existed_ticks.get()));
        self.existed_ticks.retain(|_, t| ticks - *t < keep);
        self.own.retain(|_, t| now - *t < 5000);
        if self.performance.get() {
            self.update_placement(host);
        }
    }

    fn entity_added(&mut self, _m: &Module, host: &mut dyn ClientHost, id: u32) {
        self.confirmed = i64::from(id);
        let Some(spot) = self.spot else { return };
        let added = utils::entities(host).into_iter().find(|e| e.id() == id);
        if added.is_some_and(|e| containing(world::position(host, e)) == spot.0) {
            self.explosions.push(millis());
        }
    }

    /// The player's own packets, and other modules'.
    fn packet_sending(&mut self, _m: &Module, me: Me, packet: &mut Out) -> bool {
        match packet {
            Out::Carried { .. } => self.switch_timer = self.switch_penalty.get(),
            Out::UseItemOn { offhand, pos, .. } => {
                let host = me.host();
                let crystal = if *offhand {
                    inv::is(host, inv::off_hand(host).as_ref(), CRYSTAL)
                } else {
                    managers::is_holding(host, &[CRYSTAL])
                };
                if crystal {
                    self.note_placed(above(*pos));
                }
            }
            _ => {}
        }
        true
    }

    fn frame(&mut self, _m: &Module, host: &mut dyn ClientHost, _frame: Frame) {
        self.attacked.update();
        self.inhibited.update();
        let now = millis();
        let delta = (now - self.last_millis) as f64 / 1000.0;
        self.last_millis = now;
        self.explosions.retain(|t| now - t < 5000);
        // whole for four seconds, then fading for one
        self.cps = self.explosions.iter().map(|t| (5.0 - (now - t) as f64 / 1000.0).min(1.0)).sum::<f64>() / 4.5;
        let speed = if self.slow(host) { self.placing.slow_speed.get() } else { self.placing.speed.get() };
        self.place_timer = (self.place_timer - delta * speed).max(0.0);
        self.place_limit_timer += delta;
        self.delay_timer += delta;
        self.switch_timer = (self.switch_timer - delta).max(0.0);
        self.update(host);
        self.run_delayed(host);
        self.animate(host, delta);
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        for (bb, alpha) in &self.drawn {
            self.look.style.draw_faded(&mut r, *bb, *alpha);
        }
        r.flush(&mut *event.draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glides_without_passing_the_target() {
        assert_eq!(glide([0.0; 3], [1.0, 2.0, -3.0], 10.0, 1.0), [1.0, 2.0, -3.0]);
        let near = glide([0.0; 3], [1.0, 2.0, 0.0], 0.1, 1.0);
        assert!((near[0] - 0.2).abs() < 1e-9 && (near[1] - 0.3).abs() < 1e-9 && near[2] == 0.0);
    }
}
