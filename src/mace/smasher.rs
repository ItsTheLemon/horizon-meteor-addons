//! `Smasher` (Quzr Addon): a mace smash straight down on the entity the player just hit, from as high as
//! its own column allows, all in one server tick.
use super::burst_heights::{self as burst, Limits, Plan, Profile};
use super::{CATEGORY, MACE, combat, is_air, totems};
use meteor_client::game::{self, SwingMode};
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::motion::{self, In, Me, Out};
use meteor_client::settings::{Setting, Settings, boolean, double, int, string, strings};
use meteor_client::{damage, interact, inv, mobs, player, utils};
use mod_api::{ClientHost, ClipBlock, ClipFluid, EntityRef, EquipmentSlot, GameMode};
use std::cell::Cell;

type P = [f64; 3];

pub const MAX_ATTACK_HEIGHT: i32 = 300;
/// How far one client tick may fall on Paper: about 20 move packets, each allowed 10 blocks times its index.
const MAX_ONE_TICK_FALL: f64 = 180.0;
/// A hit uses up at most one totem, and there are two hands.
const MAX_HAND_TOTEMS: i32 = 2;
const MAX_ONE_TICK_HITS: i32 = MAX_HAND_TOTEMS + 1;
const MAX_PACKETS: i32 = 19;

meteor_client::meteor_enum! {
    pub enum ListMode { Off => "Off", Whitelist => "Whitelist", Blacklist => "Blacklist" }
}
meteor_client::meteor_enum! {
    pub enum DrainMode { Spread => "SPREAD", List => "LIST", Incremental => "INCREMENTAL" }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    Smash,
    ReturnDelay,
}

thread_local! {
    /// The smash drives the server's position: the game's own movement packets stay behind, also those
    /// other modules send in answer to the smash's own.
    static SUPPRESS: Cell<bool> = const { Cell::new(false) };
    /// `meteor$setTag(1338)`: the movement packet on its way out is one of the smash's.
    static OWN: Cell<bool> = const { Cell::new(false) };
}

/// `onMovementSend`.
fn may_leave(packet: &Out) -> bool {
    !SUPPRESS.get() || OWN.get() || !matches!(packet, Out::Move(_))
}

struct Conf {
    auto_switch: Setting<bool>,
    rotate: Setting<bool>,
    swing_hand: Setting<bool>,
    return_pos: Setting<bool>,
    disable_when_blocked: Setting<bool>,
    max_power: Setting<bool>,
    fall_height: Setting<i32>,
    silent_swap: Setting<bool>,
    pierce_roofs: Setting<bool>,
    totem_bypass: Setting<bool>,
    detect_totem: Setting<bool>,
    drain_mode: Setting<DrainMode>,
    drain_heights: Setting<Vec<String>>,
    base_drain_height: Setting<i32>,
    height_increment: Setting<i32>,
    totems_to_pop: Setting<i32>,
    height_step: Setting<f64>,
    players: Setting<bool>,
    entities: Setting<bool>,
    through_walls: Setting<bool>,
    ignore_named: Setting<bool>,
    list_mode: Setting<ListMode>,
    player_list: Setting<String>,
}

struct Smasher {
    s: Conf,
    phase: Phase,
    delay_ticks: i32,
    original_pos: Option<P>,
    last_sent: P,
    target: Option<EntityRef>,
    /// Where the target was last, for one that is gone by the time its smash runs.
    target_at: P,
    target_name: String,
    target_is_player: bool,
    pending: Option<EntityRef>,
    pre_health: f32,
    free_cooldown: i32,
    original_slot: i32,
    mace_slot: i32,
    swap_back_slot: Option<i32>,
    silent_revert_slot: Option<i32>,
    no_mace_warned: bool,
    /// The raw damage of the hit that opened the server's hurt-resistant window.
    trigger_raw: f64,
    /// Falls of a burst are measured from here.
    burst_base_y: f64,
    bypass_burst: bool,
    /// This burst uses the air above a cave's roof.
    burst_roof_pocket: bool,
    packets: i32,
    look: [f32; 2],
    server_corrected: bool,
}

pub fn register() {
    motion::filter_sending(may_leave);
    meteor_client::modules::add(
        Info::new(
            CATEGORY,
            "Smasher",
            "Mace totem-bypass smash triggered by your hit / an attack packet on a specific entity (no auto-TP). (Quzr Addon by Qazr1234)",
        ),
        Smasher::new,
    );
}

