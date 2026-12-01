//! Heat haze on a real GPU (issue #50, `docs/research/heat-haze.md`, Validation targets 1–3): a
//! frame with no live emitter is the frame with no haze; one emitter warps the scene in its
//! plume's screen region and nowhere else; and the same scene is written twice, haze off and haze on, to
//! `/tmp/fleet/haze-off.png` and `/tmp/fleet/haze-on.png` for the owner's judgement.
//!
//! Needs a GPU: `cargo test --release --test gpu_heat_haze -- --ignored --test-threads=1`. It
//! shares the process with nothing else and holds the crate's GPU lock as every GPU test does.

mod support;

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use bevy::app::AppExit;
use bevy::camera::{PerspectiveProjection, Projection};
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::time::TimeUpdateStrategy;
use bevy_elements::*;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

const DT: f64 = 1.0 / 60.0;
const SIZE: u32 = 512;

#[derive(Resource)]
struct Target(Handle<Image>);

/// The scene's fire: drawn or not, and the emitter a host publishes for it — `None` publishes
/// nothing, `Some(0.0)` publishes one switched off, `Some(1.0)` a burning one.
#[derive(Resource, Clone, Copy)]
struct Fire {
    flame: bool,
    strength: Option<f32>,
}

/// A fixed scene: a lit wall of posts 4 m behind a fire, seen from 3 m, the camera still.
///
/// The posts are emissive boxes with a fixed radiance and no sun, so the frame is the same from
/// run to run and only the haze can move a pixel.
fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    fire: Res<Fire>,
) {
    let mut target = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba16Float, None);
    target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let image = images.add(target);
    commands.insert_resource(Target(image.clone()));
    commands.spawn((
        Camera3d::default(),
        bevy::camera::RenderTarget::Image(image.into()),
        Projection::Perspective(PerspectiveProjection {
            fov: 60f32.to_radians(),
            ..default()
        }),
        ElementsCamera::default(),
        Transform::from_xyz(0.0, 1.0, 0.0),
    ));
    // A wall of posts 4 m ahead, on a plane 2.4 m wide, each 6 cm across: fine detail the haze
    // can visibly bend.
    let post = meshes.add(Cuboid::new(0.06, 2.4, 0.06));
    let lit = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.09, 0.08),
        unlit: true,
        ..default()
    });
    for i in 0..16 {
        let x = -1.2 + i as f32 * 0.16;
        commands.spawn((
            Mesh3d(post.clone()),
            MeshMaterial3d(lit.clone()),
            Transform::from_xyz(x, 1.0, -4.0),
        ));
    }
    if fire.flame {
        // The fire itself: a bright cone at the plume's foot, so the capture reads as a fire and
        // the shimmer is judged against the thing that makes it.
        // `unlit` draws base colour and nothing else: the fire is its own light.
        let flame = materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.55, 0.12),
            unlit: true,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(Cone {
                radius: 0.35,
                height: 0.9,
            })),
            MeshMaterial3d(flame),
            Transform::from_translation(PLUME + Vec3::Y * 0.45),
        ));
    }
    if let Some(strength) = fire.strength {
        let mut haze = HeatHaze::default();
        haze.push(HeatEmitter::new(PLUME, 0.35, strength));
        commands.insert_resource(haze);
    }
}

fn build(fire: Fire) -> App {
    let mut app = App::new();
    app.add_plugins((support::headless_plugins(), ElementsPlugins))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            DT,
        )))
        .insert_resource(WorldClock {
            paused: true,
            ..WorldClock::new(CivilDate::new(2026, 6, 21)).at_hour(12.0)
        })
        .insert_resource(fire)
        .add_systems(Startup, setup);
    support::finish(&mut app);
    app
}

/// The linear radiance of every pixel after `frames` updates.
fn frame(app: &mut App, frames: usize) -> Vec<[f32; 3]> {
    for _ in 0..frames {
        app.update();
    }
    let image = app.world().resource::<Target>().0.clone();
    let bytes = support::read_texture(app, image, SIZE as usize * 8, SIZE as usize);
    (0..(SIZE * SIZE) as usize)
        .map(|k| {
            let h = |o: usize| {
                support::half(u16::from_le_bytes([bytes[k * 8 + o], bytes[k * 8 + o + 1]]))
            };
            [h(0), h(2), h(4)]
        })
        .collect()
}

/// The plume in front of the wall: 2.5 m ahead of the camera, its foot 0.6 m below the eye so its
/// haze crosses the posts' middle and the frame's centre.
const PLUME: Vec3 = Vec3::new(0.0, 0.4, -2.5);

