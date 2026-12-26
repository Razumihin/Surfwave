//! Offshore spectrum -> waves at the reef -> solved breaking slices -> board.
//!
//! World axes: +X shoreward, +Z along the reef toward the pass, Y up, still water at 0.
pub mod body;
pub mod body_mesh;
pub mod layer;
pub mod patch;
pub mod reef;
pub mod rng;
pub mod spectrum;
pub mod surfer;
pub mod surf;

pub const G: f64 = 9.81;

pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
