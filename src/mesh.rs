//! Core geometry types: world-space triangle soup grouped into pieces, plus 3D annotation lines.

use glam::DVec3;
use serde::Serialize;

/// One triangle, counter-clockwise when seen from outside (normal points outward).
pub type Tri = [DVec3; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mat {
    Stone,
    Plank,
    Roof,
    Rock,
    Timber,
}

impl Mat {
    pub const ALL: [Mat; 5] = [Mat::Stone, Mat::Plank, Mat::Roof, Mat::Rock, Mat::Timber];
}

/// A solid made of triangles, with a material for display and a kind for the grammar.
#[derive(Clone, Debug)]
pub struct Piece {
    pub tris: Vec<Tri>,
    pub mat: Mat,
}

/// The renderable result: what the page draws.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub pieces: Vec<Piece>,
}

impl Scene {
    pub fn bounds(&self) -> (DVec3, DVec3) {
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for p in self.pieces.iter().flat_map(|pc| pc.tris.iter().flatten()) {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        (lo, hi)
    }

    /// Bounding sphere of the bounding box, used to frame the camera.
    pub fn sphere(&self) -> (DVec3, f64) {
        let (lo, hi) = self.bounds();
        if !lo.is_finite() {
            return (DVec3::ZERO, 1.0);
        }
        ((lo + hi) / 2.0, (hi - lo).length() / 2.0)
    }
}

/// Wire format for the page: one flat f32 position buffer per material.
#[derive(Serialize)]
pub struct MeshJson {
    pub mat: Mat,
    pub positions: Vec<f32>,
}

#[derive(Serialize)]
pub struct SceneJson {
    pub meshes: Vec<MeshJson>,
    pub sphere: ([f64; 3], f64),
}

impl From<&Scene> for SceneJson {
    fn from(s: &Scene) -> Self {
        let meshes = Mat::ALL
            .iter()
            .filter_map(|&mat| {
                let positions: Vec<f32> = s
                    .pieces
                    .iter()
                    .filter(|p| p.mat == mat)
                    .flat_map(|p| p.tris.iter().flatten())
                    .flat_map(|v| [v.x as f32, v.y as f32, v.z as f32])
                    .collect();
                (!positions.is_empty()).then_some(MeshJson { mat, positions })
            })
            .collect();
        let (c, r) = s.sphere();
        SceneJson { meshes, sphere: (c.to_array(), r) }
    }
}
