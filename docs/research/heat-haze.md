# Heat haze: a screen-space refraction over fires (bevy_lights request, issue #50)

`bevy_lights` draws billboard flames and pool lights and owns no post-process; the ownership map
puts atmosphere and post effects here. The missing cue that makes a flame read as hot is air
that shimmers: a distant object seen across a fire bends and wavers. This note is the research
for `HeatHazePlugin`, a `Core3d` post pass that takes a plain-data list of emitters
(`HeatEmitter { position, radius, strength }`), so `bevy_lights` publishes its flame positions in
host glue and this crate never learns about it.

## Sources

- **Akenine-Möller, Haines, Hoffman, Hillaire, Iwanicki, Pesce, Pettineo, Pharr, Servin 2019**,
  *Real-Time Rendering*, 4th ed., §9.5 ("gradual refraction") and §1.5 / ch. 13
  ("post-processing"), corpus `book_real_time_rendering_4th_akenine`, read here:
  - "A more gradual change in index of refraction does not split the light, but instead causes
    its path to curve, in a continuous analog of the discontinuous bend that occurs in
    refraction. This effect commonly can be seen when air density varies due to temperature, such
    as mirages and heat distortion." (p. 324) — the phenomenon is a *bend along the path*, not a
    surface event, so the model is an integrated transverse gradient, below.
  - "Lens distortion, heat haze, water ripples, page curls, and other effects, by using the entire
    framebuffer's contents as a texture on a screen-aligned mesh undergoing procedural
    deformation." (p. 64) — the shipping shape of the effect: a fullscreen pass that re-samples
    the frame at a deformed uv. This crate has no other way to refract what is behind a fire
    without a raytrace, and every game that ships heat haze does it this way.
- **Raffel, M. 2015**, *Background-oriented schlieren (BOS) techniques*, Exp. Fluids 56:60,
  `10.1007/s00348-015-1927-5` (corpus, 28 chunks, read §2–3, 6 and the Gladstone–Dale section):
  - "The deflection of a single beam contains information about the spatial gradient of the
    refractive index integrated along the line of sight" (p. 3), with
    `ε = (1/n₀) ∫ ∂n/∂y dz` and the image displacement `Δy = Z_D · M · ε` — a screen-space
    displacement proportional to the *transverse gradient* of the refractive index integrated
    through the hot air, which is the profile this pass evaluates.
  - "n = G ρ + 1" (Gladstone–Dale): a hot, low-density core has the *lowest* index, so the
    gradient points outward and the ray bends away from the core. A plume is therefore a
    **diverging** lens: the background is pushed *outward*, radially, in screen space.
- **The crate's own `clouds/composite.wesl` and `clouds/gpu.rs`**: the pattern this pass copies —
  a `Core3d` fullscreen pass drawing over the main texture with a bind group the render world
  rebuilds each frame, and a main-world resource extracted to the render world.
- **The crate's own `precipitation/mod.rs`** (`MAX_PRECIPITATION_BLOCKERS`, `nearest_blockers`,
  `BlockerGpu`): the pattern for a capped list of plain-data records uploaded as a storage buffer,
  nearest-to-the-camera first, always at least one record bound.

## Model adopted

**`HeatEmitter`** — plain data, no sibling dependency:

```text
HeatEmitter { position: Vec3 (world units), radius: f32 (m), strength: f32 (0 = off) }
```

`position` is the fire's foot. Its flame is `FLAME_HEIGHT_PER_RADIUS · radius` tall, and the hot
air the pass bends stands another `HAZE_HEIGHT_PER_RADIUS · radius` above the flame's tip.
`radius` is the fire's half-width, not the haze's extent: the haze shows out to about twice it,
where the index gradient peaks.

**`HeatHaze`** (resource) holds the emitters, capped at `MAX_HEAT_EMITTERS`; the frame uploads the
**first** `MAX_HEAT_EMITTERS` it was given, in the host's own order (the precipitation blockers
sort by distance, but a host's fire order is its own — a game that wants the nearest fires to win
sorts before it calls `set`), and the live ones are compacted to the front of the buffer so the
shader's `count` heads exactly the records it reads.

**Deflection profile.** With the hot core's deficit `Δ(r) = Δ₀ exp(−r²/R²)`, the transverse
gradient `∂n/∂r ∝ r exp(−r²/R²)` peaks at `r = R/√2` and has died by `2R`: that is the pass's
radial profile, normalised to 1 at its peak. A hot core is a **diverging** lens (Gladstone–Dale:
the hot air has the lower index), so the scene behind the plume is pushed *outward* from the
plume's screen-space axis. The pass samples `uv − disp` for that: a sampler fed `uv` shows the
pixel at `uv − d`, so reading inward pushes the background outward. The flame's own silhouette is
untouched: the haze starts at the flame's tip.

