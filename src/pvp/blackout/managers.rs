//! `HoldingManager` and `OnGroundManager`: what the server was last told.
use meteor_client::motion::{self, Out};
use meteor_client::inv;
use mod_api::{ClientHost, ItemStack};
use std::cell::Cell;

thread_local! {
    static SLOT: Cell<i32> = const { Cell::new(0) };
    static ON_GROUND: Cell<bool> = const { Cell::new(false) };
}

pub fn register() {
    motion::filter_sending(|packet| {
        match packet {
            Out::Carried { slot } if (0..=8).contains(slot) => SLOT.set(*slot),
            Out::Move(m) => ON_GROUND.set(m.on_ground),
            _ => {}
        }
        true
    });
}

/// `HOLDING.slot`: the hotbar slot the server has as held.
pub fn slot() -> i32 {
    SLOT.get()
}
pub fn stack(host: &dyn ClientHost) -> Option<ItemStack> {
    inv::stack(host, SLOT.get())
}
pub fn is_holding(host: &dyn ClientHost, items: &[&str]) -> bool {
    let stack = stack(host);
    items.iter().any(|i| inv::is(host, stack.as_ref(), i))
}
pub fn on_ground() -> bool {
    ON_GROUND.get()
}
