//! The crate's settings describe themselves: a host's editor draws them as fields.
//!
//! The three setup types ([`EnvironmentSetup`], [`SurfaceSetup`], [`TerrainSetup`]) are registered
//! as reflected resources of the app's `AppTypeRegistry` once a domain plugin is added, every dot
//! path a host writes (`climate.mean_humidity`, the editor's panel fields) resolves by name
//! through them, and each numeric field the crate's own model bounds on both ends carries that
//! range as a reflection custom attribute, which a reflect inspector reads to draw a slider.
//! Headless, no GPU.

use std::any::TypeId;
use std::ops::RangeInclusive;

use bevy::ecs::reflect::ReflectResource;
use bevy::prelude::*;
use bevy::reflect::{NamedField, TypeInfo, TypeRegistry};
use bevy_elements::*;

/// One CPU domain plugin is enough: the shared core every domain adds registers the settings.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ClimatePlugin));
    app
}

/// The reflected field the dot path names, walking each segment through the registry by name.
/// Panics, naming the path, when a type is unregistered, a segment is not a struct, or a field is
/// absent: those are exactly the ways a host's dot-path write fails.
fn field_at(registry: &TypeRegistry, root: TypeId, path: &str) -> &'static NamedField {
    let mut id = root;
    let mut segments = path.split('.').peekable();
    loop {
        let name = segments
            .next()
            .expect("a dot path has at least one segment");
        let registration = registry
            .get(id)
            .unwrap_or_else(|| panic!("{path}: the type before `{name}` is not registered"));
        let TypeInfo::Struct(info) = registration.type_info() else {
            panic!("{path}: the type before `{name}` is not a struct");
        };
        let field = info
            .field(name)
            .unwrap_or_else(|| panic!("{path}: no reflected field `{name}`"));
        if segments.peek().is_none() {
            return field;
        }
        id = field.type_id();
    }
}

#[test]
fn the_three_setup_types_are_registered_reflected_resources() {
    let app = app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    for (name, id) in [
        ("EnvironmentSetup", TypeId::of::<EnvironmentSetup>()),
        ("SurfaceSetup", TypeId::of::<SurfaceSetup>()),
        ("TerrainSetup", TypeId::of::<TerrainSetup>()),
    ] {
        let registration = registry
            .get(id)
            .unwrap_or_else(|| panic!("{name} is not registered in the AppTypeRegistry"));
        assert!(
            matches!(registration.type_info(), TypeInfo::Struct(_)),
            "{name} reflects as a struct, so a host can draw its fields"
        );
        assert!(
            registration.data::<ReflectResource>().is_some(),
            "{name} is a reflected resource, so a host's inspector can target it"
        );
    }
}

#[test]
fn each_top_level_field_is_reflected_under_its_own_name() {
    let app = app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let cases: [(&str, TypeId, &[&str]); 3] = [
        (
            "EnvironmentSetup",
            TypeId::of::<EnvironmentSetup>(),
            &[
                "blend_minutes",
                "climate",
                "clock",
                "forced_weather",
                "location",
            ],
        ),
        (
            "SurfaceSetup",
            TypeId::of::<SurfaceSetup>(),
            &[
                "dust",
                "erosion",
                "hydrology",
                "rocks",
                "snow",
                "trails",
                "water",
                "waves",
                "wetness",
            ],
        ),
        (
            "TerrainSetup",
            TypeId::of::<TerrainSetup>(),
            &["extent_m", "external", "resolution", "source"],
        ),
    ];
    for (name, id, expected) in cases {
        let registration = registry
            .get(id)
            .unwrap_or_else(|| panic!("{name} is not registered in the AppTypeRegistry"));
        let TypeInfo::Struct(info) = registration.type_info() else {
            panic!("{name} is not a struct");
        };
        let mut names: Vec<&str> = info.iter().map(NamedField::name).collect();
        names.sort_unstable();
        assert_eq!(
            names, expected,
            "{name} reflects every field under its own name, and no others"
        );
    }
}

