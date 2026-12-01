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
  back into a world. **The crate inserts none of them**: a host that wants the panel puts the setup
  in the world itself (`insert_resource`/`init_resource`), because the running resources
  (`WorldClock`, `Climate`, …) are the simulation's and an inserted setup would be a second copy
  nothing reads. `InspectTarget::resource` finds nothing to draw until its resource is there.
- The types they hold are already `Reflect` (`WorldClock`, `CivilDate`, `GeoLocation`, `Climate`,
  `HydrologySettings`, `ErosionSettings`, `SnowSettings`, `WetnessSettings`, `WaterSettings`,
  `WaveSettings`, `RockSettings`, `DustSettings`, `TrailSettings`, `TerrainSetupSource`,
  `ProceduralTerrain`). Registering the three setup types registers them all, through the derive's
  type dependencies.
- Every numeric field the model bounds on both ends carries that bound as a `RangeInclusive`
  custom attribute, and its doc comment names the unit. A field bounded only below (a density above
  zero, a rate that must be non-negative) carries no range: a slider to an open end is not what an
  author wants, and the inspector's number row still edits it.
- **The published range and `validate` are one statement.** An inspector's number row holds a typed
  value to its range's end and clamps a drag to it, so if the range reached a value `validate`
  refuses, a panel could write a setup that `apply` then rejects with no visible cause. The two
  open ends are therefore published as the closed interval of the largest value `validate` accepts:
  `hour`'s range ends at `HOUR_MAX_H.next_down()` (23.999999999999996 h, against `[0, 24)`), and
  the two angles of repose use `TALUS_DEG_RANGE`, whose ends are the nearest `f32` inside
  `(0°, 90°)` (1e-45° and 89.99999°, against the strict bounds). Both are public constants
  (`HOUR_MAX_H`, `HOUR_RANGE`, `TALUS_DEG_RANGE`) that the attribute and `validate` read, so no
  second literal can disagree with the first. The direction chosen: the schema narrows to what
  `validate` already accepted — no `validate` rule was loosened, and the protected tests that refuse
  24.00 h, 0° and 90° still pass.
- `SurfaceCover` and `CoverBand` are registered too, and are not fields of any setup: the issue
  names `surface_cover` among what a panel must reach, and a host edits a prop's own snow and wet
  film per material. `CoverBand::amount` carries 0–1 and `max_slope_deg` 0–180°, the range the
  crate documents for them.
- The crate does not depend on `bevy_gooey`, so no field carries an `InspectStep`: an inspector
  derives its step from the range (a hundredth of it) and from whether the value is an integer.

## Parameters

Ranges added, per field:

| Type | Field | Range | Unit |
|---|---|---|---|
| `CivilDate` | `month` | 1–12 | month |
| `CivilDate` | `day` | 1–31 | day of month |
| `WorldClock` | `hour` | 0 – 23.999999999999996 (`HOUR_RANGE`, i.e. `[0, 24)` closed on `f64`) | h |
| `GeoLocation` | `latitude_deg` | −90–90 | ° |
| `GeoLocation` | `longitude_deg` | −180–180 | ° |
| `GeoLocation` | `utc_offset_hours` | −14–14 | h |
| `Climate` | `warmest_day` | 1–366 | day of year |
| `Climate` | `mean_humidity`, `wet_hour_probability`, `storm_share`, `fog_share`, `dust_share` | 0–1 | fraction |
| `ErosionSettings` | `dissolve`, `deposit`, `min_tilt`, `thermal_rate`, `strength` | 0–1 | fraction |
| `ErosionSettings` | `talus_deg` | `TALUS_DEG_RANGE`, i.e. `(0, 90)`° closed on `f32` | ° |
| `WaterSettings` | `foam_albedo`, `foam_roughness` | 0–1 | fraction |
| `RockSettings` | `talus_cover`, `meadow_cover`, `meadow_floor` | 0–1 | fraction |
| `DustSettings` | `talus_deg` | `TALUS_DEG_RANGE`, as above | ° |
| `ProceduralTerrain` | `ridged` | 0–1 | fraction |
| `CoverBand` | `amount` | 0–1 | fraction |
| `CoverBand` | `max_slope_deg` | 0–180 | ° from horizontal |

## GPU mapping

None: reflection is CPU metadata and no shader or buffer changes.

## The host's side

The crate registers the types; it never inserts a setup. A host that wants a panel to draw one
puts it in the world (`insert_resource(EnvironmentSetup::default())`) and targets it with
`InspectTarget::resource::<EnvironmentSetup>()`; a panel's edit then becomes a `family_set`-style
write, so validation, the atomic file write and the inverse stay the host's one path. The guide's
setup sections say the same.

## Validation targets

- `tests/reflect_settings.rs`, headless. The app replaces the `AppTypeRegistry` with an empty one
  before adding a plugin, because the dev-dependency's default Bevy turns on `reflect_auto_register`
  and `App::new()` would otherwise register every derived type already: **deleting any
  `register_type` call from `ElementsCorePlugin` turns four of the six tests red** (measured, see
  the commit). The tests: the five types are registered and the three setups are reflected
  resources; every field of every setup resolves as a dot path; the paths a host writes resolve by
  name (`clock.date.month`, `climate.mean_humidity`, `rocks.allowed`, `snow.amount`, …); every
  ranged field publishes its documented bounds and no unlisted field carries a range; every
  published range lies inside what `validate` accepts, with the excluded value refused; and a
  reflect-written 31 February is refused by `validate`.

## Deviations from this plan

1. `CivilDate::month` and `day`, and `Climate::warmest_day`, are `u8`/`u16`; the attribute is an
   `i32` range, which the inspector reads (it converts to `f32`). A `u8` range would need an
   inspector that reads `RangeInclusive<u8>`, which bevy_gooey does not.
2. `forced_weather` stays uneditable in a reflect inspector. It is `Option<WeatherPreset>`
   (`src/setup.rs:68`), and bevy_gooey draws a field whose value is a non-all-unit enum as a
   read-only label, so the one field the issue leads with has no editable control even with the type
   reflected. That is acceptable because **forcing and releasing weather stays the host's own
   operation**: a host holds a tri-state (scheduled, forced to a preset, released) and sends it as
   one `WeatherDirector::force`/`release` with its blend, which is a decision about a running app
   and not a value to draw — the editor already keeps that tri-state itself
   (`bevy_dark_factory/crates/bevy_dark_factory/src/environment.rs`). The panel draws every
   numeric, boolean and unit-enum field; a preset is set through the host's own control.
3. `CivilDate::day` is ranged 1–31 for every month, so a reflect write can land on 31 February: a
   field's range cannot read the field beside it. `EnvironmentSetup::validate` refuses any date that
   is not a day of its month (compared with `CivilDate::new`, which clamps), so the calendar's
   invariant is kept at the one gate every apply passes through, and the test asserts it.

## Pending index

None.
