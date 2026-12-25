//! What Surround+ and Hole Fill Rewrite share: how often to place, and placing several blocks in a row.
use super::facing::PlaceData;
use super::geometry::B;
use super::module::place_against;
use super::rotate::{RotationType, should_rotate};
use super::rotation::{self, Key};
use super::switching::{Good, SwitchMode, Switched};
use super::ui::SwingSetting;
use meteor_client::settings::{Setting, SettingGroup, double, int};
use meteor_client::{inv, utils::millis};
use mod_api::ClientHost;

meteor_client::meteor_enum! {
    pub enum PlaceDelayMode { Ticks => "Ticks", Seconds => "Seconds" }
}

pub const SWITCH: &str = "Method of switching. Silent is the most reliable but delays crystals on some servers.";

/// `updatePlaces`.
pub struct Pace {
    mode: Setting<PlaceDelayMode>,
    ticks: Setting<i32>,
    seconds: Setting<f64>,
    places: Setting<i32>,
    ticked: i32,
    last: i64,
    left: i32,
}

impl Pace {
    pub fn new(g: &SettingGroup) -> Self {
        let mode = g.add(PlaceDelayMode::setting("place-delay-mode", "What the delay between places is counted in.", PlaceDelayMode::Ticks));
        let is = |m: PlaceDelayMode| {
            let mode = mode.clone();
            move || mode.get() == m
        };
        Pace {
            ticks: g.add(
                int("place-tick-delay", "Tick delay between places.", 1).min(1).slider(0, 20).visible(is(PlaceDelayMode::Ticks)),
            ),
            seconds: g.add(
                double("place-delay", "Delay between places.", 0.1).min(0).slider(0, 1).visible(is(PlaceDelayMode::Seconds)),
            ),
            places: g.add(int("places", "How many blocks to place each time.", 1).min(1).slider(0, 20)),
            mode,
            ticked: 0,
            last: 0,
            left: 0,
        }
    }
    /// Ready at once.
    pub fn restart(&mut self) {
        self.ticked = self.ticks.get();
        self.last = 0;
        self.left = self.places.get();
    }
    pub fn tick(&mut self) {
        self.ticked += 1;
    }
    /// How many blocks may be placed now.
    pub fn update(&mut self) -> i32 {
        let full = self.left >= self.places.get();
        match self.mode.get() {
            PlaceDelayMode::Ticks if full || self.ticked >= self.ticks.get() => {
                self.left = self.places.get();
                self.ticked = 0;
            }
            PlaceDelayMode::Seconds if full || (millis() - self.last) as f64 >= self.seconds.get() * 1000.0 => {
                self.left = self.places.get();
                self.last = millis();
            }
            _ => {}
        }
        self.left
    }
}

/// One round of placing.
pub struct Round {
    pub mode: SwitchMode,
    pub found: Option<inv::Found>,
    pub switched: Switched,
    pub blocks_left: i32,
}

impl Round {
    /// With `Disabled` the addon asks nothing for its number of blocks and crashes: here the held ones count.
    pub fn new(host: &dyn ClientHost, mode: SwitchMode, found: Option<inv::Found>, left: i32, good: Good) -> Self {
        let switched = Switched::new(host, good);
        let held = switched.offhand.filter(|_| mode == SwitchMode::Disabled);
        let count = match (found, held) {
            (Some(f), _) => f.count as i32,
            (None, Some(_)) => i32::MAX,
            (None, None) => 0,
        };
        Round { mode, found, switched, blocks_left: left.min(count) }
    }
    /// Turns to the block to place against, switches, and places; whether it did.
    pub fn place(&mut self, host: &dyn ClientHost, pace: &mut Pace, data: PlaceData, priority: f64, key: Key, swing: &SwingSetting) -> bool {
        if self.blocks_left <= 0 {
            return false;
        }
        let rotates = should_rotate(RotationType::BlockPlace);
        if rotates && !rotation::start_block(host, data.pos, None, priority, RotationType::BlockPlace, key) {
            return false;
        }
        let slot = self.found.map_or(-1, |f| f.slot);
        let Some(offhand) = self.switched.switch(host, self.mode, slot) else { return false };
        place_against(host, offhand, data);
        swing.play(offhand);
        self.blocks_left -= 1;
        pace.left -= 1;
        if rotates {
            rotation::end(key);
        }
        true
    }
}

/// The blocks in the order the player's `measure` gives them.
pub fn sorted(mut all: Vec<B>, measure: impl Fn(B) -> f64) -> Vec<B> {
    all.sort_by(|a, b| measure(*a).total_cmp(&measure(*b)));
    all
}