/// The falls a column offers: `[0, cave]`, and above a roof `[pocket, pocket_max]`. Nothing between.
#[derive(Clone, Copy)]
struct BurstSpace {
    cave: f64,
    pocket: f64,
    pocket_max: f64,
}

impl BurstSpace {
    fn open(fall: f64) -> Self {
        BurstSpace { cave: fall, pocket: fall, pocket_max: fall }
    }
    fn max_fall(self) -> f64 {
        self.cave.max(self.pocket_max)
    }
    fn has_pocket(self) -> bool {
        self.pocket_max > self.cave + 0.01 && self.pocket > self.cave + 0.01
    }
}

impl Smasher {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let attack = settings.group("Attack");
        let totem = settings.group("Totem Bypass");
        let target = settings.group("Target");
        // unused in Java too
        g.add(double("Move Step", "Max distance per movement packet", 8.0).min(1).max(128).slider(1, 128));
        let auto_switch = g.add(boolean("Auto Switch", "Auto-switch to mace", true));
        let rotate = g.add(boolean("Rotate", "Face target when attacking", true));
        let swing_hand = g.add(boolean("Swing Hand", "Swing hand client-side on attack", false));
        let return_pos = g.add(boolean("Return to Start", "Return to where you were standing when you hit", true));
        let disable_when_blocked = g.add(boolean(
            "Disable When Blocked",
            "Skip the smash if the target is blocking with a recent damage source, invulnerable, or in creative mode (MaceTotemFail guard; prevents pointless death)",
            true,
        ));

        let max_power =
            attack.add(boolean("Max Damage", "Use max safe height (300) when on, set height when off", true));
        let shown = max_power.clone();
        let fall_height = attack.add(
            int("Attack Height", "Fall height (mace damage) used for the attack", 170)
                .min(1)
                .max(MAX_ATTACK_HEIGHT)
                .slider(1, MAX_ATTACK_HEIGHT)
                .visible(move || !shown.get()),
        );
        let silent_swap = attack.add(boolean("Silent Swap", "Swap to mace without sending a slot packet", false));
        let pierce_roofs = attack.add(boolean(
            "Pierce Roofs",
            "Teleport to a verified air pocket above the cave roof. The server validates the destination box, so this works on Paper/Spigot when the landing spot is clear; strict movement checks may reject it and the hit falls back to the cave headroom.",
            true,
        ));

        let totem_bypass = totem.add(boolean(
            "Totem Bypass",
            "Drain totems with multi-height hits, then kill at full height",
            false,
        ));
        let on = || {
            let t = totem_bypass.clone();
            move || t.get()
        };
        let detect_totem = totem.add(
            boolean("Detect Totem", "Only drain if the target is actually holding a totem", true).visible(on()),
        );
        let drain_mode = totem.add(
            DrainMode::setting(
                "Drain Mode",
                "Height shape. Required damage gaps are always enforced; Spread also uses the remaining headroom, List/Incremental treat their heights as minimums",
                DrainMode::Spread,
            )
            .visible(on()),
        );
        let mode = |wanted: DrainMode| {
            let (t, d) = (totem_bypass.clone(), drain_mode.clone());
            move || t.get() && d.get() == wanted
        };
        let drain_heights = totem.add(
            strings("Drain Heights", "Heights used to drain totems before the kill", &["4", "8", "12", "16"])
                .visible(mode(DrainMode::List)),
        );
        let base_drain_height = totem.add(
            int("Base Drain Height", "Minimum starting height for incremental drain attacks", 4)
                .min(1)
                .max(50)
                .slider_max(50)
                .visible(mode(DrainMode::Incremental)),
        );
        let height_increment = totem.add(
            int(
                "Height Increment",
                "Minimum added height per drain attack; raised automatically when armor needs a bigger damage jump",
                4,
            )
            .min(1)
            .max(20)
            .slider_max(20)
            .visible(mode(DrainMode::Incremental)),
        );
        let totems_to_pop = totem.add(
            int(
                "Totems To Pop",
                "Totems to pop before the kill hit. Capped at 2: a living entity has two hands and can only use one death protector per damage hit, so a single-tick burst is at most 2 pops + 1 kill. Values above 2 are lowered on activate.",
                1,
            )
            .min(1)
            .max(198)
            .slider_max(2)
            .visible(on()),
        );
        let height_step = totem.add(
            double(
                "Height Step",
                "Minimum separation between burst heights. The planner raises it automatically when the target's armor needs a bigger raw damage jump",
                1.0,
            )
            .min(0.25)
            .max(2.0)
            .slider(0.25, 2.0)
            .visible(on()),
        );

