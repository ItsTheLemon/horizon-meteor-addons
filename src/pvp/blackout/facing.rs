//! `FacingSettings`: which face of which block to place against.
use super::geometry::{B, distance, offset, opposite, strict_dir};
use super::{GlobalSettings, range, world};
use crate::pvp::CATEGORY;
use meteor_client::module::Info;
use meteor_client::player::{self, DIRECTIONS};
use meteor_client::settings::{Setting, boolean};
use mod_api::ClientHost;
use std::cell::OnceCell;

meteor_client::meteor_enum! {
    pub enum MaxHeight { Old => "Old", New => "New", Disabled => "Disabled" }
}

#[derive(Clone)]
struct Facing {
    strict_dir: Setting<bool>,
    unblocked: Setting<bool>,
    air_place: Setting<bool>,
    max_height: Setting<MaxHeight>,
}

/// A valid `PlaceData`: the block to click and its face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaceData {
    pub pos: B,
    pub dir: B,
}

thread_local! {
    static SETTINGS: OnceCell<Facing> = const { OnceCell::new() };
}

pub fn register() {
    meteor_client::modules::add(Info::new(CATEGORY, "facing", "Global facing settings for every blackout module. (BlackOut)"), |settings| {
        let g = settings.default_group();
        SETTINGS.with(|s| {
            _ = s.set(Facing {
                strict_dir: g.add(boolean("strict-direction", "Doesn't place on faces which aren't in your direction.", false)),
                unblocked: g.add(boolean("unblocked", "Doesn't place on faces that have block on them.", false)),
                air_place: g.add(boolean("air-place", "Allows placing blocks in air.", false)),
                max_height: g.add(MaxHeight::setting(
                    "max-height",
                    "Doesn't place on top sides of blocks at max height. Old: 1.12, New: 1.17+",
                    MaxHeight::New,
                )),
            });
        });
        GlobalSettings
    });
}

fn settings() -> Facing {
    SETTINGS.with(|s| s.get().expect("registered").clone())
}

impl Facing {
    fn too_high(&self, pos: B) -> bool {
        pos[1]
            >= match self.max_height.get() {
                MaxHeight::Old => 255,
                MaxHeight::New => 319,
                MaxHeight::Disabled => 1000,
            }
    }
}

/// The nearest neighbour that `good` (its position, and the way to it) takes.
fn nearest(host: &dyn ClientHost, pos: B, ignore_containers: bool, good: impl Fn(B, B) -> bool) -> Option<PlaceData> {
    let s = settings();
    if s.air_place.get() {
        return Some(PlaceData { pos, dir: [0, 1, 0] });
    }
    let (eye, feet) = (player::eye(host), player::position(host));
    let mut best = None;
    let mut near = -1.0;
    for dir in DIRECTIONS {
        let at = offset(pos, dir);
        if s.too_high(at)
            || ignore_containers && world::has_block_entity(host, at)
            || !good(at, dir)
            || s.strict_dir.get() && !strict_dir(eye, feet, at, opposite(dir))
        {
            continue;
        }
        let dist = range::place_range_to(host, at, None);
        if dist >= 0.0 && (near < 0.0 || dist < near) {
            best = Some(PlaceData { pos: at, dir: opposite(dir) });
            near = dist;
        }
    }
    best
}

/// `getPlaceDataOR`: against a block that is there or that `other` takes.
pub fn place_data_or(host: &dyn ClientHost, pos: B, other: impl Fn(B) -> bool) -> Option<PlaceData> {
    nearest(host, pos, true, |at, _| world::solid(host, at) || other(at))
}
/// `getPlaceDataAND`: against a block that is there and that `good` (the way to it, its position) takes.
pub fn place_data_and(host: &dyn ClientHost, pos: B, good: impl Fn(B, B) -> bool) -> Option<PlaceData> {
    nearest(host, pos, true, |at, dir| world::solid(host, at) && good(dir, at))
}
pub fn place_data(host: &dyn ClientHost, pos: B) -> Option<PlaceData> {
    place_data_in(host, pos, true)
}
/// `getPlaceData(pos, ignoreContainers)`.
pub fn place_data_in(host: &dyn ClientHost, pos: B, ignore_containers: bool) -> Option<PlaceData> {
    nearest(host, pos, ignore_containers, |at, _| world::solid(host, at))
}

/// `getPlaceOnDirection`: the face of the block itself.
pub fn place_on_direction(host: &dyn ClientHost, pos: B) -> Option<B> {
    let s = settings();
    let (eye, feet) = (player::eye(host), player::position(host));
    let mut best = None;
    let mut near = -1.0;
    for dir in DIRECTIONS {
        let at = offset(pos, dir);
        if s.too_high(at)
            || s.unblocked.get() && !world::is_air(host, at)
            || s.strict_dir.get() && !strict_dir(eye, feet, pos, dir)
        {
            continue;
        }
        // from the block's corner, not its middle, as in the addon
        let dist = distance(eye, std::array::from_fn(|i| f64::from(pos[i]) + f64::from(dir[i]) / 2.0));
        if near < 0.0 || dist < near {
            best = Some(dir);
            near = dist;
        }
    }
    best
}
