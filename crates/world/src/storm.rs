//! The visible Dryline: what the passes need each frame, and its lightning.

mod mood;
mod pass;

use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use dryline_sim::Event;
use dryline_view::{MainCamera, Quality, Sim, SimEvent};

use crate::knowledge::Knowledge;
use crate::noise::hash;
use crate::sky::SUN;
pub use mood::Mood;
pub use pass::{DrawStorm, pass as fullscreen_pass};

/// What the storm's lightning does; previews still or hold it.
#[derive(Resource, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Lightning {
    #[default]
    Storm,
    Off,
    /// One strike at full strength where the camera looks.
    Held,
}

/// Crest height per unit of radius.
const HEIGHT: f32 = 0.56;
const FLASHES: usize = 8;
const LIGHTS: usize = 3;

pub struct StormPlugin;

impl Plugin for StormPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(pass::StormPassPlugin)
            .init_resource::<Flashes>()
            .init_resource::<Lightning>()
            .init_resource::<Mood>()
            .add_systems(Startup, spawn_lights)
            .add_systems(
                Update,
                (flash, update, mood::apply.in_set(Daylight))
                    .chain()
                    .after(crate::scene::rebuild)
                    .after(crate::knowledge::survey),
            );
    }
}

/// The system that lights the day, after all that dims it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Daylight;

/// The frame's numbers for `storm_common.wesl`, carried on the camera.
#[derive(Component, Clone, Copy, ShaderType, ExtractComponent, Debug, Default)]
#[extract_app(RenderApp)]
pub struct StormFx {
    center: Vec2,
    heading: Vec2,
    sun: Vec4,
    view: Vec4,
    map_size: Vec2,
    radius: f32,
    height: f32,
    intensity: f32,
    time: f32,
    residue: f32,
    steps: u32,
    flashes: [Vec4; FLASHES],
}

impl StormFx {
    /// Whether there is anything for the passes to draw.
    fn active(&self) -> bool {
        self.intensity > 0.0 || self.residue > 0.0
    }
}

#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct StormTextures {
    pub noise: Handle<Image>,
    pub data: Handle<Image>,
}

/// The dust noise, made once.
#[derive(Resource)]
pub struct StormNoise(pub Handle<Image>);

#[derive(Component)]
struct FlashLight(usize);

#[derive(Clone, Copy)]
struct Flash {
    at: Vec3,
    age: f32,
    strength: f32,
}

#[derive(Resource, Default)]
pub struct Flashes {
    live: Vec<Flash>,
    wait: f32,
    count: i32,
}

fn spawn_lights(mut commands: Commands) {
    for i in 0..LIGHTS {
        commands.spawn((
            FlashLight(i),
            PointLight { color: Color::srgb(0.6, 0.85, 1.0), intensity: 0.0, ..default() },
            Transform::default(),
        ));
    }
}

/// A double pulse that dies quickly.
fn envelope(age: f32) -> f32 {
    let pulse = |start: f32| if age < start { 0.0 } else { (-(age - start) * 9.0).exp() };
    pulse(0.0) + pulse(0.13) * 0.7
}

pub(crate) fn height(radius: f32, intensity: f32) -> f32 {
    // The wall climbs out of the ground as the storm builds.
    radius * HEIGHT * (0.45 + 0.55 * (intensity / 0.8).min(1.0))
}

fn flash(
    sim: Res<Sim>,
    time: Res<Time>,
    mut events: MessageReader<SimEvent>,
    mut flashes: ResMut<Flashes>,
    mode: Res<Lightning>,
    camera: Query<&Transform, (With<MainCamera>, Without<FlashLight>)>,
    mut lights: Query<(&FlashLight, &mut PointLight, &mut Transform)>,
) {
    let dt = time.delta_secs();
    let flashes = flashes.as_mut();
    flashes.live.retain_mut(|f| {
        f.age += dt;
        f.age < 0.6
    });
    let radius = sim.world.storm.map_or(10.0, |s| s.radius);
    for SimEvent(event) in events.read() {
        if let Event::Lightning { at } = *event {
            let ground = sim.ground(at);
            flashes.live.push(Flash { at: ground + Vec3::Y * radius * 0.2, age: 0.0, strength: 1.0 });
        }
    }
    if let Some(storm) = sim.world.storm {
        flashes.wait -= dt;
        if flashes.wait <= 0.0 && storm.intensity > 0.15 {
            flashes.count += 1;
            let r = |k| hash(flashes.count, k, 5);
            flashes.wait = 0.05 + r(0) * 0.32;
            // Mostly behind the leading face, where the player looks into it.
            let mut angle = storm.velocity.y.atan2(storm.velocity.x) + (r(1) - 0.5) * 3.4;
            let mut far = radius * (0.62 + 0.45 * r(2));
            let centre = Vec2::new(storm.center.x, storm.center.y);
            // A player inside the storm sees it strike around what they look at.
            let looked = camera.single().ok().map(|c| focus(c).1.xz()).filter(|p| p.distance(centre) < radius);
            if let Some(looked) = looked.filter(|_| r(5) < 0.65) {
                let near = looked + Vec2::new(r(6) - 0.5, r(7) - 0.5) * Vec2::new(36.0, 26.0) - centre;
                (angle, far) = (near.to_angle(), near.length().min(radius));
            }
            let at = Vec3::new(
                centre.x + angle.cos() * far,
                height(radius, storm.intensity) * (0.18 + 0.5 * r(3) * r(3)),
                centre.y + angle.sin() * far,
            );
            flashes.live.push(Flash { at, age: 0.0, strength: 0.55 + 0.45 * r(4) });
        }
    }
    if *mode != Lightning::Storm {
        flashes.live.clear();
    }
    if let (Lightning::Held, Some(storm), Ok(camera)) = (*mode, sim.world.storm, camera.single()) {
        let at = focus(camera).1 + Vec3::new(-6.0, height(storm.radius, storm.intensity) * 0.25, -4.0);
        flashes.live.push(Flash { at, age: 0.0, strength: 1.0 });
    }
    // Newest first: they are the brightest.
    flashes.live.sort_by(|a, b| a.age.total_cmp(&b.age));
    flashes.live.truncate(FLASHES);
    for (slot, mut light, mut transform) in &mut lights {
        let flash = flashes.live.get(slot.0);
        light.intensity = flash.map_or(0.0, |f| 4_000.0 * radius * radius * f.strength * envelope(f.age));
        light.range = radius * 2.0;
        if let Some(f) = flash {
            // Never so low that it burns a white spot into the ground.
            transform.translation = f.at.with_y(f.at.y.max(radius * 0.25));
        }
    }
}

