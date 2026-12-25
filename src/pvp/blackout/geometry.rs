//! `OLEPOSSUtils`, `RotationUtils` and what `AABB`, `BlockPos` and `Vec3` do for the modules.
use meteor_client::motion;

pub type P = [f64; 3];
pub type B = [i32; 3];
/// An `AABB`: its least and its greatest corner.
pub type Bb = [P; 2];

pub const UP: B = [0, 1, 0];
pub const DOWN: B = [0, -1, 0];
/// `Direction.Plane.HORIZONTAL`: north, east, south, west.
pub const PLANE: [B; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];

pub fn offset(p: B, by: B) -> B {
    std::array::from_fn(|i| p[i] + by[i])
}
pub fn below(p: B) -> B {
    offset(p, DOWN)
}
pub fn above(p: B) -> B {
    offset(p, UP)
}
pub fn opposite(face: B) -> B {
    face.map(|c| -c)
}
/// `BlockPos.containing`.
pub fn containing(p: P) -> B {
    p.map(|c| c.floor() as i32)
}
/// `new Vec3(x, y, z)` of a block's corner.
pub fn corner(p: B) -> P {
    p.map(f64::from)
}
pub fn center(p: B) -> P {
    p.map(|c| f64::from(c) + 0.5)
}
/// The middle of the block's lower face.
pub fn bottom(p: B) -> P {
    let [x, y, z] = corner(p);
    [x + 0.5, y, z + 0.5]
}
pub fn add(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] + b[i])
}
pub fn sub(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] - b[i])
}
/// `getPos`: the block of feet that may be a little below its floor.
pub fn standing(p: P) -> B {
    [p[0].floor() as i32, (p[1] + 0.5).floor() as i32, p[2].floor() as i32]
}
pub fn distance(a: P, b: P) -> f64 {
    sub(a, b).iter().map(|c| c * c).sum::<f64>().sqrt()
}

/// The box of `width` by `height` blocks from a block's corner.
pub fn block_box(p: B, height: f64) -> Bb {
    let [x, y, z] = corner(p);
    [[x, y, z], [x + 1.0, y + height, z + 1.0]]
}
pub fn shift([lo, hi]: Bb, by: P) -> Bb {
    [add(lo, by), add(hi, by)]
}
/// `expandTowards`.
pub fn expand_towards([lo, hi]: Bb, by: P) -> Bb {
    [std::array::from_fn(|i| lo[i] + by[i].min(0.0)), std::array::from_fn(|i| hi[i] + by[i].max(0.0))]
}
pub fn intersects(a: Bb, b: Bb) -> bool {
    (0..3).all(|i| a[0][i] < b[1][i] && a[1][i] > b[0][i])
}
pub fn contains([lo, hi]: Bb, p: P) -> bool {
    (0..3).all(|i| p[i] >= lo[i] && p[i] < hi[i])
}
/// `getMiddle`.
pub fn middle([lo, hi]: Bb) -> P {
    std::array::from_fn(|i| (lo[i] + hi[i]) / 2.0)
}
pub fn feet([lo, hi]: Bb) -> P {
    [(lo[0] + hi[0]) / 2.0, lo[1], (lo[2] + hi[2]) / 2.0]
}
/// `getCrystalBox(BlockPos)`, of the block the crystal stands in.
pub fn crystal_box(p: B) -> Bb {
    crystal_box_at(bottom(p))
}
/// `getCrystalBox(Vec3)`.
pub fn crystal_box_at([x, y, z]: P) -> Bb {
    [[x - 1.0, y, z - 1.0], [x + 1.0, y + 2.0, z + 1.0]]
}
pub fn closest(p: P, m: P, width: f64, height: f64) -> P {
    let half = width / 2.0;
    [
        p[0].max(m[0] - half).min(m[0] + half),
        p[1].max(m[1]).min(m[1] + height),
        p[2].max(m[2] - half).min(m[2] + half),
    ]
}
/// Whether a face of the block is on the player's side.
pub fn strict_dir(eye: P, feet: P, p: B, dir: B) -> bool {
    let [x, y, z] = corner(p);
    match dir {
        [0, -1, 0] => eye[1] <= y + 0.5,
        [0, 1, 0] => eye[1] >= y + 0.5,
        [0, 0, -1] => feet[2] < z,
        [0, 0, 1] => feet[2] >= z + 1.0,
        [-1, 0, 0] => feet[0] < x,
        _ => feet[0] >= x + 1.0,
    }
}

