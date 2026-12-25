//! `PacketGuard` (Quzr Addon): the server takes one position between two tick ends, and kicks for a second one
//! ("Invalid move player packet received"). Each position any module or the game sends gets a tick end before it.
use meteor_client::{game, motion};
use motion::{Move, Out};
use std::cell::Cell;

const LIMIT: f64 = 3.0e7;

thread_local! {
    static LOGGED: Cell<u32> = const { Cell::new(0) };
}

pub fn register() {
    motion::filter_sending(guard);
}

fn guard(packet: &Out) -> bool {
    let Out::Move(p) = packet else { return true };
    if !is_valid(p) {
        if LOGGED.replace(LOGGED.get() + 1) < 5 {
            eprintln!("[meteor_addons] Blocked an invalid move packet (position {:?}, look {:?})", p.pos, p.rot);
        }
        return false;
    }
    if p.pos.is_some() {
        game::send_tick_end();
    }
    true
}

fn is_valid(p: &Move) -> bool {
    p.pos.is_none_or(|p| p.iter().all(|c| c.is_finite() && c.abs() <= LIMIT))
        && p.rot.is_none_or(|r| r.iter().all(|a| a.is_finite()))
}
