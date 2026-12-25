//! `macekill.InvHelper` (Quzr Addon).
use super::{MACE, TOTEM, combat::is_mace};
use meteor_client::{interact, inv};
use mod_api::ClientHost;
use std::cell::Cell;

thread_local! {
    /// Where in the inventory the mace came from, when it had to be moved to the hotbar.
    static MACE_FROM: Cell<Option<i32>> = const { Cell::new(None) };
}

/// `setSelectedSlot` and its packet.
pub fn select(slot: i32) {
    interact::select_slot(slot as u8);
}

/// Holds a mace if there is one: the slot held before.
pub fn switch_to_mace(host: &mut dyn ClientHost) -> i32 {
    let current = inv::selected(host);
    MACE_FROM.set(None);
    if is_mace(host, current) {
        return current;
    }
    if let Some(slot) = (0..9).find(|i| is_mace(host, *i)) {
        select(slot);
        return current;
    }
    let mace = inv::find_item(host, &[MACE]);
    if mace.found() {
        inv::move_(host, mace.slot, current);
        MACE_FROM.set(Some(mace.slot));
    }
    current
}

pub fn switch_back(host: &mut dyn ClientHost, slot: i32) {
    match MACE_FROM.take() {
        Some(from) => inv::move_(host, slot, from),
        None => select(slot),
    }
}

pub fn find_totem_slot(host: &dyn ClientHost) -> Option<i32> {
    (0..9).find(|i| inv::is(host, inv::stack(host, *i).as_ref(), TOTEM))
}

pub fn ensure_totem(host: &dyn ClientHost) {
    if inv::is(host, inv::main_hand(host).as_ref(), TOTEM) {
        return;
    }
    if let Some(slot) = find_totem_slot(host) {
        select(slot);
    }
}
