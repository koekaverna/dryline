//! Dryline simulation: pure, deterministic game rules with no engine types.

mod ai;
pub mod api;
mod behaviour;
mod combat;
mod command;
mod digest;
mod economy;
mod exact;
mod fog;
mod grid;
pub mod map;
mod mind;
mod movement;
mod nav;
mod production;
mod rng;
mod shelter;
pub mod stats;
mod storm;
pub mod sun;
pub mod wire;
mod world;

#[cfg(test)]
mod tests;

pub use api::*;
pub use map::Map;
pub use stats::{GLEANER_CAPACITY, stats};
pub use storm::Radar;
pub use world::World;