**Screen-space plume.** The fire's foot, its flame's tip and the plume's top are projected to uv,
and so is a point one `radius` to the camera's right; the last gives the plume's screen radius.
The haze's axis runs from the tip to the top, so the amplitude is zero over the flame and ramps
over the first `FLAME_CLEARANCE` of the plume above the tip. The pixel's distance to
the projected axis, divided by that radius, is `r`. This one formulation is correct under a
perspective and an orthographic camera, and it makes the displacement shrink with distance the
way the plume's image does: a fire a kilometre off warps fewer pixels than one at arm's length,
and one whose screen radius falls under `MIN_SCREEN_RADIUS` is skipped rather than aliased.

**Turbulence.** The profile is modulated by two gradient-noise samples (`bevy_elements::noise::perlin3`:
one for the radial shape, one for the tangential wobble, on lattices `WOBBLE_OFFSET` apart),
sampled in plume-relative coordinates that rise at `RISE_RATE_PER_S` plume heights per second:
the shimmer moves upward, faster at a higher flame, which is what convection does and what the
still frames of a fire never capture. Two emitters' lattices are `EMITTER_LATTICE_STEP` apart in
z, so two fires do not shimmer in unison.

**Occlusion.** The depth prepass is read: an emitter whose distance is behind the surface at that
pixel does not warp it, so a fire behind a wall does not make the wall waver.

**Identity elsewhere.** A pixel that no plume reaches keeps its own value exactly: the shader
returns a `textureLoad` of the source, not a filtered re-sample of the same coordinate, so the
horizon's hard line and every other untouched pixel are unchanged.

## Parameters

