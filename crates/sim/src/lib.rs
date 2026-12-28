//! Dryline simulation: pure, deterministic game rules with no engine types.

mod ai;
pub mod api;
mod behaviour;
mod combat;
mod command;
mod economy;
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
mod world;

#[cfg(test)]
mod tests;

pub use api::*;
pub use map::Map;
pub use stats::{GLEANER_CAPACITY, stats};
pub use world::World;