/// Write a frame as an 8-bit PNG (gamma 2.2, alpha opaque) at `path`.
fn write_png(pixels: &[[f32; 3]], path: &str) {
    let mut file = std::fs::File::create(path).unwrap_or_else(|e| panic!("create {path}: {e}"));
    let encoder = png::Encoder::new(&mut file, SIZE, SIZE);
    let mut encoder = encoder;
    {
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
    }
    let mut writer = encoder.write_header().expect("PNG header");
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for p in pixels {
        for c in p.iter().take(3) {
            data.push((c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
        }
        data.push(255);
    }
    writer.write_image_data(&data).expect("PNG data");
}

/// The mean absolute difference of two frames, and where it is largest.
fn diff(a: &[[f32; 3]], b: &[[f32; 3]]) -> (f64, f64, (usize, usize)) {
    let (mut sum, mut peak, mut at) = (0.0, 0.0, (0, 0));
    for (k, (p, q)) in a.iter().zip(b).enumerate() {
        let d = (0..3).map(|c| (p[c] - q[c]).abs() as f64).sum::<f64>() / 3.0;
        sum += d;
        if d > peak {
            peak = d;
            at = (k % SIZE as usize, k / SIZE as usize);
        }
    }
    (sum / (SIZE * SIZE) as f64, peak, at)
}

#[test]
#[ignore = "needs a GPU"]
fn gpu_no_emitters_draws_nothing() {
    let _lock = serial();
    // Validation 1: with no live emitter the pass does not run, the ping-pong pair is not
    // flipped, and the frame is the frame. GPU output here is not bit-deterministic (the crate's
    // own tests say so), so the renderer's own run-to-run spread is measured first — the same
    // scene built twice — and a switched-off emitter must stay inside it.
    let mut none = build(Fire {
        flame: true,
        strength: None,
    });
    let plain = frame(&mut none, 8);
    let mut twice = build(Fire {
        flame: true,
        strength: None,
    });
    let again = frame(&mut twice, 8);
    let (noise_mean, noise_peak, noise_at) = diff(&plain, &again);
    println!(
        "the renderer's own run-to-run spread: mean {noise_mean}, peak {noise_peak} at {noise_at:?}"
    );

    let mut off = build(Fire {
        flame: true,
        strength: Some(0.0),
    });
    let switched_off = frame(&mut off, 8);
    let (mean, peak, at) = diff(&plain, &switched_off);
    assert!(
        mean <= 4.0 * noise_mean + 1e-6 && peak <= 4.0 * noise_peak + 1e-3,
        "an emitter of strength 0 must not move the frame beyond the renderer's own spread: \
         mean {mean} (noise {noise_mean}), peak {peak} (noise {noise_peak}) at {at:?}"
    );
    let stats = off.world().resource::<HeatHazeStats>().clone();
    assert_eq!(
        stats.emitters, 0,
        "no live emitter reaches the pass's buffer"
    );
    assert_eq!(
        stats.dispatched, 0,
        "the pass does not draw with no live emitter"
    );

    for app in [&mut none, &mut twice, &mut off] {
        app.world_mut().write_message(AppExit::Success);
        app.update();
    }
}

#[test]
#[ignore = "needs a GPU"]
fn gpu_emitters_warp_the_scene() {
    let _lock = serial();
    // Validation 2 and 3: with one emitter the frame changes inside the plume's screen region and
    // not in the frame's far corner, the emitter reaches the pass's buffer, and the two frames go
    // to /tmp/fleet/ for the owner to judge.
    // The same fire twice: haze off (an emitter of strength 0) and haze on.
    let mut off = build(Fire {
        flame: true,
        strength: Some(0.0),
    });
    let quiet = frame(&mut off, 8);
    let mut on = build(Fire {
        flame: true,
        strength: Some(1.0),
    });
    let hazy = frame(&mut on, 8);

    let stats = on.world().resource::<HeatHazeStats>().clone();
    assert_eq!(stats.emitters, 1, "the emitter reaches the pass's buffer");
    assert!(
        stats.dispatched > 0,
        "the pass drew with a live emitter on a followed camera"
    );

    let (mean, peak, at) = diff(&quiet, &hazy);
    assert!(
        peak > 1e-3,
        "a fire 2.5 m away must move the frame: mean {mean}, peak {peak} at {at:?}"
    );
    // The plume's foot is 2.5 m ahead and 0.6 m below the eye with a 60° vertical fov at 512 px:
    // it stands on the frame's centre column, its haze in the middle band.
    let (x, y) = at;
    assert!(
        (200..312).contains(&x) && (192..400).contains(&y),
        "the largest change must be in the plume's region, not at {at:?}"
    );
    // The frame's far corner is outside the plume's reach (2.2 radii of a 0.35 m fire is under a
    // metre at 2.5 m, a fraction of the frame), so it must not move.
    let corner = |f: &[[f32; 3]]| f[(SIZE as usize - 4) * SIZE as usize + SIZE as usize - 4];
    let (a, b) = (corner(&quiet), corner(&hazy));
    let corner_delta: f64 = (0..3).map(|c| (a[c] - b[c]).abs() as f64).sum::<f64>() / 3.0;
    assert!(
        corner_delta < 1e-4,
        "the frame's far corner is not in the plume: {a:?} against {b:?}"
    );

    write_png(&quiet, "/tmp/fleet/haze-off.png");
    write_png(&hazy, "/tmp/fleet/haze-on.png");
    for path in ["/tmp/fleet/haze-off.png", "/tmp/fleet/haze-on.png"] {
        let size = std::fs::metadata(path)
            .unwrap_or_else(|e| panic!("{path} was not written: {e}"))
            .len();
        assert!(size > 1024, "{path} is a real image ({size} bytes)");
    }

    for app in [&mut off, &mut on] {
        app.world_mut().write_message(AppExit::Success);
        app.update();
    }
}
