//! Bridge between the simulation and the Bevy crates that present it.

pub mod missile;
pub mod online;

use bevy::prelude::*;
use dryline_sim::{Command, Difficulty, EntityId, Faction, PlayerId, Rules, TICK_HZ, V2};

use online::Table;

/// The running match.
#[derive(Resource)]
pub struct Sim {
    pub world: dryline_sim::World,
    pub local: PlayerId,
    /// Progress from the previous tick to the current one, 0..1.
    pub alpha: f32,
}

impl Sim {
    /// Bevy position of a map point, resting on the ground.
    pub fn ground(&self, p: V2) -> Vec3 {
        Vec3::new(p.x, self.world.map.elevation(p), p.y)
    }

    /// Smoothed Bevy position of an entity for this frame.
    pub fn smooth_pos(&self, e: &dryline_sim::Entity) -> Vec3 {
        self.ground(e.prev_pos + (e.pos - e.prev_pos) * self.alpha)
    }
}

/// Orders from the local player, consumed on the next tick.
#[derive(Resource, Default)]
pub struct Orders(pub Vec<Command>);

/// Units and structures the local player has selected.
#[derive(Resource, Default)]
pub struct Selection(pub Vec<EntityId>);

/// Links a rendered entity to its simulation counterpart.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimEntity(pub EntityId);

/// Simulation event, forwarded to effects, audio and the HUD.
#[derive(Message, Clone, Copy, Debug)]
pub struct SimEvent(pub dryline_sim::Event);

/// Parameters of the current match, also what the start screen is set to.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Setup {
    pub seed: u64,
    pub human: Faction,
    pub ai: Faction,
    pub difficulty: Difficulty,
    /// Whether Crucibles and their Small Suns are allowed.
    pub small_sun: bool,
    /// Our place in a match against another player; `None` against the computer.
    pub seat: Option<PlayerId>,
}

impl Setup {
    pub fn world(&self) -> dryline_sim::World {
        let rules = Rules { difficulty: self.difficulty, small_sun: self.small_sun };
        match self.seat {
            None => dryline_sim::World::skirmish_by(rules, self.seed, self.human, self.ai),
            Some(PlayerId(0)) => dryline_sim::World::duel(rules, self.seed, [self.human, self.ai]),
            Some(_) => dryline_sim::World::duel(rules, self.seed, [self.ai, self.human]),
        }
    }

    pub fn local(&self) -> PlayerId {
        self.seat.unwrap_or(PlayerId(0))
    }
}

/// Sent after `Sim::world` has been replaced. Entity ids start again at 1, so
/// anything that caches terrain or entities by id must rebuild.
#[derive(Message, Clone, Copy, Debug)]
pub struct MatchStarted(pub Setup);

pub struct ViewPlugin {
    pub seed: u64,
    pub human: Faction,
    pub ai: Faction,
}

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        let setup = Setup { seed: self.seed, human: self.human, ai: self.ai, difficulty: Difficulty::default(), small_sun: true, seat: None };
        app.insert_resource(Time::<Fixed>::from_hz(TICK_HZ as f64))
            .insert_resource(Sim {
                world: setup.world(),
                local: PlayerId(0),
                alpha: 0.0,
            })
            .insert_resource(setup)
            .init_resource::<Orders>()
            .init_resource::<Selection>()
            .init_resource::<Quality>()
            .init_resource::<Hold>()
            .insert_non_send(Table::default())
            .add_message::<SimEvent>()
            .add_message::<MatchStarted>()
            .add_systems(FixedUpdate, tick)
            // After the ticks of this frame: an older value would pull units back and forth.
            .add_systems(RunFixedMainLoop, (update_alpha, speak).in_set(RunFixedMainLoopSystems::AfterFixedMainLoop))
            .add_systems(PreUpdate, hear)
            .add_systems(Last, farewell);
    }
}

/// How long the last words need to leave this computer.
const FAREWELL: std::time::Duration = std::time::Duration::from_millis(600);

/// While set, the match stands still although time runs on: the scene behind the menu.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct Hold(pub bool);

fn tick(
    hold: Res<Hold>,
    mut sim: ResMut<Sim>,
    mut orders: ResMut<Orders>,
    mut out: MessageWriter<SimEvent>,
    mut table: NonSendMut<Table>,
) {
    if hold.0 {
        return;
    }
    let orders = std::mem::take(&mut orders.0);
    if let Some(online) = &mut table.0 {
        online.play(&mut sim.world, orders);
    } else {
        let local = sim.local;
        let commands: Vec<_> = orders.into_iter().map(|c| (local, c)).collect();
        sim.world.step(&commands);
    }
    out.write_batch(sim.world.drain_events().into_iter().map(SimEvent));
}

fn update_alpha(hold: Res<Hold>, time: Res<Time<Fixed>>, table: NonSend<Table>, mut sim: ResMut<Sim>) {
    if !hold.0 {
        // Without a new tick there is nowhere to move on to.
        let stalled = table.0.as_ref().is_some_and(|o| o.stalled());
        sim.alpha = if stalled { 1.0 } else { time.overstep_fraction() };
    }
}

fn hear(time: Res<Time<Real>>, mut table: NonSendMut<Table>) {
    if let Some(online) = &mut table.0 {
        online.hear(time.elapsed_secs_f64());
    }
}

/// Quitting the game says goodbye first, or the other player waits for us in vain.
fn farewell(mut exit: MessageReader<AppExit>, mut table: NonSendMut<Table>) {
    if exit.read().next().is_some() && table.0.take().is_some() && cfg!(not(target_arch = "wasm32")) {
        std::thread::sleep(FAREWELL);
    }
}

fn speak(time: Res<Time<Real>>, mut table: NonSendMut<Table>) {
    if let Some(online) = &mut table.0 {
        online.speak(time.elapsed_secs_f64());
    }
}

/// Marks the single 3D game camera. The HUD crate spawns and moves it, the
/// world crate adds sky, fog and post-processing when it appears.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct MainCamera;

/// Rendering budget, chosen at startup.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quality {
    Low,
    Medium,
    High,
}

impl Default for Quality {
    fn default() -> Self {
        if cfg!(target_arch = "wasm32") { Self::Medium } else { Self::High }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    use super::*;

    /// What the player sees is the match at `tick + alpha`. If that moment does
    /// not advance evenly, everything on screen jerks.
    #[test]
    fn shown_time_advances_evenly_every_frame() {
        for fps in [48.0, 60.0, 144.0, 240.0] {
            let frame = 1.0 / fps;
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, ViewPlugin { seed: 7, human: Faction::Meridian, ai: Faction::Cinder }))
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(frame)));
            let mut shown = Vec::new();
            for _ in 0..200 {
                app.update();
                let sim = app.world().resource::<Sim>();
                shown.push(sim.world.tick as f64 + sim.alpha as f64);
            }
            let expected = frame * TICK_HZ as f64;
            for pair in shown[5..].windows(2) {
                let step = pair[1] - pair[0];
                assert!((step - expected).abs() < 0.01, "{fps} fps: step {step:.3} ticks, expected {expected:.3}");
            }
        }
    }
}
