//! The camera's point of interest, pooled flash lights and camera shake.

use bevy::prelude::*;
use dryline_view::{MainCamera, Sim};

use crate::CameraShake;
use crate::effects::{Fx, visible};

const POOL: usize = 12;

/// Point on the ground the main camera is looking at.
#[derive(Resource, Default)]
pub struct Focus(pub Option<Vec3>);

pub fn track_focus(camera: Query<&GlobalTransform, With<MainCamera>>, mut focus: ResMut<Focus>) {
    focus.0 = camera.iter().next().and_then(|t| {
        let (origin, dir) = (t.translation(), *t.forward());
        let distance = (origin.y - 0.8) / -dir.y;
        (distance > 0.0 && distance.is_finite()).then(|| origin + dir * distance.min(80.0))
    });
}

#[derive(Component, Default)]
pub struct FlashLight {
    peak: f32,
    age: f32,
    life: f32,
}

impl FlashLight {
    fn level(&self) -> f32 {
        if self.life <= 0.0 {
            return 0.0;
        }
        let k = (1.0 - self.age / self.life).max(0.0);
        self.peak * k * k
    }
}

pub fn spawn_pool(mut commands: Commands) {
    for _ in 0..POOL {
        commands.spawn((
            PointLight { intensity: 0.0, range: 1.0, ..default() },
            Transform::default(),
            Visibility::Hidden,
            FlashLight::default(),
        ));
    }
}

pub fn flash(
    mut fx: ResMut<Fx>,
    sim: Res<Sim>,
    time: Res<Time>,
    mut lights: Query<(&mut FlashLight, &mut PointLight, &mut Transform, &mut Visibility)>,
) {
    for (mut state, mut light, _, mut shown) in &mut lights {
        state.age += time.delta_secs();
        light.intensity = state.level();
        if light.intensity <= 0.0 {
            *shown = Visibility::Hidden;
        }
    }
    for f in fx.flashes.drain(..) {
        if !f.through_fog && !visible(&sim, f.pos) {
            continue;
        }
        // Take over the dimmest light, unless all of them are brighter.
        let Some(mut slot) = lights.iter_mut().min_by(|a, b| a.0.level().total_cmp(&b.0.level())) else { continue };
        if slot.0.level() > f.lumens {
            continue;
        }
        *slot.0 = FlashLight { peak: f.lumens, age: 0.0, life: f.life };
        slot.1.color = f.color;
        slot.1.intensity = f.lumens;
        slot.1.range = (f.lumens / 1000.0).sqrt().clamp(3.0, 24.0);
        slot.2.translation = f.pos + Vec3::Y * 0.4;
        *slot.3 = Visibility::Visible;
    }
}

pub fn put_out(state: &mut FlashLight, light: &mut PointLight, shown: &mut Visibility) {
    *state = FlashLight::default();
    light.intensity = 0.0;
    *shown = Visibility::Hidden;
}

pub fn shake(mut fx: ResMut<Fx>, sim: Res<Sim>, focus: Res<Focus>, time: Res<Time>, mut shake: ResMut<CameraShake>) {
    if time.delta_secs() == 0.0 {
        // Paused: hold the camera still.
        shake.0 = 0.0;
        fx.jolts.clear();
        return;
    }
    shake.0 *= (-6.0 * time.delta_secs()).exp();
    if shake.0 < 0.002 {
        shake.0 = 0.0;
    }
    let Some(focus) = focus.0 else {
        fx.jolts.clear();
        return;
    };
    for (at, strength) in fx.jolts.drain(..).filter(|j| visible(&sim, j.0)) {
        let near = (1.0 - at.distance(focus) / 24.0).max(0.0);
        shake.0 = (shake.0 + strength * near * near).min(1.0);
    }
    shake.0 = shake.0.max(fx.quake);
}
