//! `SwingSettings`. Since 26.3 a client only tells the server of the swing of an attack or of mining: it swings
//! by itself for what is placed, used or interacted with, so the settings for those have nothing left to do.
use super::GlobalSettings;
use crate::pvp::CATEGORY;
use meteor_client::game;
use meteor_client::module::Info;
use meteor_client::settings::{Setting, boolean};
use std::cell::OnceCell;

meteor_client::meteor_enum! {
    pub enum SwingState { Pre => "Pre", Post => "Post" }
}
meteor_client::meteor_enum! {
    pub enum MiningSwing { Disabled => "Disabled", Start => "Start", End => "End", Double => "Double" }
}
meteor_client::meteor_enum! {
    pub enum SwingHand { MainHand => "MainHand", OffHand => "OffHand", RealHand => "RealHand" }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SwingType {
    Attacking,
}

struct Swing {
    mining: Setting<MiningSwing>,
    attack: Setting<bool>,
    attack_state: Setting<SwingState>,
}

thread_local! {
    static SETTINGS: OnceCell<Swing> = const { OnceCell::new() };
}

pub fn register() {
    meteor_client::modules::add(Info::new(CATEGORY, "swing", "Global swing settings for every blackout module. (BlackOut)"), |settings| {
        let mining = settings.group("Mining");
        let attack_group = settings.group("Attack");
        let mining = mining.add(MiningSwing::setting("mining-swing", "Swings your hand when you mine a block.", MiningSwing::Double));
        let attack = attack_group.add(boolean("attack-swing", "Swings your hand when you attack any entity.", true));
        let on = attack.clone();
        let attack_state = attack_group.add(
            SwingState::setting("attack-state", "Should we swing our hand before or after the action.", SwingState::Post)
                .visible(move || on.get()),
        );
        SETTINGS.with(|s| _ = s.set(Swing { mining, attack, attack_state }));
        GlobalSettings
    });
}

/// `swing(state, type, hand)`.
pub fn swing(before: bool, kind: SwingType) {
    let wanted = SETTINGS.with(|s| {
        s.get().is_some_and(|s| match kind {
            SwingType::Attacking => s.attack.get() && (s.attack_state.get() == SwingState::Pre) == before,
        })
    });
    if wanted {
        game::send_punch();
    }
}

/// `mineSwing(Start)` and `mineSwing(End)`.
pub fn mine_swing(start: bool) {
    let mining = SETTINGS.with(|s| s.get().map(|s| s.mining.get()));
    // as in the addon, `Double` answers to neither
    if mining == Some(if start { MiningSwing::Start } else { MiningSwing::End }) {
        game::send_punch();
    }
}
