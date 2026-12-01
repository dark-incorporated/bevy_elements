//! `SnowyField::gradient` follows the field it wraps, so a flush seam meshes (#58).
//!
//! A volume field that is a `min` of a ground and a box standing exactly on it is zero on the
//! shared plane and negative on both sides of it (`bevy_dark_factory` #701). A central difference
//! taken across that plane is exactly zero, and isomesh's marching cubes asserts
//! `zero gradient at a surface vertex` in debug (or emits a broken normal in release). The field
//! the snow wraps answers an analytic gradient at the seam; this asks `SnowyField` to pass it
//! through rather than difference the wrapped field.

use std::sync::Arc;

use bevy::math::{UVec2, Vec2};
use bevy_elements::{SnowyField, TerrainGrid};
use isomesh::MeshBuffer;
use isomesh::Sdf;
use isomesh::marching_cubes::MarchingCubes;

/// The volume's ground: solid at `y <= 0`, with its analytic gradient.
struct Ground;

impl Sdf for Ground {
    type Scalar = f32;

    fn sample(&self, p: [f32; 3]) -> f32 {
        p[1]
    }

    fn gradient(&self, _p: [f32; 3]) -> [f32; 3] {
        [0.0, 1.0, 0.0]
    }
}

/// The column: an axis-aligned box 2 m square, 2 m tall, standing with its bottom face at
/// `y = 0` — exactly the ground's surface — as the `max` of its six half-spaces, each carrying
/// its own analytic gradient.
fn column(p: [f32; 3]) -> (f32, [f32; 3]) {
    // (value, gradient) of each half-space: negative inside the box.
    let faces = [
        (-1.0 - p[0], [-1.0, 0.0, 0.0]),
        (p[0] - 1.0, [1.0, 0.0, 0.0]),
        (-p[1], [0.0, -1.0, 0.0]),
        (p[1] - 2.0, [0.0, 1.0, 0.0]),
        (-1.0 - p[2], [0.0, 0.0, -1.0]),
        (p[2] - 1.0, [0.0, 0.0, 1.0]),
    ];
    // Pick the `max` with its own gradient, the fold `bevy_dark_factory`'s volume makes.
    let mut best = faces[0];
    for face in faces {
        if face.0 > best.0 {
            best = face;
        }
    }
    best
}

/// The editor's volume: the union (`min`) of the ground and the column, each term's analytic
/// gradient through the same fold as its value.
struct FlushVolume;

impl FlushVolume {
    fn parts(p: [f32; 3]) -> [(f32, [f32; 3]); 2] {
        [(Ground.sample(p), Ground.gradient(p)), column(p)]
    }
}

impl Sdf for FlushVolume {
    type Scalar = f32;

    fn sample(&self, p: [f32; 3]) -> f32 {
        let [(ground, _), (column, _)] = Self::parts(p);
        ground.min(column)
    }

    fn gradient(&self, p: [f32; 3]) -> [f32; 3] {
        let [(ground, ground_gradient), (column, column_gradient)] = Self::parts(p);
        if ground <= column {
            ground_gradient
        } else {
            column_gradient
        }
    }
}

/// The column tops (m) and snow depths (m) on a grid covering the volume's XZ extent: the
/// column's top over its own footprint and the ground's elsewhere, with no snow there (a cell
/// layer whose taps differ by more than the cell size takes the nearest column's, so the step is
/// not blended).
fn snowy_field() -> SnowyField {
    let grid = TerrainGrid {
        origin: Vec2::splat(-2.0),
        cell_m: 0.5,
        size: UVec2::splat(8),
        y0: 0.0,
    };
    let over_the_column = |i: u32| (2..6).contains(&i);
    let mut top = Vec::with_capacity(64);
    let mut snow = Vec::with_capacity(64);
    for j in 0..grid.size.y {
        for i in 0..grid.size.x {
            let column = over_the_column(i) && over_the_column(j);
            top.push(if column { 2.0_f32 } else { 0.0 });
            snow.push(if column { 0.5_f32 } else { 0.0 });
        }
    }
    SnowyField::new(
        Arc::new(FlushVolume),
        0.5,
        top.into(),
        grid,
        snow.into(),
        grid,
    )
}

/// The wrapped field's gradient at a flush seam, passed through by `SnowyField`.
#[test]
fn a_flush_seam_under_snow_carries_the_wrapped_fields_gradient() {
    // The premise: on the shared plane the field is zero, negative 1 cm either side of it, and a
    // central difference of it is exactly zero — what isomesh's marching cubes would normalise.
    let base = FlushVolume;
    let step = 0.01;
    let at = [0.0, 0.0, 0.0];
    assert_eq!(base.sample(at), 0.0, "the seam is the zero level set");
    assert!(base.sample([0.0, step, 0.0]) < 0.0, "solid just above it");
    assert!(base.sample([0.0, -step, 0.0]) < 0.0, "solid just below it");
    let difference =
        (base.sample([0.0, step, 0.0]) - base.sample([0.0, -step, 0.0])) / (2.0 * step);
    assert_eq!(difference, 0.0, "the central difference is exactly zero");

    let field = snowy_field();
    let g = field.gradient(at);
    let length = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
    assert!(
        (length - 1.0).abs() < 1e-4,
        "a unit gradient at the seam: {g:?}"
    );
    assert!(
        g[1] > 0.9,
        "the ground's own normal, not the seam's zero: {g:?}"
    );
}

/// Meshing the wrapped field at the seam: every vertex has a unit normal.
///
/// Before `SnowyField` passes the wrapped gradient through, marching cubes' own central difference
/// is zero at every vertex it places on the flush seam and its debug assertion fires.
#[test]
fn every_vertex_of_a_meshed_flush_seam_has_a_unit_normal() {
    let field = snowy_field();
    // Samples at `x, z = -2 .. 2` and `y = -1 .. 3` in half-metre steps: a sample plane lies
    // exactly on the seam at `y = 0`, and the snow's top at `y = 2.5` is inside the box.
    let shape = isomesh::RuntimeShape3::new([9, 9, 9]).expect("a valid shape");
    let mut mesh = MeshBuffer::<f32>::new();
    MarchingCubes::<f32>::new()
        .extract(&field, &shape, [-2.0, -1.0, -2.0], 0.5, &mut mesh)
        .expect("the field meshes");

    assert!(
        !mesh.positions.is_empty(),
        "the seam mesh has vertices at all"
    );
    let on_the_seam = mesh.positions.iter().filter(|p| p[1].abs() < 1e-6).count();
    assert!(
        on_the_seam > 0,
        "vertices land on the flush plane (otherwise this test proves nothing about it)"
    );
    for (vertex, n) in mesh.normals.iter().enumerate() {
        assert!(
            n.iter().all(|c| c.is_finite()),
            "vertex {vertex} at {:?} has a finite normal: {n:?}",
            mesh.positions[vertex]
        );
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        assert!(
            (length - 1.0).abs() < 1e-4,
            "vertex {vertex} at {:?} has a unit normal, got length {length}: {n:?}",
            mesh.positions[vertex]
        );
    }
}