        let players = target.add(boolean("Players", "Smash players", true));
        let entities = target.add(boolean("Entities", "Smash living entities", false));
        let through_walls = target.add(boolean("Through Walls", "Require line of sight to smash", false));
        let ignore_named = target.add(boolean("Ignore Named", "Ignore entities with custom names", false));
        let list_mode = target.add(ListMode::setting("List Mode", "Whitelist or blacklist", ListMode::Off));
        let shown = list_mode.clone();
        let player_list =
            target.add(string("Player List", "Comma separated", "").visible(move || shown.get() != ListMode::Off));

        Smasher {
            s: Conf {
                auto_switch,
                rotate,
                swing_hand,
                return_pos,
                disable_when_blocked,
                max_power,
                fall_height,
                silent_swap,
                pierce_roofs,
                totem_bypass,
                detect_totem,
                drain_mode,
                drain_heights,
                base_drain_height,
                height_increment,
                totems_to_pop,
                height_step,
                players,
                entities,
                through_walls,
                ignore_named,
                list_mode,
                player_list,
            },
            phase: Phase::Idle,
            delay_ticks: 0,
            original_pos: None,
            last_sent: [0.0; 3],
            target: None,
            target_at: [0.0; 3],
            target_name: String::new(),
            target_is_player: false,
            pending: None,
            pre_health: 0.0,
            free_cooldown: 0,
            original_slot: -1,
            mace_slot: -1,
            swap_back_slot: None,
            silent_revert_slot: None,
            no_mace_warned: false,
            trigger_raw: burst::TRIGGER_RAW_FLOOR,
            burst_base_y: 0.0,
            bypass_burst: false,
            burst_roof_pocket: false,
            packets: 0,
            look: [0.0; 2],
            server_corrected: false,
        }
    }

    // ---- the trigger

    /// `AttackEntityEvent`, and the attack packet any module sends.
    fn hit(&mut self, host: &dyn ClientHost, id: u32) {
        if self.phase != Phase::Idle {
            return;
        }
        let Some(e) = utils::entities(host).into_iter().find(|e| e.id() == id) else { return };
        if !self.hit_check(host, e) {
            return;
        }
        self.trigger_raw = trigger_raw(host);
        self.pending = Some(e);
        self.target_at = e.position(host).unwrap_or_default();
    }

    fn hit_check(&self, host: &dyn ClientHost, e: EntityRef) -> bool {
        if !mobs::is_living(host, e) || player::is_dead(host, e) || utils::me(host) == Some(e) {
            return false;
        }
        if utils::is_player(host, e) {
            if !self.s.players.get()
                || utils::game_mode(host, e) == Some(GameMode::Spectator)
                || utils::is_friend(host, e)
            {
                return false;
            }
            let listed = || {
                let name = e.name(host).unwrap_or_default();
                self.s.player_list.get().split(',').map(str::trim).any(|n| !n.is_empty() && n == name)
            };
            match self.s.list_mode.get() {
                ListMode::Whitelist if !listed() => return false,
                ListMode::Blacklist if listed() => return false,
                _ => {}
            }
        } else if !self.s.entities.get() {
            return false;
        }
        if self.s.ignore_named.get() && matches!(e.custom_name(host), Ok(Some(_))) {
            return false;
        }
        self.s.through_walls.get() || has_line_of_sight(host, e)
    }

    // ---- the smash

    fn run_smash(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let Some(target) = self.target else { return self.reset(host) };
        self.packets = 0;
        SUPPRESS.set(true);
        self.server_corrected = false;
        self.look = game::look();
        if let Some(at) = target.position(host) {
            self.target_at = at;
        }
        if self.s.disable_when_blocked.get() && is_blocked(host, target) {
            m.info(host, "Target is blocking/invulnerable/creative — smash skipped.");
            self.revert_silent_swap();
            self.finish_attack(host);
            return;
        }
        if self.s.rotate.get() {
            self.look = self.look_at(host, target);
        }
        let held = totems(host, target);
        if self.s.totem_bypass.get() && utils::is_player(host, target) && (!self.s.detect_totem.get() || held > 0) {
            self.burst(m, host, target, held);
        } else {
            self.attack_once(host, target, f64::from(self.attack_height()));
            self.reset_fall_nudge();
            self.finish_attack(host);
        }
    }

    fn burst(&mut self, m: &Module, host: &mut dyn ClientHost, target: EntityRef, held: i32) {
        let mut wanted = self.s.totems_to_pop.get().min(MAX_HAND_TOTEMS);
        if self.s.detect_totem.get() {
            wanted = wanted.min(held.max(1));
        }
        let space = self.burst_space(host, self.last_sent[1]);
        let single = |this: &mut Self, host: &mut dyn ClientHost| {
            this.attack_once(host, target, space.max_fall().max(1.0));
            this.finish_attack(host);
        };
        if space.max_fall() < burst::MIN_BONUS_FALL + 1.0 {
            let text = format!(
                "Only {:.1} blocks of headroom here - not enough for a totem burst. Doing a single smash.",
                space.max_fall()
            );
            m.warning(host, &text);
            return single(self, host);
        }
        let profile = self.target_profile(host, target);
        let limits = |max_fall, min_fall| Limits {
            max_fall,
            min_fall,
            min_step: self.s.height_step.get(),
            mode: match self.s.drain_mode.get() {
                DrainMode::Spread => burst::Mode::Spread,
                DrainMode::List => burst::Mode::List,
                DrainMode::Incremental => burst::Mode::Incremental,
            },
            list: self.s.drain_heights.get(),
            base: self.s.base_drain_height.get().into(),
            increment: self.s.height_increment.get().into(),
        };
        // more than the cave has but less than the pocket cannot be flown: both are tried
        let mut plan: Option<Plan> = None;
        let mut use_pocket = false;
        if space.cave >= burst::MIN_BONUS_FALL + 1.0 {
            plan = Some(burst::plan(wanted, MAX_ONE_TICK_HITS, &limits(space.cave, 0.0), &profile));
        }
        if space.has_pocket() {
            let pocket = burst::plan(wanted, MAX_ONE_TICK_HITS, &limits(space.pocket_max, space.pocket), &profile);
            if !pocket.heights.is_empty() && plan.as_ref().is_none_or(|p| burst::better(&pocket, p)) {
                plan = Some(pocket);
                use_pocket = true;
            }
        }
        let Some(plan) = plan.filter(|p| !p.heights.is_empty()) else {
            let text = format!(
                "No totem-bypass plan fits in {:.1} blocks of headroom - doing a single smash.",
                space.max_fall()
            );
            m.warning(host, &text);
            return single(self, host);
        };
        if plan.escalated {
            let heights: Vec<String> = plan.heights.iter().map(|h| format!("{h:.1}")).collect();
            m.info(host, &format!("Raised burst heights to beat target armor: {} blocks.", heights.join(", ")));
        }
        if plan.pops < wanted {
            let text = format!(
                "Only {} of {wanted} totem(s) fit in one tick here; the target may survive at 1 HP. Need more headroom or Pierce Roofs.",
                plan.pops
            );
            m.warning(host, &text);
        } else if !plan.kill {
            let text = format!(
                "Popped {} totem(s), but the kill hit needs more headroom; the target may survive at 1 HP.",
                plan.pops
            );
            m.warning(host, &text);
        }
        self.check_mace_durability(m, host, plan.heights.len() as i32);
        self.bypass_burst = true;
        self.burst_roof_pocket = use_pocket;
        self.burst_base_y = self.last_sent[1];
        let mut sent = 0;
        for &height in &plan.heights {
            if self.packets >= MAX_PACKETS || !self.attack_once(host, target, height) {
                break;
            }
            sent += 1;
        }
        self.bypass_burst = false;
        self.burst_roof_pocket = false;
        if sent < plan.heights.len() {
            let text = format!(
                "Only {sent} of {} burst hits fit in one tick; reduce Height Step or free some headroom.",
                plan.heights.len()
            );
            m.warning(host, &text);
        }
        self.reset_fall_nudge();
        self.revert_silent_swap();
        self.finish_attack(host);
    }

    /// Up, down and the hit, from the player's own column. False: nothing was sent.
    fn attack_once(&mut self, host: &mut dyn ClientHost, target: EntityRef, height: f64) -> bool {
        if height < 1.0 || self.server_corrected || self.packets >= MAX_PACKETS {
            return false;
        }
        let [x, sent_y, z] = self.last_sent;
        let attack_y = if self.bypass_burst { self.burst_base_y } else { sent_y };
        let world_top = f64::from(combat::world_top(host) - 1);
        let requested = (attack_y + height).min(world_top).min(attack_y + MAX_ONE_TICK_FALL);
        if requested <= attack_y + 0.01 {
            return false;
        }
        let ceiling = highest_clear_y(host, x, z, attack_y, world_top);
        let roofed = ceiling < world_top - 0.01;
        // the first clear place over the roof, when it is within this tick's reach
        let pocket = || {
            let above = first_clear_above(host, x, z, ceiling + 0.5, world_top);
            if above <= ceiling + 0.01 || above > attack_y + MAX_ONE_TICK_FALL {
                return None;
            }
            let top = highest_clear_y(host, x, z, above, requested.min(world_top));
            Some(if top <= above + 0.01 { above } else { top })
        };
        let top = if self.bypass_burst {
            if self.burst_roof_pocket {
                match pocket() {
                    Some(top) => top,
                    None => return false,
                }
            } else {
                requested.min(ceiling)
            }
        } else if roofed && self.s.pierce_roofs.get() {
            pocket().unwrap_or(requested.min(ceiling))
        } else {
            requested.min(ceiling)
        };

        let mut fall = top - attack_y;
        let mut land_y = attack_y;
        let target_y = self.target_at[1];
        // little headroom: land lower than the start, where there is air and the target stays in reach
        if !self.bypass_burst && fall < 30.0 {
            let floor = (target_y - 3.0).max(attack_y - 12.0);
            let mut probe = attack_y;
            while probe - 0.5 >= floor {
                let next = probe - 0.5;
                if hitbox_blocked(host, x, next, z) || ((next - target_y).abs() > 6.0 && next < target_y) {
                    break;
                }
                probe = next;
            }
            if probe < land_y {
                land_y = probe;
                fall = top - land_y;
            }
        }
        if self.bypass_burst && (fall - height).abs() > 0.02 {
            return false;
        }
        if fall < 1.5 && !self.bypass_burst {
            self.build_fall_distance_micro(host, x, z, attack_y, target_y);
            self.send_attack(host, target);
            return true;
        }

        // Paper allows a packet 10 blocks times its index in the tick. The one that moves nothing gives the
        // budget back; the turns before it only count the index up.
        let need_up = (fall / 10.0).ceil() as i32;
        let mut reset_index = (self.packets + 1).max(need_up - 1);
        if self.packets == 0 && self.s.rotate.get() {
            reset_index = reset_index.max(2);
        }
        if reset_index + 2 > MAX_PACKETS {
            return false;
        }
        for _ in 0..reset_index - self.packets - 1 {
            self.send_own(None, Some(self.look), false);
        }
        self.send_own(None, None, false);
        self.send_pos([x, top, z], false);
        self.send_pos([x, land_y, z], false);
        self.send_attack(host, target);
        true
    }

    /// A tiny move up clears the server's fall distance.
    fn reset_fall_nudge(&mut self) {
        if !self.server_corrected {
            self.nudge();
        }
    }

    fn nudge(&mut self) {
        let [x, y, z] = self.last_sent;
        self.send_pos([x, y + 0.1, z], false);
    }

    fn send_own(&mut self, pos: Option<P>, look: Option<[f32; 2]>, on_ground: bool) {
        let Some(me) = motion::me() else { return };
        OWN.set(true);
        me.send_move(pos, look, on_ground, false);
        OWN.set(false);
        self.packets += 1;
    }

    /// The server takes one position a tick, so each is followed by the tick's end.
    fn send_pos(&mut self, pos: P, on_ground: bool) {
        self.send_own(Some(pos), None, on_ground);
        game::send_tick_end();
        self.last_sent = pos;
    }

    fn burst_space(&self, host: &dyn ClientHost, attack_y: f64) -> BurstSpace {
        let [x, _, z] = self.last_sent;
        let world_top = f64::from(combat::world_top(host) - 1);
        let requested = (attack_y + MAX_ONE_TICK_FALL).min(world_top);
        if requested <= attack_y + 0.01 {
            return BurstSpace::open(0.0);
        }
        let cave_top = highest_clear_y(host, x, z, attack_y, world_top);
        let cave = (cave_top.min(requested) - attack_y).max(0.0);
        if cave_top >= world_top - 0.01 || !self.s.pierce_roofs.get() {
            return BurstSpace::open(cave);
        }
        let above = first_clear_above(host, x, z, cave_top + 0.5, world_top);
        if above <= cave_top + 0.01 || above > attack_y + MAX_ONE_TICK_FALL {
            return BurstSpace::open(cave);
        }
        let top = highest_clear_y(host, x, z, above, requested).max(above);
        let pocket = (above - attack_y).max(0.0);
        BurstSpace { cave, pocket, pocket_max: pocket.max(top - attack_y) }
    }

    fn target_profile(&self, host: &dyn ClientHost, e: EntityRef) -> Profile {
        use EquipmentSlot::{Chest, Feet, Head, Legs};
        let protection: u32 = [Head, Chest, Legs, Feet]
            .into_iter()
            .map(|s| inv::enchantment_level(mobs::equipment(host, e, s).as_ref(), "minecraft:protection"))
            .sum();
        // the server tells of nobody else's effects
        let resistance = damage::effect(host, e, "minecraft:resistance").map_or(1.0, |a| (1.0 - 0.2 * f64::from(a + 1)).max(0.0));
        Profile {
            health: mobs::health(host, e).unwrap_or(0.0).into(),
            absorption: mobs::absorption(host, e).into(),
            armor: damage::attribute(host, e, "minecraft:armor").floor(),
            toughness: damage::attribute(host, e, "minecraft:armor_toughness"),
            protection: f64::from(protection).min(20.0),
            resistance,
            last_raw: self.trigger_raw.max(burst::TRIGGER_RAW_FLOOR),
        }
    }

    /// No headroom at all: small steps down past the target gather what fall there is.
    fn build_fall_distance_micro(&mut self, host: &dyn ClientHost, x: f64, z: f64, from_y: f64, target_y: f64) {
        const STEP: f64 = 0.5;
        let floor = (target_y - 3.0).max(from_y - 12.0);
        if from_y <= floor {
            return;
        }
        let steps = (((from_y - floor) / STEP).ceil() as i32).min(20);
        let mut y = from_y;
        for _ in 0..steps {
            if self.packets >= 18 {
                break;
            }
            let next = (y - STEP).max(floor);
            if hitbox_blocked(host, x, next, z) || ((next - target_y).abs() > 6.0 && next < target_y) {
                break;
            }
            self.send_pos([x, next, z], false);
            y = next;
            if y <= floor + 1e-6 {
                break;
            }
        }
    }

    fn send_attack(&self, host: &mut dyn ClientHost, target: EntityRef) {
        game::send_attack_packet(host, target.id());
        if self.s.swing_hand.get() {
            game::attack_swing(false, SwingMode::Client);
        }
    }

    fn finish_attack(&mut self, host: &mut dyn ClientHost) {
        if self.original_pos.is_none() {
            return self.reset(host);
        }
        self.delay_ticks = 0;
        self.phase = Phase::ReturnDelay;
    }

    fn return_to_start(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let Some(start) = self.original_pos else { return self.reset(host) };
        let damaged = self.target.is_some_and(|t| {
            player::is_dead(host, t)
                || mobs::health(host, t).unwrap_or(0.0) + mobs::absorption(host, t) < self.pre_health - 0.5
        });
        if !damaged {
            self.free_cooldown = 40;
            if self.s.totem_bypass.get() {
                m.warning(host, "Burst dealt no damage — the server rejected the moves/attacks or the target was invulnerable/out of reach.");
            }
        }
        if !damaged || self.s.return_pos.get() {
            let over = [start[0], start[1] + 0.1, start[2]];
            if self.server_corrected {
                self.send_pos(over, false);
                self.send_pos(start, false);
            } else {
                self.nudge();
                if (0..3).any(|i| (self.last_sent[i] - start[i]).abs() > 0.01) {
                    self.send_pos(over, false);
                    self.send_pos(start, false);
                }
            }
            self.send_pos(over, false);
            self.send_pos(start, true);
            game::set_position(start);
        } else {
            // the server is where the smash ended, and the client goes there too
            game::set_position(self.last_sent);
        }
        self.reset(host);
    }

    fn reset(&mut self, host: &mut dyn ClientHost) {
        self.revert_silent_swap();
        if let Some(from) = self.swap_back_slot.take() {
            swap_mace(host, from, self.original_slot);
        }
        self.phase = Phase::Idle;
        self.delay_ticks = 0;
        self.target = None;
        self.original_pos = None;
        self.original_slot = -1;
        self.mace_slot = -1;
        self.last_sent = [0.0; 3];
        self.packets = 0;
        SUPPRESS.set(false);
        self.server_corrected = false;
    }

    fn revert_silent_swap(&mut self) {
        if let Some(slot) = self.silent_revert_slot.take() {
            game::send_carried(slot as u8);
        }
    }

    fn check_mace_durability(&self, m: &Module, host: &mut dyn ClientHost, hits: i32) {
        if hits < 2 {
            return;
        }
        let slots = [self.mace_slot, inv::selected(host)].into_iter().chain(0..9);
        let mace = slots.filter(|s| *s >= 0).filter_map(|s| inv::stack(host, s)).find(|s| inv::is(host, Some(s), MACE));
        // None: it cannot break
        if let Some(left) = mace.and_then(|s| inv::durability_left(host, &s)).filter(|left| *left < hits) {
            m.error(host, &format!("Mace has {left} durability left but the burst needs ~{hits} hits — it may break! Add Unbreaking via ItemGiver or replace the mace."));
        }
    }

    // ---- the weapon

    fn check_and_swap_weapon(&mut self, m: &Module, host: &mut dyn ClientHost) -> bool {
        self.original_slot = inv::selected(host);
        self.swap_back_slot = None;
        if !self.s.auto_switch.get() {
            return true;
        }
        if combat::is_mace(host, self.original_slot) {
            self.mace_slot = self.original_slot;
            self.no_mace_warned = false;
            return true;
        }
        if let Some(slot) = (0..9).find(|i| combat::is_mace(host, *i)) {
            self.mace_slot = slot;
            self.no_mace_warned = false;
            if self.s.silent_swap.get() {
                // the server alone holds the mace, until the smash is over
                game::send_carried(slot as u8);
                self.silent_revert_slot = Some(self.original_slot);
            } else {
                interact::select_slot(slot as u8);
            }
            return true;
        }
        let Some(from) = (9..=inv::OFFHAND).find(|i| combat::is_mace(host, *i)) else {
            if !self.no_mace_warned {
                m.error(host, "No mace found in inventory, attack cancelled.");
                self.no_mace_warned = true;
            }
            return false;
        };
        swap_mace(host, from, self.original_slot);
        self.mace_slot = self.original_slot;
        self.swap_back_slot = Some(from);
        game::send_carried(self.original_slot as u8);
        self.no_mace_warned = false;
        true
    }

    fn attack_height(&self) -> i32 {
        if self.s.max_power.get() { MAX_ATTACK_HEIGHT } else { self.s.fall_height.get().min(MAX_ATTACK_HEIGHT) }
    }

    fn look_at(&self, host: &dyn ClientHost, e: EntityRef) -> [f32; 2] {
        let (at, eye) = (player::position(host), player::eye(host));
        let (dx, dz) = (self.target_at[0] - at[0], self.target_at[2] - at[2]);
        let dy = e.eye_position(host).map_or(0.0, |t| t[1] - eye[1]);
        let yaw = (-dx).atan2(dz).to_degrees() as f32;
        let pitch = -(dy.atan2((dx * dx + dz * dz).sqrt()).to_degrees() as f32);
        [yaw, pitch]
    }
}

