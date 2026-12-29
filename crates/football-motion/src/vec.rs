use std::f32::consts::{PI, TAU};

/// Across (left) and ahead, or world X and Z.
pub type V2 = [f32; 2];
pub type V3 = [f32; 3];

pub fn dot(a: V2, b: V2) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
/// Turns by a heading: +Z becomes the way somebody with that heading faces.
pub fn turn(v: V2, heading: f32) -> V2 {
    let (s, c) = heading.sin_cos();
    [c * v[0] + s * v[1], c * v[1] - s * v[0]]
}
pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn len(a: V3) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
pub fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