#[test]
fn every_dot_path_a_host_writes_resolves_by_name() {
    let app = app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let env = TypeId::of::<EnvironmentSetup>();
    let surface = TypeId::of::<SurfaceSetup>();
    let terrain = TypeId::of::<TerrainSetup>();
    let paths: [(TypeId, &str); 29] = [
        // The editor's panel fields (the ones a hand-written mirror names today).
        (env, "clock.time_scale"),
        (env, "clock.paused"),
        (env, "clock.date.month"),
        (env, "clock.date.day"),
        (env, "clock.date.year"),
        (env, "location.latitude_deg"),
        (env, "location.longitude_deg"),
        (env, "location.utc_offset_hours"),
        (env, "climate.mean_temperature_c"),
        (env, "climate.annual_amplitude_c"),
        (env, "climate.mean_humidity"),
        (env, "climate.mean_wind_ms"),
        // The fields the mirror never named, reached through the type itself.
        (env, "forced_weather"),
        (env, "blend_minutes"),
        (env, "clock.hour"),
        (env, "climate.snow_season"),
        (surface, "hydrology.step_s"),
        (surface, "erosion.talus_deg"),
        (surface, "snow.shed_slope_deg"),
        (surface, "wetness.puddle_full_m"),
        (surface, "water.ripple_scale"),
        (surface, "waves.damping_per_s"),
        (surface, "rocks.allowed"),
        (surface, "dust.talus_deg"),
        (surface, "trails.texel_m"),
        (terrain, "source"),
        (terrain, "extent_m"),
        (terrain, "resolution"),
        (terrain, "external"),
    ];
    for (root, path) in paths {
        let field = field_at(&registry, root, path);
        assert_eq!(field.name(), path.rsplit('.').next().unwrap_or(path));
    }
}

#[test]
fn each_bounded_numeric_field_carries_its_range() {
    let app = app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let env = TypeId::of::<EnvironmentSetup>();
    let surface = TypeId::of::<SurfaceSetup>();
    let procedural = TypeId::of::<ProceduralTerrain>();
    // (root, dot path, lowest, highest), read through the attribute types a host's inspector
    // reads: `RangeInclusive<f32>`, then `f64`, then `i32`.
    let bounds: [(TypeId, &str, f64, f64); 16] = [
        (env, "clock.hour", 0.0, 24.0),
        (env, "clock.date.month", 1.0, 12.0),
        (env, "clock.date.day", 1.0, 31.0),
        (env, "location.latitude_deg", -90.0, 90.0),
        (env, "location.longitude_deg", -180.0, 180.0),
        (env, "location.utc_offset_hours", -14.0, 14.0),
        (env, "climate.mean_humidity", 0.0, 1.0),
        (env, "climate.storm_share", 0.0, 1.0),
        (env, "climate.warmest_day", 1.0, 366.0),
        (surface, "erosion.talus_deg", 0.0, 90.0),
        (surface, "water.foam_albedo", 0.0, 1.0),
        (surface, "water.foam_roughness", 0.0, 1.0),
        (surface, "rocks.talus_cover", 0.0, 1.0),
        (surface, "rocks.meadow_cover", 0.0, 1.0),
        (surface, "dust.talus_deg", 0.0, 90.0),
        (procedural, "ridged", 0.0, 1.0),
    ];
    for (root, path, low, high) in bounds {
        let field = field_at(&registry, root, path);
        let (lo, hi) = if let Some(range) = field.get_attribute::<RangeInclusive<f32>>() {
            (f64::from(*range.start()), f64::from(*range.end()))
        } else if let Some(range) = field.get_attribute::<RangeInclusive<f64>>() {
            (*range.start(), *range.end())
        } else if let Some(range) = field.get_attribute::<RangeInclusive<i32>>() {
            (f64::from(*range.start()), f64::from(*range.end()))
        } else {
            panic!("{path} carries no range, so a host draws it without a slider");
        };
        assert_eq!(
            (lo, hi),
            (low, high),
            "{path} carries its range as a custom attribute"
        );
    }
}
