//! Looks at the models under the game's camera and light.
//!
//! `cargo run -p dryline-models --example preview -- [options]`
//!
//! - `--only NAME` one kind, `--view close|strategy`, `--quality low|high`, `--owner 0..2`
//! - `--view compare` shows Anchor, Crucible, Kiln and Foundry in all three liveries
//! - `--charge 0..1`, `--paused` and `--built 0..1` set every Crucible; `--view launch`
//!   fires one (use `--charge 1`)
//! - `--fall 0..1` holds a missile from each Crucible that far through its flight
//! - `--screenshot PATH` saves one image and exits
//! - `--sequence DIR [--start N] [--every N] [--frames N]` saves frames at 30 fps and exits;
//!   use with `--view drive|fire|work`
//! - `--vanish N` puts everything out of sight at frame N; use with `--sequence --owner 1`
//! - `--bench` prints frame times with 100 mixed units and exits
//! - `--distance D` moves the camera, `--lift H` raises the point it looks at

mod showroom;

use bevy::camera::{Hdr, PerspectiveProjection};
use bevy::core_pipeline::{prepass::DepthPrepass, tonemapping::Tonemapping};
use bevy::light::CascadeShadowConfigBuilder;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::{
    Msaa,
    screenshot::{Screenshot, save_to_disk},
};
use bevy::time::TimeUpdateStrategy;
use bevy::window::PresentMode;
use dryline_models::{ModelsConfig, ModelsPlugin};
use dryline_view::{MainCamera, Quality, SimEvent};

#[derive(Resource)]
struct Options {
    screenshot: Option<String>,
    sequence: Option<String>,
    start: u32,
    every: u32,
    frames: u32,
    bench: bool,
    view: String,
    only: Option<String>,
}

fn arg(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

fn flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

fn number(name: &str, default: u32) -> u32 {
    arg(name).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn main() {
    let options = Options {
        screenshot: arg("--screenshot"),
        sequence: arg("--sequence"),
        start: number("--start", 150),
        every: number("--every", 4),
        frames: number("--frames", 8),
        bench: flag("--bench"),
        view: arg("--view").unwrap_or_else(|| "close".into()),
        only: arg("--only"),
    };
    let quality = if arg("--quality").as_deref() == Some("low") {
        Quality::Low
    } else {
        Quality::High
    };
    let present_mode = if options.bench {
        PresentMode::AutoNoVsync
    } else {
        PresentMode::AutoVsync
    };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: "../../assets".into(),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Dryline models".into(),
                    resolution: (1600, 900).into(),
                    present_mode,
                    ..default()
                }),
                ..default()
            }),
    );
    if options.sequence.is_some() {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 30.0),
        ));
    }
    app.insert_resource(quality)
        .insert_resource(ModelsConfig {
            reveal_all: true,
            ..default()
        })
        .insert_resource(showroom::sim(
            options.only.as_deref(),
            &options.view,
            options.bench,
            showroom::Stage {
                charge: arg("--charge").and_then(|v| v.parse().ok()).unwrap_or(0.0),
                paused: flag("--paused"),
                owner: arg("--owner").and_then(|v| v.parse().ok()),
                built: arg("--built").and_then(|v| v.parse().ok()),
                fall: arg("--fall").and_then(|v| v.parse().ok()),
            },
        ))
        .insert_resource(showroom::View(options.view.clone()))
        .insert_resource(options)
        .add_message::<SimEvent>()
        .add_plugins(ModelsPlugin)
        .add_systems(Startup, setup)
        .add_systems(Update, (showroom::act, vanish, capture, sequence, bench))
        .run();
}

