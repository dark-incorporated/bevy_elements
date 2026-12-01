# Reflected settings: a host's editor draws this crate's settings as fields

A host's UI panel (bevy_grimoire's family panel, issue UI-57 there, dark-incorporated/bevy_dark_factory#243)
wants to edit this crate's own settings in place: a slider per field, a number row per dimension, the
tooltip the field's doc comment gives it. `bevy_gooey`'s inspector edits a **reflected** resource or
component, so a panel can only draw the fields of a type that derives `Reflect` and is registered in
the app's `AppTypeRegistry`. Today the editor mirrors twelve fields of this crate in a hand-written
`FamilyView`; every field the mirror does not name is unreachable from a panel, and a field this crate
adds later needs a change in the editor before anyone can see it. This note makes the settings types
describe themselves.

## Sources

- `bevy_reflect` 0.20's `attributes` module (`CustomAttributes`, `CustomAttributesBuilder`,
  `NamedField::get_attribute`): a derive writes each `#[reflect(@expr)]` as a reflected custom
  attribute on the item, and an inspector reads it back by type.
- `bevy_reflect_derive` 0.20 `registration.rs`: `GetTypeRegistration::register_type_dependencies`
  registers every field's type when the outer type is registered, so one `register_type` call
  reaches the whole tree of a settings type.
- `bevy_gooey` 0.20 (`src/inspector.rs` `range_of`, `describe`): the attribute types an inspector
  reads are `RangeInclusive<f32>`, then `RangeInclusive<f64>`, then `RangeInclusive<i32>`; a field
  with no range is drawn with an unbounded number row.
- The ranges are this crate's own: each one is the bound its `validate` already enforces or the
  domain its model is defined on (`docs/research/environment-setup.md`,
  `docs/research/surface-setup.md`). No physics changes.
- No corpus passage applies: this is API plumbing and schema, not a simulation model.

## Model adopted

- `EnvironmentSetup`, `SurfaceSetup` and `TerrainSetup` derive `Resource` and carry
  `#[reflect(Resource)]`, so a host inspector can target one as a resource and a panel can write it
  back into a world.
- The types they hold are already `Reflect` (`WorldClock`, `CivilDate`, `GeoLocation`, `Climate`,
  `HydrologySettings`, `ErosionSettings`, `SnowSettings`, `WetnessSettings`, `WaterSettings`,
  `WaveSettings`, `RockSettings`, `DustSettings`, `TrailSettings`, `TerrainSetupSource`,
  `ProceduralTerrain`). Registering the three setup types registers them all, through the derive's
  type dependencies.
- Every numeric field the model bounds on both ends carries that bound as
  `#[reflect(@RangeInclusive::<T>::new(lo, hi))]`, and its doc comment names the unit. A field
  bounded only below (a density above zero, a rate that must be non-negative) carries no range: a
  slider to an open end is not what an author wants, and the inspector's number row still edits it.
- The crate does not depend on `bevy_gooey`, so no field carries an `InspectStep`: an inspector
  derives its step from the range (a hundredth of it) and from whether the value is an integer.

## Parameters

Ranges added, per field:

| Type | Field | Range | Unit |
|---|---|---|---|
| `CivilDate` | `month` | 1–12 | month |
| `CivilDate` | `day` | 1–31 | day of month |
| `WorldClock` | `hour` | 0–24 | h |
| `GeoLocation` | `latitude_deg` | −90–90 | ° |
| `GeoLocation` | `longitude_deg` | −180–180 | ° |
| `GeoLocation` | `utc_offset_hours` | −14–14 | h |
| `Climate` | `warmest_day` | 1–366 | day of year |
| `Climate` | `mean_humidity`, `wet_hour_probability`, `storm_share`, `fog_share`, `dust_share` | 0–1 | fraction |
| `ErosionSettings` | `dissolve`, `deposit`, `min_tilt`, `thermal_rate`, `strength` | 0–1 | fraction |
| `ErosionSettings` | `talus_deg` | 0–90 | ° |
| `WaterSettings` | `foam_albedo`, `foam_roughness` | 0–1 | fraction |
| `RockSettings` | `talus_cover`, `meadow_cover`, `meadow_floor` | 0–1 | fraction |
| `DustSettings` | `talus_deg` | 0–90 | ° |
| `ProceduralTerrain` | `ridged` | 0–1 | fraction |

## GPU mapping

None: reflection is CPU metadata and no shader or buffer changes.

## Validation targets

- `tests/reflect_settings.rs`, headless: the three types are registered, reflect their top-level
  fields under their own names and as resources, every dot path a host writes resolves by name
  (`clock.date.month`, `climate.mean_humidity`, `rocks.allowed`, …), and each bounded numeric field
  carries its range as a custom attribute a host inspector reads.

## Deviations from this plan

1. `CivilDate::month` and `day`, and `Climate::warmest_day`, are `u8`/`u16`; the attribute is an
   `i32` range, which the inspector reads (it converts to `f32`). A `u8` range would need an
   inspector that reads `RangeInclusive<u8>`, which bevy_gooey does not.
2. A range is on the field that carries it, not on a `#[reflect]`-only mirror: `forced_weather` is
   an enum with no numeric bound, and an inspector draws it as its unit variants.

## Pending index

None.