/// The raw damage the player's own hit left behind, rather too much than too little.
fn trigger_raw(host: &dyn ClientHost) -> f64 {
    let fall = game::fall_distance() as f32;
    let base = utils::me(host).map_or(0.0, |me| damage::attribute(host, me, "minecraft:attack_damage"));
    let mut raw = if base <= 0.0 { 6.0 } else { base };
    if inv::is(host, inv::main_hand(host).as_ref(), MACE) {
        raw += burst::mace_bonus(fall.into());
    }
    if fall > 0.0 && !player::on_ground(host) {
        raw *= 1.5;
    }
    burst::TRIGGER_RAW_FLOOR.max(raw + 8.0)
}

/// `Player.hasLineOfSight`.
fn has_line_of_sight(host: &dyn ClientHost, e: EntityRef) -> bool {
    let (from, Some(to)) = (player::eye(host), e.eye_position(host)) else { return false };
    if utils::squared_distance(from, to) > 128.0 * 128.0 {
        return false;
    }
    let hit = host.client_session().client_level().and_then(|l| l.clip(host, from, to, ClipBlock::Collider, ClipFluid::None));
    hit.is_none_or(|h| h.miss)
}

/// `isInvulnerable()` is left out: a client is never told of it.
fn is_blocked(host: &dyn ClientHost, e: EntityRef) -> bool {
    mobs::is_blocking(host, e) && mobs::recently_damaged(e)
        || utils::is_player(host, e) && utils::game_mode(host, e) == Some(GameMode::Creative)
}