fn setup(
    mut commands: Commands,
    sim: Res<dryline_view::Sim>,
    options: Res<Options>,
    quality: Res<Quality>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let (mut target, mut distance, pitch) =
        showroom::frame(&sim, &options.view, options.only.is_some(), options.bench);
    if let Some(d) = arg("--distance").and_then(|d| d.parse().ok()) {
        distance = d;
    }
    if let Some(lift) = arg("--lift").and_then(|d| d.parse::<f32>().ok()) {
        target.y += lift;
    }
    let back = Vec3::new(0.0, pitch.sin(), pitch.cos());
    // Light and post-processing copied from the world crate's camera.
    let mut camera = commands.spawn((
        Camera3d::default(),
        MainCamera,
        Projection::Perspective(PerspectiveProjection {
            fov: 0.66,
            ..default()
        }),
        Transform::from_translation(target + back * distance).looking_at(target, Vec3::Y),
        Hdr,
        Msaa::Off,
        DepthPrepass,
        Tonemapping::TonyMcMapface,
        Bloom {
            intensity: 0.16,
            ..Bloom::NATURAL
        },
        bevy::anti_alias::smaa::Smaa::default(),
        EnvironmentMapLight::hemispherical_gradient(
            &mut images,
            Color::linear_rgb(0.17, 0.25, 0.52),
            Color::linear_rgb(0.42, 0.26, 0.24),
            Color::linear_rgb(0.34, 0.17, 0.07),
        )
        .with_intensity(1100.0),
    ));
    // Left out of benchmarks so that the two model sets are compared alone.
    if *quality == Quality::High && !options.bench {
        camera.insert(bevy::pbr::ScreenSpaceAmbientOcclusion::default());
    }
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.82, 0.60),
            illuminance: 13_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            maximum_distance: 80.0,
            ..default()
        }
        .build(),
        // Turned a little from the game's sun so faces toward the camera catch it.
        Transform::IDENTITY.looking_to(-Vec3::new(-0.62, 0.5, 0.55).normalize(), Vec3::Y),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(400.0, 400.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.66, 0.47, 0.30),
            perceptual_roughness: 1.0,
            reflectance: 0.1,
            ..default()
        })),
        Transform::from_xyz(15.0, -0.001, 13.0),
    ));
}

fn vanish(
    mut config: ResMut<ModelsConfig>,
    mut sim: ResMut<dryline_view::Sim>,
    mut frame: Local<u32>,
) {
    *frame += 1;
    if arg("--vanish").and_then(|v| v.parse().ok()) == Some(*frame) {
        config.reveal_all = false;
        // The third player has no eyes on the map.
        sim.local = dryline_sim::PlayerId(2);
    }
}

fn shoot(commands: &mut Commands, path: String) {
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}

fn capture(
    mut commands: Commands,
    time: Res<Time<Real>>,
    options: Res<Options>,
    mut taken: Local<Option<f32>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = &options.screenshot else {
        return;
    };
    let now = time.elapsed_secs();
    match *taken {
        None if now > 4.0 => {
            shoot(&mut commands, path.clone());
            *taken = Some(now);
        }
        // Give the GPU readback and the file write time to finish.
        Some(at) if now > at + 1.5 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

fn sequence(
    mut commands: Commands,
    options: Res<Options>,
    mut frame: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(dir) = &options.sequence else { return };
    // Assets load over the first frames; the manual clock makes the rest repeatable.
    *frame += 1;
    if *frame < 100 {
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let Some(since) = frame.checked_sub(options.start) else {
        return;
    };
    if since % options.every == 0 && since / options.every < options.frames {
        shoot(
            &mut commands,
            format!("{dir}/{:02}.png", since / options.every),
        );
    }
    if since > options.frames * options.every + 40 {
        exit.write(AppExit::Success);
    }
}

fn bench(
    time: Res<Time<Real>>,
    options: Res<Options>,
    entities: Query<(), With<Mesh3d>>,
    mut samples: Local<Vec<f32>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !options.bench || time.elapsed_secs() < 8.0 {
        return;
    }
    samples.push(time.delta_secs() * 1000.0);
    if samples.len() == 900 {
        samples.sort_by(f32::total_cmp);
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        println!(
            "BENCH frames={} mean={mean:.2}ms median={:.2}ms p99={:.2}ms mesh_entities={}",
            samples.len(),
            samples[450],
            samples[891],
            entities.iter().count()
        );
        exit.write(AppExit::Success);
    }
}
