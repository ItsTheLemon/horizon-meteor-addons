//! `Hole` and `HoleUtils`.
use super::geometry::{B, P, below, corner, offset};
use super::world::collidable;
use mod_api::ClientHost;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleType {
    Single,
    DoubleX,
    DoubleZ,
    Quad,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub pos: B,
    pub kind: HoleType,
    pub positions: Vec<B>,
    pub middle: P,
}

impl Hole {
    fn new(pos: B, kind: HoleType) -> Self {
        let cells: &[B] = match kind {
            HoleType::Single => &[[0, 0, 0]],
            HoleType::DoubleX => &[[0, 0, 0], [1, 0, 0]],
            HoleType::DoubleZ => &[[0, 0, 0], [0, 0, 1]],
            HoleType::Quad => &[[0, 0, 0], [1, 0, 0], [0, 0, 1], [1, 0, 1]],
        };
        let half = |wide: bool| if wide { 1.0 } else { 0.5 };
        let [x, y, z] = corner(pos);
        let wide = [matches!(kind, HoleType::DoubleX | HoleType::Quad), matches!(kind, HoleType::DoubleZ | HoleType::Quad)];
        Hole {
            pos,
            kind,
            positions: cells.iter().map(|c| offset(pos, *c)).collect(),
            middle: [x + half(wide[0]), y, z + half(wide[1])],
        }
    }
}

/// Which holes to look for.
#[derive(Clone, Copy)]
pub struct Search {
    pub single: bool,
    pub double: bool,
    pub quad: bool,
    pub depth: i32,
    pub floor: bool,
}

/// `getHole(pos)`.
pub const ANY: Search = Search { single: true, double: true, quad: true, depth: 3, floor: true };

/// The hole whose north-west block is `pos`; `None` for `HoleType.NotHole`.
pub fn hole(host: &dyn ClientHost, pos: B, s: Search) -> Option<Hole> {
    let wall = |x: i32, z: i32| collidable(host, offset(pos, [x, 0, z]));
    let open = |x: i32, z: i32| {
        let at = offset(pos, [x, 0, z]);
        (!s.floor || collidable(host, below(at))) && (0..s.depth).all(|i| !collidable(host, offset(at, [0, i, 0])))
    };
    if !open(0, 0) || !wall(-1, 0) || !wall(0, -1) {
        return None;
    }
    let x = open(1, 0) && wall(1, -1) && wall(2, 0);
    let z = open(0, 1) && wall(-1, 1) && wall(0, 2);
    if s.single && !x && !z && wall(1, 0) && wall(0, 1) {
        return Some(Hole::new(pos, HoleType::Single));
    }
    if s.quad && x && z && open(1, 1) && wall(2, 1) && wall(1, 2) {
        return Some(Hole::new(pos, HoleType::Quad));
    }
    if !s.double {
        return None;
    }
    if x && !z && wall(0, 1) && wall(1, 1) {
        return Some(Hole::new(pos, HoleType::DoubleX));
    }
    (z && !x && wall(1, 0) && wall(1, 1)).then(|| Hole::new(pos, HoleType::DoubleZ))
}

/// `inHole(Player)`, of the block the player stands in.
pub fn in_hole(host: &dyn ClientHost, pos: B) -> bool {
    let at = |x: i32, z: i32| hole(host, offset(pos, [x, 0, z]), Search { depth: 1, ..ANY }).map(|h| h.kind);
    at(0, 0).is_some()
        || at(-1, 0).is_some_and(|k| matches!(k, HoleType::DoubleX | HoleType::Quad))
        || at(0, -1).is_some_and(|k| matches!(k, HoleType::DoubleZ | HoleType::Quad))
        || at(-1, -1) == Some(HoleType::Quad)
}