| Parameter | Value | Unit | Source |
|---|---|---|---|
| `MAX_HEAT_EMITTERS` | 8 | records | 0.32 ms at 1920 × 1080 with eight fires across the frame; 0.20 ms at 3840 × 2160 but at 675 MHz, a bound rather than a full-clock cost (`docs/guide/performance.md`) |
| `FLAME_HEIGHT_PER_RADIUS` | 2.5 | radii | a flame two and a half times as tall as it is wide |
| `HAZE_HEIGHT_PER_RADIUS` | 2.5 | radii | the haze rises another flame-height above the tip |
| `FLAME_CLEARANCE` | 0.25 | share of the plume | zero over the flame, full a quarter of the way up it, so the fire keeps its silhouette |
| `PROFILE_PEAK_R` | 1/√2 | radii | `∂/∂r exp(−r²/R²)` (Raffel's gradient) |
| `PROFILE_END_R` | 2.2 | radii | the gradient has died: `exp(−r²)` at 2.2 is 0.008 |
| `PROFILE_FADE_START` | 0.7 | share of `PROFILE_END_R` | the profile's cut-off starts here, so it reaches zero without a step |
| `PLUME_TOP_SHARE` | 0.4 | — | the strength at the plume's top keeps 40 % of its base |
| `WARP_PER_RADIUS` | 0.2 | — | the displacement at the peak, as a share of the plume's screen radius |
| `MAX_WARP_UV` | 0.05 | uv | clamp so a strong emitter cannot sample the frame's edge |
| `MIN_SCREEN_RADIUS_UV` | 0.004 | uv | ≈ 2 px at 512²: below this the plume is aliased, not hazed |
| `NOISE_SWING` | 0.35 | — | the profile's own modulation by the turbulence |
| `NOISE_TANGENT` | 0.25 | — | the tangential wobble, so the shimmer is not purely radial |
| `RISE_RATE_PER_S` | 1.4 | plume heights/s | convection: a flame-height in about 0.7 s |
| `NOISE_CELLS_R` | 5.0 | cells/radius | five cells across the plume's radius |
| `WOBBLE_OFFSET` | (31, 7, 0) | cells | the second noise lattice, so the wobble is not the radial pattern |
| `EMITTER_LATTICE_STEP` | 13 | cells/emitter | two fires' shimmer is decorrelated |
| `TIME_WRAP_S` | 1024 | s | the shader clock's wrap, as the precipitation pass's, so f32 keeps its resolution |

Every default is the effect's only value; nothing here changes an existing default, so there is
nothing to migrate.

## GPU mapping

- One fullscreen pass, `Core3dSystems::PostProcess`, `.before(tonemapping)`: the warp is a
  refraction of light, so it happens in the HDR linear image, not after the display transform.
  The pass re-samples the frame through `ViewTarget::post_process_write`, so it costs one
  full-resolution texture read and one write, and it flips the main texture ping-pong.
- Bindings: the view uniform (dynamic offset), a `HeatParams` uniform, the emitters as a
  read-only storage buffer of `vec4` pairs, the prepass depth, one filtering sampler and the
  source texture. No new texture is allocated.
- The pass is skipped entirely (no ping-pong flip, no draw) when no live emitter is followed, and
  it does not draw on a view with MSAA on or a non-HDR target (it binds a single-sampled depth and
  samples the main texture, as the clouds' and the precipitation's passes do), with one warning
  line. With no emitter the frame is the frame, pixel for pixel.
- The plugin asks for the camera's `DepthPrepass` (`needs_depth_prepass`), as the clouds do.

## What great looks like

Standing 3 m from a fire on a flat ground with a lit wall and a few posts behind it: the wall's
edge and the posts waver *above the flames* and nowhere else; the waver rises; it is strongest
about a flame's width out from the flame's centre and gone two and a half widths out; a distant
post seen across the fire bends by a couple of pixels, not by ten. Stepping back, the same fire
hazes fewer pixels but does not disappear; at 200 m it is a flicker on the horizon rather than a
hole. Nothing at the frame's edge is sampled from outside the frame (no smeared border). With
`HeatHaze::default()` the frame is untouched.

## Validation targets

1. **No live emitter, no change**: a switched-off emitter stays inside the renderer's own
   run-to-run spread (measured in the same test), and `HeatHazeStats` reports 0 records and 0
   draws (`gpu_no_emitters_draws_nothing`, `tests/heat_haze.rs`).
2. **Emitters warp, and only near the plume**: one emitter at a fixed point in front of a fixed
   camera changes the frame above the flame and leaves the horizon band and the frame's corner
   bit-identical, against a same-scene noise pair (`gpu_emitters_warp_the_scene`).
3. **The capture**: the haze-on and haze-off frames of that scene are written to
   `/tmp/fleet/haze-on.png` and `/tmp/fleet/haze-off.png` for the owner to judge
   (`gpu_emitters_warp_the_scene`, as it renders both).
4. **The fire keeps its silhouette**: the cone's flame-coloured pixels change by under 5 %
   between the two frames (`gpu_emitters_warp_the_scene`; measured 11 449 and 11 449).
5. **Pushed outward**: each post edge above the flame moves away from the flame's column
   (`gpu_emitters_warp_the_scene`; measured −1.69 px left of the fire, +0.27 px right of it).
6. **A dead emitter hides nothing**: a list of `[off, burning]` hazes the burning one
   (`gpu_a_dead_emitter_ahead_of_a_live_one_does_not_hide_it`,
   `heat_haze::tests::a_dead_emitter_ahead_of_a_live_one_is_compacted_away`).
7. **The cap and the count**: `HeatHaze` never holds more than `MAX_HEAT_EMITTERS`, keeps the
   first, and reports 0 once the last fire goes out (`tests/heat_haze.rs`, `heat_haze::tests`,
   `gpu_no_emitters_draws_nothing`).
8. **Defaults**: `tests/leaf.rs` and every existing GPU test pass unchanged.

## Deviations from this plan

1. **The displacement is scaled by the plume's screen size, not by `Z_D · M · ε`.** Raffel's
   `Δy` is a *displacement of the background image* and does not vanish with distance, while the
   plume's angular size does; a haze that keeps its pixel displacement at a kilometre would be a
   sub-pixel shimmer that aliases. The screen-size scaling keeps the effect honest at the
   distances this crate draws, and `MIN_SCREEN_RADIUS` ends it. Recorded here as a deliberate
   trade, not as the model.
2. **No wind term.** A plume's own convection dominates its lateral drift at the scale a game
   shows; the crate's `WindState` would make the shimmer drift with the wind, but a flame 3 m
   away is in a boundary layer the 10 m field does not resolve, so the pass takes no wind input.
3. **No chromatic term.** Dispersion across the plume is a few hundredths of a pixel at these
   deflections; the pass is a single uv offset for all three channels.
4. **The haze starts at the flame's tip, with a quarter-plume ramp.** A real plume's gradient is
   strongest just above the flame, but a fire drawn *through* its own refraction loses its
   silhouette (measured before this deviation: 25.6 % of the flame's pixels and its base were
   eaten). The pass's amplitude is zero over the flame and full a `FLAME_CLEARANCE` of the plume
   above it, which is the smallest change that leaves the fire whole and still wavers the scene
   just over it.
5. **Untouched pixels are not re-sampled.** The obvious implementation samples the source texture
   at `uv` when no plume reaches the pixel; a filtered tap there is not the pixel's own value, and
   a hard edge (the horizon) moved 230 pixels by up to 12.3 DN. A pixel with no displacement is
   now a `textureLoad`, which is exact.

## Pending index

- Nothing: this note cites corpus documents already converted and indexed
  (`book_real_time_rendering_4th_akenine`, `10.1007_s00348-015-1927-5`).
