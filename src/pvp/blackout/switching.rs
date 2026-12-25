//! The ways the modules bring an item to the hand and put the old one back.
use super::{inventory, managers};
use meteor_client::inv;
use mod_api::{ClientHost, ItemStack};

meteor_client::meteor_enum! {
    pub enum SwitchMode {
        Disabled => "Disabled", Normal => "Normal", Silent => "Silent", PickSilent => "PickSilent", InvSwitch => "InvSwitch"
    }
}

pub type Good<'a> = &'a dyn Fn(Option<&ItemStack>) -> bool;

impl SwitchMode {
    pub fn find(self, host: &dyn ClientHost, good: Good) -> Option<inv::Found> {
        match self {
            SwitchMode::Disabled => None,
            SwitchMode::Normal | SwitchMode::Silent => Some(inv::find_in_hotbar(host, good)),
            SwitchMode::PickSilent | SwitchMode::InvSwitch => Some(inv::find(host, good)),
        }
        .filter(|f| f.found())
    }
    pub fn to(self, host: &dyn ClientHost, slot: i32) -> bool {
        match self {
            SwitchMode::Disabled => false,
            SwitchMode::Normal | SwitchMode::Silent => {
                inv::swap(host, slot, true);
                true
            }
            SwitchMode::PickSilent => inventory::pick_switch(slot),
            SwitchMode::InvSwitch => inventory::inv_switch(slot),
        }
    }
    pub fn back(self, host: &dyn ClientHost) {
        match self {
            SwitchMode::Disabled | SwitchMode::Normal => {}
            SwitchMode::Silent => _ = inv::swap_back(host),
            SwitchMode::PickSilent => inventory::pick_swap_back(),
            SwitchMode::InvSwitch => inventory::swap_back(),
        }
    }
}

/// `getHand`: whether the hand that has the item is the off hand; `None` when neither has it.
pub fn hand(host: &dyn ClientHost, good: Good) -> Option<bool> {
    if good(managers::stack(host).as_ref()) {
        Some(false)
    } else {
        good(inv::off_hand(host).as_ref()).then_some(true)
    }
}

/// Finds the item, waits until `ready` (the rotation), switches, does `act` with the hand that has it (true
/// for the off hand) and switches back. False if it did not come to `act`.
pub fn with_item(
    host: &mut dyn ClientHost,
    mode: SwitchMode,
    good: Good,
    ready: impl FnOnce(&dyn ClientHost) -> bool,
    act: impl FnOnce(&mut dyn ClientHost, bool),
) -> bool {
    let held = hand(host, good);
    with_item_in(host, held, mode, good, ready, act)
}

/// [`with_item`] for a module that looks at the hands in its own way.
pub fn with_item_in(
    host: &mut dyn ClientHost,
    held: Option<bool>,
    mode: SwitchMode,
    good: Good,
    ready: impl FnOnce(&dyn ClientHost) -> bool,
    act: impl FnOnce(&mut dyn ClientHost, bool),
) -> bool {
    let found = if held.is_some() { None } else { mode.find(host, good) };
    if held.is_none() && found.is_none() || !ready(host) {
        return false;
    }
    if found.is_some_and(|f| !mode.to(host, f.slot)) {
        return false;
    }
    act(host, held.unwrap_or(false));
    if held.is_none() {
        mode.back(host);
    }
    true
}

/// The switching of a module that does several things with one item in a row.
#[derive(Clone, Copy, Default)]
pub struct Switched {
    pub offhand: Option<bool>,
    pub done: bool,
}

impl Switched {
    pub fn new(host: &dyn ClientHost, good: Good) -> Self {
        Switched { offhand: hand(host, good), done: false }
    }
    /// Switches unless a hand has the item already: the hand to use.
    pub fn switch(&mut self, host: &dyn ClientHost, mode: SwitchMode, slot: i32) -> Option<bool> {
        if self.offhand.is_none() && !self.done {
            self.done = mode.to(host, slot);
        }
        self.offhand.or(self.done.then_some(false))
    }
    pub fn back(self, host: &dyn ClientHost, mode: SwitchMode) {
        if self.done && self.offhand.is_none() {
            mode.back(host);
        }
    }
}
