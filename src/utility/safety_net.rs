//! `SafetyNet` (Numby Hack, based on Tanuki).
use super::CATEGORY;
use meteor_client::module::{Behaviour, Info, Module};
use meteor_client::renderer::{Renderer3D, ShapeMode, with_alpha};
use meteor_client::settings::{ListOf, Setting, SettingColor, Settings, boolean, color, double, int, list};
use meteor_client::{game, interact, inv, keys, motion, place, player};
use mod_api::{ClientHost, HostBlockStates, ItemStack, SubmitCustomGeometryEvent};

meteor_client::meteor_enum! {
    pub enum PlaceMode { SafetyNet => "SafetyNet", AirPlace => "AirPlace" }
}
meteor_client::meteor_enum! {
    pub enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist" }
}

/// Ticks a placed block is drawn for.
const SHOWN: i32 = 8;

struct SafetyNet {
    mode: Setting<PlaceMode>,
    level: Setting<i32>,
    window: Setting<i32>,
    slowdown: Setting<f64>,
    auto_switch: Setting<bool>,
    swing: Setting<bool>,
    rotate: Setting<bool>,
    blocks: Setting<Vec<String>>,
    filter: Setting<ListMode>,
    shape: Setting<ShapeMode>,
    side: Setting<SettingColor>,
    line: Setting<SettingColor>,
    placed: Vec<([i32; 3], i32)>,
    was_sneaking: bool,
    sneaking_y: f64,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(CATEGORY, "safety-net", "Places a block under you at a set Y level. (Numby Hack by cqb13, based on Tanuki)"),
        SafetyNet::new,
    );
}

impl SafetyNet {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        let green = SettingColor::new(146, 188, 98);
        SafetyNet {
            mode: g.add(PlaceMode::setting("safetynet", "Which safety mode to use.", PlaceMode::SafetyNet)),
            level: g.add(int("safetynet level", "The Y level of the safety net.", 1).range(1, 255).slider(1, 255)),
            window: g.add(int("safetynet-window", "The activation window +Y from Y level lock.", 10).range(1, 32).slider(1, 32)),
            slowdown: g.add(
                double("y-slowdown-multiplier", "Y velocity slowdown multiplier.", 0.7).range(0.1, 0.99).slider(0.1, 0.99),
            ),
            auto_switch: g.add(boolean("auto-switch", "Automatically swaps to a block before placing.", true)),
            swing: g.add(boolean("swing", "Renders your client-side swing.", false)),
            rotate: g.add(boolean("rotate", "Rotates towards the blocks being placed.", true)),
            blocks: g.add(list(ListOf::Block, "blocks", "Selected blocks.", &[])),
            filter: g.add(ListMode::setting("blocks-filter", "How to use the block list setting", ListMode::Blacklist)),
            shape: r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side: r.add(color("side-color", "The side color of the target block rendering.", green.with_alpha(75))),
            line: r.add(color("line-color", "The line color of the target block rendering.", green)),
            placed: Vec::new(),
            was_sneaking: false,
            sneaking_y: 0.0,
        }
    }

    fn valid(&self, host: &dyn ClientHost, stack: Option<&ItemStack>, pos: [i32; 3]) -> bool {
        let Some(block) = stack.and_then(|s| host.item_block(s.item())) else { return false };
        let id = block.id(host).to_string();
        if self.blocks.with(|b| b.contains(&id)) == (self.filter.get() == ListMode::Blacklist) {
            return false;
        }
        // a shulker box without its block entity is a full block
        let full = id.ends_with("shulker_box")
            || host.block_state_default(block).is_some_and(|s| interact::collision_boxes(host, s) == [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]);
        let falls = matches!(id.as_str(), "minecraft:sand" | "minecraft:red_sand" | "minecraft:gravel" | "minecraft:dragon_egg")
            || id.ends_with("_concrete_powder")
            || id.ends_with("anvil");
        full && (!falls || !free(host, pos))
    }
}

/// `FallingBlock.isFree`: what falls into this block.
fn free(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let at = player::block_id(host, pos);
    let state = host.client_session().client_level().and_then(|l| l.block_state(host, pos));
    motion::is_air(&at)
        || matches!(at.as_str(), "minecraft:fire" | "minecraft:soul_fire" | "minecraft:water" | "minecraft:lava")
        || state.is_some_and(|s| host.block_states().replaceable(s).unwrap_or(false))
}

impl Behaviour for SafetyNet {
    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.was_sneaking = motion::me().is_some_and(|me| me.key_held(keys::SHIFT));
        if self.was_sneaking {
            self.sneaking_y = player::position(host)[1];
        }
        self.placed.clear();
    }
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.placed.clear();
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.placed.iter_mut().for_each(|p| p.1 -= 1);
        self.placed.retain(|p| p.1 > 0);
        let Some(me) = motion::me() else { return };
        let body = me.body();
        let (at, mut v) = (body.pos, body.velocity);
        // Above the window the addon goes on with the last block, 0 0 0 at first: a place packet for it every tick, and
        // the jump key lifts the player wherever they are. Here there is nothing to do then.
        let pos = match self.mode.get() {
            PlaceMode::AirPlace => [at[0] + v[0], at[1] + v[1] - 0.5, at[2] + v[2]].map(|c| c.floor() as i32),
            PlaceMode::SafetyNet => {
                if at[1] >= f64::from(self.level.get() + self.window.get()) - 1.0 {
                    return;
                }
                let feet = body.block_pos();
                if !motion::is_air(&player::block_id(host, [feet[0], feet[1] - 1, feet[2]])) {
                    m.info(host, "Safetynet landed on block | disabling");
                    m.queue_toggle();
                    return;
                }
                v[1] *= self.slowdown.get();
                game::set_velocity(v);
                [(at[0] + v[0]).floor() as i32, self.level.get(), (at[2] + v[2]).floor() as i32]
            }
        };
        let item = inv::find_in_hotbar(host, &|s| self.valid(host, s, pos));
        if !item.found() || item.hand(host).is_none() && !self.auto_switch.get() {
            return;
        }
        let (shift, jump) = (me.key_held(keys::SHIFT), me.key_held(keys::JUMP));
        // Move down if shifting
        if shift && !jump {
            if self.sneaking_y - at[1] < 0.1 {
                self.was_sneaking = false;
                return;
            }
        } else {
            self.was_sneaking = false;
        }
        if !self.was_sneaking {
            self.sneaking_y = at[1];
        }
        if jump && !shift {
            game::set_velocity([0.0, f64::from(0.42_f32), 0.0]);
        }
        let rotate = self.rotate.get().then_some(50);
        if place::place_at(host, pos, item, rotate, self.swing.get(), true, true) {
            self.placed.push((pos, SHOWN));
            // Move player down so they are on top of the placed block ready to jump again
            if jump && !shift && !body.on_ground && !motion::is_air(&player::block_id(host, pos)) {
                game::set_velocity([0.0, f64::from(-0.28_f32), 0.0]);
            }
        }
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        let faded = |c: SettingColor, ticks: i32| with_alpha(c, (f64::from(c.a) * f64::from(ticks) / f64::from(SHOWN)) as i32);
        for &(pos, ticks) in &self.placed {
            r.block(pos, faded(self.side.get(), ticks), faded(self.line.get(), ticks), self.shape.get(), 0);
        }
        r.flush(&mut *event.draw);
    }
}
