//! `BOInvUtils`: switching with bare click packets, which this side's inventory does not follow.
use super::managers;
use meteor_client::game;
use std::cell::Cell;

const PICKUP: i32 = 0;
const SWAP: i32 = 2;
/// `Inventory.INVENTORY_SIZE`.
const SIZE: i32 = 36;

thread_local! {
    static PICKED: Cell<i32> = const { Cell::new(-1) };
    static SWAPPED: Cell<Option<[i32; 2]>> = const { Cell::new(None) };
}

pub fn pick_switch(slot: i32) -> bool {
    if slot >= 0 {
        PICKED.set(slot);
        game::send_click(slot as i16, 0, PICKUP, slot as i16);
    }
    slot >= 0
}
pub fn pick_swap_back() {
    let slot = PICKED.replace(-1);
    if slot >= 0 {
        game::send_click(slot as i16, 0, PICKUP, slot as i16);
    }
}
pub fn inv_switch(slot: i32) -> bool {
    if slot >= 0 {
        let held = managers::slot();
        game::send_click((SIZE + held) as i16, slot as i8, SWAP, slot as i16);
        game::sync_carried();
        SWAPPED.set(Some([slot, held]));
    }
    slot >= 0
}
pub fn swap_back() {
    if let Some([slot, held]) = SWAPPED.get() {
        game::send_click((SIZE + held) as i16, slot as i8, SWAP, slot as i16);
        game::sync_carried();
    }
}