/// `handleContainerInput(inventoryMenu, .., SWAP)`, which does nothing while another menu is open.
fn swap_mace(host: &mut dyn ClientHost, slot: i32, hotbar: i32) {
    if !(0..=8).contains(&hotbar) || !inv::is_inventory_menu(host) {
        return;
    }
    if let Some(id) = inv::slot_id(host, slot) {
        inv::quick_swap(host, hotbar as u8, id);
    }
}

fn hitbox_blocked(host: &dyn ClientHost, x: f64, y: f64, z: f64) -> bool {
    let cell = |v: f64| v.floor() as i32;
    (cell(x - 0.3)..=cell(x + 0.3)).any(|bx| {
        (cell(y)..=cell(y + 1.8)).any(|by| (cell(z - 0.3)..=cell(z + 0.3)).any(|bz| !is_air(host, [bx, by, bz])))
    })
}

/// The highest place reached upwards from `from_y` through clear air, `max_y` at most.
fn highest_clear_y(host: &dyn ClientHost, x: f64, z: f64, from_y: f64, max_y: f64) -> f64 {
    let limit = from_y.max(max_y);
    let mut start = from_y;
    if hitbox_blocked(host, x, from_y, z) {
        let mut y = from_y - 0.5;
        while y > 0.0 {
            if !hitbox_blocked(host, x, y, z) {
                start = y;
                break;
            }
            y -= 0.5;
        }
    }
    let mut best = start;
    let mut y = start;
    while y <= limit + 1e-6 {
        let probe = y.min(limit);
        if hitbox_blocked(host, x, probe, z) {
            break;
        }
        best = probe;
        if probe >= limit - 1e-6 {
            break;
        }
        y += 0.5;
    }
    best
}