/// 0 at `from`, 1 at `to`, either way round.
fn ramp(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The distance to the point of the playfield in the middle of the screen, and the point.
fn focus(camera: &Transform) -> (f32, Vec3) {
    let forward = *camera.forward();
    let reach = if forward.y < -0.05 { ((camera.translation.y - 1.0) / -forward.y).clamp(5.0, 200.0) } else { 40.0 };
    (reach, camera.translation + forward * reach)
}

fn update(
    mut commands: Commands,
    sim: Res<Sim>,
    time: Res<Time>,
    quality: Res<Quality>,
    flashes: Res<Flashes>,
    knowledge: Option<Res<Knowledge>>,
    noise: Res<StormNoise>,
    mut mood: ResMut<Mood>,
    mut last_heading: Local<Vec2>,
    mut cameras: Query<(Entity, &Transform, Option<&mut StormFx>, Option<&StormTextures>), With<MainCamera>>,
) {
    let Some(knowledge) = knowledge else { return };
    for (entity, camera, fx, textures) in &mut cameras {
        let eye = camera.translation;
        let (reach, focus) = focus(camera);

        let mut next = StormFx {
            sun: SUN.normalize().extend(0.0),
            map_size: Vec2::new(sim.world.map.width as f32, sim.world.map.height as f32),
            time: time.elapsed_secs_wrapped(),
            residue: knowledge.residue,
            steps: match *quality {
                Quality::High => 80,
                Quality::Medium => 48,
                Quality::Low => 30,
            },
            view: Vec4::new(reach, 0.0, 0.0, 0.0),
            // Never divide by nothing while only the dust of a past storm remains.
            radius: 1.0,
            // Which still lies along its path.
            heading: if *last_heading == Vec2::ZERO { Vec2::X } else { *last_heading },
            ..default()
        };
        let mut near = 0.0;
        if let Some(storm) = sim.world.storm.filter(|s| s.intensity > 0.0) {
            let step = storm.velocity * ((sim.alpha - 1.0) * dryline_sim::TICK_SECONDS);
            let centre = Vec2::new(storm.center.x + step.x, storm.center.y + step.y);
            let radius = storm.radius;
            let height = height(radius, storm.intensity);
            let from_focus = focus.xz().distance(centre);
            let strength = ramp(0.0, 0.7, storm.intensity);
            // Only once the looked-at point is under the overhang or deeper.
            let inside = ramp(radius * 1.08, radius * 0.86, from_focus);
            let engulfed = ramp(radius * 1.45, radius * 1.15, eye.xz().distance(centre))
                * ramp(height * 1.2, height * 0.9, eye.y);
            // A camera far above the playfield sees the storm whole.
            let close = ramp(90.0, 55.0, reach);
            near = ramp(radius + 32.0, radius * 0.8, from_focus).powf(0.6) * strength;
            next = StormFx {
                center: centre,
                heading: {
                    *last_heading = Vec2::new(storm.velocity.x, storm.velocity.y).normalize_or(Vec2::X);
                    *last_heading
                },
                radius,
                height,
                intensity: storm.intensity,
                view: Vec4::new(reach, inside.max(engulfed) * close, inside * strength * close, near),
                flashes: std::array::from_fn(|i| {
                    flashes.live.get(i).map_or(Vec4::ZERO, |f| f.at.extend(f.strength * envelope(f.age)))
                }),
                ..next
            };
        }
        // Jumping across the map must not flick the daylight.
        mood.0 += (near - mood.0) * (1.0 - (-time.delta_secs() * 2.5).exp());
        match fx {
            Some(mut fx) => *fx = next,
            None => {
                commands.entity(entity).insert(next);
            }
        }
        // A new match brings a new knowledge texture.
        if textures.is_none_or(|t| t.data != knowledge.image) {
            commands.entity(entity).insert(StormTextures { noise: noise.0.clone(), data: knowledge.image.clone() });
        }
    }
}
