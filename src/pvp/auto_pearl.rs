//! `AutoPearl` (BlackOut).
use super::CATEGORY;
use super::blackout::geometry::{below, center, containing, pitch_to, yaw_angle, yaw_to};
use super::blackout::module::{block_items, one_of, send_move, toggle, use_block, use_item};
use super::blackout::rotate::{RotationType, should_rotate};
use super::blackout::switching::{SwitchMode, hand, with_item, with_item_in};
use super::blackout::ui::SwingSetting;
use super::blackout::{managers, rotation};
use meteor_client::module::{Behaviour, Frame, Info, Module};
use meteor_client::settings::{Setting, Settings, boolean, int};
use meteor_client::{inv, player};
use mod_api::{ClientHost, ItemStack};

const PEARL: &str = "minecraft:ender_pearl";
const PRIORITY: f64 = 6.0;
const LOOK: rotation::Key = "Auto Pearl look";
const PLACING: rotation::Key = "Auto Pearl placing";

meteor_client::meteor_enum! {
    pub enum PearlSwitch { Normal => "Normal", Silent => "Silent", PickSilent => "PickSilent", InvSwitch => "InvSwitch" }
}

impl PearlSwitch {
    /// `Normal` only looks whether the item is in the hotbar: it never switches.
    fn mode(self) -> SwitchMode {
        match self {
            PearlSwitch::Normal => SwitchMode::Disabled,
            PearlSwitch::Silent => SwitchMode::Silent,
            PearlSwitch::PickSilent => SwitchMode::PickSilent,
            PearlSwitch::InvSwitch => SwitchMode::InvSwitch,
        }
    }
    fn has(self, host: &dyn ClientHost, good: &dyn Fn(Option<&ItemStack>) -> bool) -> bool {
        match self {
            PearlSwitch::Normal | PearlSwitch::Silent => inv::find_in_hotbar(host, good).found(),
            _ => inv::find(host, good).found(),
        }
    }
}

struct AutoPearl {
    cc_bypass: Setting<bool>,
    cc_switch: Setting<PearlSwitch>,
    switch: Setting<PearlSwitch>,
    pitch: Setting<i32>,
    instant: Setting<bool>,
    swing: SwingSetting,
    placed: bool,
}

pub fn register() {
    meteor_client::modules::add(
        Info::new(CATEGORY, "auto-pearl", "Easily clip inside walls with pearls. (BlackOut by OLEPOSSU and KassuK)"),
        AutoPearl::new,
    );
}

impl AutoPearl {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoPearl {
            cc_bypass: g.add(boolean("cc-bypass", "Does funny stuff to bypass cc's anti delay.", false)),
            cc_switch: g.add(PearlSwitch::setting(
                "cc-switch-mode",
                "Which method of switching should be used for cc items.",
                PearlSwitch::Silent,
            )),
            switch: g.add(PearlSwitch::setting("switch-mode", "Which method of switching should be used.", PearlSwitch::Silent)),
            pitch: g.add(int("pitch", "How deep down to look.", 85).range(-90, 90).slider(0, 90)),
            instant: g.add(boolean("instant-rotation", "Instantly rotates.", false)),
            swing: SwingSetting::new(
                &settings.group("Render"),
                ["swing", "Renders swing animation when throwing an ender pearl.", "swing-hand"],
            ),
            placed: false,
        }
    }

    /// The block at the feet that comes before the pearl.
    fn cc(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let items = block_items(host, None);
        let is_block = one_of(&items);
        let mode = self.cc_switch.get();
        if !mode.has(host, &is_block) {
            toggle(m, host, "cc blocks not found");
            return;
        }
        let feet = containing(player::position(host));
        let under = below(feet);
        let rotates = should_rotate(RotationType::BlockPlace);
        let instant = self.instant.get();
        if !instant && rotates && !rotation::start_block(host, under, None, PRIORITY, RotationType::BlockPlace, PLACING) {
            return;
        }
        if instant {
            let eye = player::eye(host);
            let to = center(feet);
            send_move(None, Some([yaw_to(eye, to) as f32, pitch_to(eye, to) as f32]));
        }
        // the off hand comes first here
        let held = if is_block(inv::off_hand(host).as_ref()) {
            Some(true)
        } else {
            is_block(managers::stack(host).as_ref()).then_some(false)
        };
        self.placed = with_item_in(host, held, mode.mode(), &is_block, |_| true, |host, offhand| {
            use_block(host, offhand, center(under), [0, 1, 0], under);
            if !instant && rotates {
                rotation::end(PLACING);
            }
        });
    }
}

impl Behaviour for AutoPearl {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.placed = false;
    }

    fn frame(&mut self, m: &Module, host: &mut dyn ClientHost, _frame: Frame) {
        let Some(pearl) = inv::key(host, PEARL) else { return };
        let is_pearl = move |s: Option<&ItemStack>| s.is_some_and(|s| s.item() == pearl);
        if !self.switch.get().has(host, &is_pearl) {
            return;
        }
        if self.cc_bypass.get() && !self.placed {
            self.cc(m, host);
            if !self.placed {
                return;
            }
        }
        let at = player::position(host);
        let middle = [at[0].floor() + 0.5, 0.0, at[2].floor() + 0.5];
        let yaw = (yaw_to(at, middle) + 0.5).floor() + 180.0;
        let pitch = f64::from(self.pitch.get());
        let instant = self.instant.get();
        if !instant && !rotation::start_angle(yaw, pitch, PRIORITY, RotationType::Use, LOOK) {
            let [last_yaw, last_pitch] = rotation::last().map(f64::from);
            if !(yaw_angle(last_yaw, yaw) < 0.1 && pitch - last_pitch < 0.1) {
                return;
            }
        }
        if instant {
            send_move(None, Some([yaw as f32, pitch as f32]));
        }
        let held = hand(host, &is_pearl);
        let swing = &self.swing;
        let thrown = if held.is_none() && self.switch.get() == PearlSwitch::Normal {
            false
        } else {
            with_item(host, self.switch.get().mode(), &is_pearl, |_| true, |_, offhand| {
                use_item(offhand);
                rotation::end(LOOK);
                swing.play(offhand);
            })
        };
        if thrown {
            toggle(m, host, "success");
        }
    }
}