/// `Mth.wrapDegrees`.
pub fn wrap(degrees: f64) -> f64 {
    let d = degrees % 360.0;
    if d >= 180.0 {
        d - 360.0
    } else if d < -180.0 {
        d + 360.0
    } else {
        d
    }
}
pub fn next_yaw(current: f64, target: f64, step: f64) -> f32 {
    let i = yaw_angle(current, target);
    if step >= i.abs() { (current + i) as f32 } else { (current + if i < 0.0 { -step } else { step }) as f32 }
}
/// The way round from `current` to `target`.
pub fn yaw_angle(current: f64, target: f64) -> f64 {
    let (c, t) = (wrap(current) + 180.0, wrap(target) + 180.0);
    if c > t {
        if t + 360.0 - c < (c - t).abs() { 360.0 - c + t } else { t - c }
    } else if 360.0 - t + c < (c - t).abs() {
        -(360.0 - t + c)
    } else {
        t - c
    }
}
pub fn next_pitch(current: f64, target: f64, step: f64) -> f32 {
    let i = target - current;
    (if i.abs() <= step { target } else if i >= 0.0 { current + step } else { current - step }) as f32
}
/// `getYaw`, on from the player's own.
pub fn yaw_to(start: P, target: P) -> f64 {
    let yaw = motion::body().map_or(0.0, |b| b.yaw);
    let to = (target[2] - start[2]).atan2(target[0] - start[0]).to_degrees() as f32;
    f64::from(yaw + wrap(f64::from(to - 90.0 - yaw)) as f32)
}
pub fn pitch_to(start: P, target: P) -> f64 {
    let pitch = motion::body().map_or(0.0, |b| b.pitch);
    let d = sub(target, start);
    let to = -d[1].atan2((d[0] * d[0] + d[2] * d[2]).sqrt()).to_degrees() as f32;
    f64::from(pitch + wrap(f64::from(to - pitch)) as f32)
}
pub fn rad_angle(a: [f64; 2], b: [f64; 2]) -> f64 {
    let mut p = a[0] * b[0] + a[1] * b[1];
    p /= (a[0] * a[0] + a[1] * a[1]).sqrt();
    p /= (b[0] * b[0] + b[1] * b[1]).sqrt();
    p.acos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_goes_the_short_way() {
        assert_eq!(yaw_angle(170.0, -170.0), 20.0);
        assert_eq!(yaw_angle(-170.0, 170.0), -20.0);
        assert_eq!(yaw_angle(0.0, 90.0), 90.0);
        assert_eq!(next_yaw(0.0, 170.0, 90.0), 90.0);
        assert_eq!(next_yaw(0.0, -170.0, 90.0), -90.0);
        assert_eq!(next_yaw(170.0, -170.0, 90.0), 190.0);
    }

    #[test]
    fn pitch_stops_at_the_target() {
        assert_eq!(next_pitch(0.0, 90.0, 45.0), 45.0);
        assert_eq!(next_pitch(60.0, 90.0, 45.0), 90.0);
        assert_eq!(next_pitch(0.0, -10.0, 45.0), -10.0);
    }

    #[test]
    fn crystal_boxes_agree() {
        assert_eq!(crystal_box([2, 3, 4]), [[1.5, 3.0, 3.5], [3.5, 5.0, 5.5]]);
    }
}