/// The first clear place from `from_y` up, or 1 below it when there is none.
fn first_clear_above(host: &dyn ClientHost, x: f64, z: f64, from_y: f64, max_y: f64) -> f64 {
    let limit = max_y.min(f64::from(combat::world_top(host) - 1));
    let mut y = from_y;
    while y <= limit + 1e-6 {
        if !hitbox_blocked(host, x, y, z) {
            return y;
        }
        y += 0.5;
    }
    from_y - 1.0
}

impl Behaviour for Smasher {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.s.totems_to_pop.get() > MAX_HAND_TOTEMS {
            self.s.totems_to_pop.set(MAX_HAND_TOTEMS);
            m.info(host, &format!("Totems To Pop lowered to {MAX_HAND_TOTEMS}: only the two hands can hold a totem in one tick."));
        }
    }

    fn on_deactivate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.reset(host);
        self.pending = None;
        self.pre_health = 0.0;
        self.free_cooldown = 0;
    }

    fn attack_entity(&mut self, _m: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        self.hit(host, id);
        false
    }

    fn attack_packet(&mut self, _m: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        self.hit(host, id);
        false
    }

    /// The server put the player elsewhere: no more moves, and the return starts from there.
    fn packet_received(&mut self, _m: &Module, _me: Me, packet: &mut In) -> bool {
        if self.phase != Phase::Idle && matches!(packet, In::Position { .. }) {
            self.server_corrected = true;
        }
        true
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        match self.phase {
            Phase::Idle => {
                if self.free_cooldown > 0 {
                    self.free_cooldown -= 1;
                    return;
                }
                let Some(target) = self.pending.take() else { return };
                if self.check_and_swap_weapon(m, host) {
                    let at = player::position(host);
                    self.original_pos = Some(at);
                    self.last_sent = at;
                    self.pre_health = mobs::health(host, target).unwrap_or(0.0) + mobs::absorption(host, target);
                    self.target = Some(target);
                    self.target_name = utils::entity_name(host, target);
                    self.target_is_player = utils::is_player(host, target);
                    self.phase = Phase::Smash;
                }
            }
            Phase::Smash => self.run_smash(m, host),
            Phase::ReturnDelay => {
                self.delay_ticks += 1;
                if self.delay_ticks >= 3 {
                    self.return_to_start(m, host);
                }
            }
        }
    }

    fn info_string(&self) -> Option<String> {
        Some(match self.target {
            None => "Idle".to_owned(),
            Some(_) if self.target_is_player && self.s.totem_bypass.get() => "Totem Bypass".to_owned(),
            Some(_) => self.target_name.clone(),
        })
    }
}
