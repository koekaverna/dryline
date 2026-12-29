//! Takes the pictures on the build cards: every machine and structure in every livery,
//! with the game's own materials, on a transparent background.
//!
//! `cargo run -p dryline-models --example portraits -- DIR`, then
//! `python tools/blender/ui/portraits.py DIR` crops them into `assets/ui/cards`.

// Shared with the preview, which uses the rest.
#[allow(dead_code)]
mod showroom;

use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::{Hdr, ImageRenderTarget, RenderTarget};
use bevy::core_pipeline::{prepass::DepthPrepass, tonemapping::Tonemapping};
use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::{
    Msaa,
    screenshot::{Screenshot, ScreenshotCaptured},
};
use bevy::time::TimeUpdateStrategy;
use bevy::winit::WinitPlugin;
use dryline_models::{ModelsConfig, ModelsPlugin, model_name};
use dryline_sim::{Kind, StructureKind, UnitKind};
use dryline_view::{MainCamera, MatchStarted, Quality, Setup, Sim, SimEvent};

const SIZE: u32 = 1400;
/// Frames to load everything, and between two pictures.
const WARM_UP: u32 = 220;
const PER_PICTURE: u32 = 40;
const LIVERIES: [&str; 3] = ["meridian", "cinder", "windward"];

#[derive(Resource)]
struct Session {
    dir: String,
    canvas: Handle<Image>,
    frame: u32,
}

fn pictures() -> Vec<(Kind, u8)> {
    use StructureKind::*;
    let kinds = [Anchor, Vane, Kiln, Foundry, Spire, Lance, Crucible].map(Kind::Structure);
    let units = [
        UnitKind::Gleaner,
        UnitKind::Jackal,
        UnitKind::Mastiff,
        UnitKind::Heron,
    ]
    .map(Kind::Unit);
    let all = kinds.into_iter().chain(units);
    all.flat_map(|k| (0..3).map(move |o| (k, o))).collect()
}

fn stage(kind: Kind, owner: u8) -> Sim {
    let stage = showroom::Stage {
        // The missile stands ready.
        charge: if kind == Kind::Structure(StructureKind::Crucible) {
            1.0
        } else {
            0.0
        },
        owner: Some(owner),
        ..default()
    };
    showroom::sim(Some(model_name(kind)), "close", false, stage)
}

fn main() {
    let dir = std::env::args().nth(1).expect("a folder for the pictures");
    let (kind, owner) = pictures()[0];
    App::new()
        .add_plugins((
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: "../../assets".into(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>(),
            ScheduleRunnerPlugin::run_loop(std::time::Duration::from_millis(8)),
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 30.0),
        ))
        .insert_resource(Quality::High)
        .insert_resource(ModelsConfig {
            reveal_all: true,
            ..default()
        })
        .insert_resource(stage(kind, owner))
        .insert_resource(Session {
            dir,
            canvas: default(),
            frame: 0,
        })
        .add_message::<SimEvent>()
        .add_plugins(ModelsPlugin)
        .add_systems(Startup, setup)
        .add_systems(Update, shoot)
        .run();
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, mut session: ResMut<Session>) {
    let canvas = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    session.canvas = images.add(canvas);
    let target = ImageRenderTarget {
        handle: session.canvas.clone(),
        scale_factor: 1.0,
    };
    let light = EnvironmentMapLight::hemispherical_gradient(
        &mut images,
        Color::linear_rgb(0.20, 0.27, 0.50),
        Color::linear_rgb(0.40, 0.28, 0.27),
        Color::linear_rgb(0.40, 0.21, 0.09),
    )
    .with_intensity(1700.0);
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(target),
        MainCamera,
        Projection::Perspective(PerspectiveProjection {
            fov: 0.36,
            ..default()
        }),
        Transform::default(),
        Hdr,
        Msaa::Off,
        DepthPrepass,
        Tonemapping::TonyMcMapface,
        bevy::pbr::ScreenSpaceAmbientOcclusion::default(),
        light,
    ));
    let mut light = |from: Vec3, color: Color, illuminance: f32, shadows: bool| {
        commands.spawn((
            DirectionalLight {
                color,
                illuminance,
                shadow_maps_enabled: shadows,
                ..default()
            },
            CascadeShadowConfigBuilder {
                maximum_distance: 60.0,
                ..default()
            }
            .build(),
            Transform::IDENTITY.looking_to(-from.normalize(), Vec3::Y),
        ));
    };
    // The late sun from the upper left, and a cool rim from behind.
    light(
        Vec3::new(-0.75, 0.75, 0.75),
        Color::srgb(1.0, 0.84, 0.62),
        15_000.0,
        true,
    );
    light(
        Vec3::new(0.8, 0.55, -0.9),
        Color::srgb(0.62, 0.70, 1.0),
        9_000.0,
        false,
    );
}

fn shoot(
    mut commands: Commands,
    mut session: ResMut<Session>,
    mut sim: ResMut<Sim>,
    mut started: MessageWriter<MatchStarted>,
    mut camera: Single<&mut Transform, With<MainCamera>>,
    mut exit: MessageWriter<AppExit>,
) {
    session.frame += 1;
    let e = &sim.world.entities[0];
    let (target, distance, _) = showroom::frame(&sim, "close", true, false);
    let turn: f32 = if matches!(e.kind, Kind::Unit(_)) {
        0.05
    } else {
        0.55
    };
    let pitch: f32 = 0.46;
    let back = Vec3::new(
        turn.sin() * pitch.cos(),
        pitch.sin(),
        turn.cos() * pitch.cos(),
    );
    // Far enough for the tallest parts; the script crops.
    **camera = Transform::from_translation(target + back * distance * 2.7).looking_at(target, Vec3::Y);
    let Some(since) = session.frame.checked_sub(WARM_UP) else {
        // Loading happens in real time.
        std::thread::sleep(std::time::Duration::from_millis(20));
        return;
    };
    let list = pictures();
    let (index, step) = ((since / PER_PICTURE) as usize, since % PER_PICTURE);
    if let Some(&(kind, owner)) = list.get(index) {
        match step {
            30 => {
                let path = format!(
                    "{}/{}_{}.png",
                    session.dir,
                    model_name(kind),
                    LIVERIES[owner as usize]
                );
                commands
                    .spawn(Screenshot::image(session.canvas.clone()))
                    .observe(move |taken: On<ScreenshotCaptured>| {
                        match taken.image.clone().try_into_dynamic() {
                            Ok(picture) => picture.save(&path).expect("the picture is written"),
                            Err(e) => error!("{path}: {e}"),
                        }
                    });
            }
            39 => {
                if let Some(&(kind, owner)) = list.get(index + 1) {
                    *sim = stage(kind, owner);
                    started.write(MatchStarted(Setup {
                        seed: 1,
                        human: dryline_sim::Faction::Meridian,
                        ai: dryline_sim::Faction::Cinder,
                        difficulty: default(),
                        small_sun: true,
                        seat: None,
                    }));
                }
            }
            _ => {}
        }
    } else if step == 39 {
        exit.write(AppExit::Success);
    }
}
