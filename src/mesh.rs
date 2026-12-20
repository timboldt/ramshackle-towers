//! Core geometry types: world-space triangle soup grouped into pieces, plus 3D annotation lines.
//!
//! Triangles are stored by value, so transforming one never affects another.
//! Every triangle must face outward (see [`orient`]): silhouette and shadow tests rely on it.

use glam::{DMat4, DVec3};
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
    Earth,
}

impl Mat {
    pub const ALL: [Mat; 6] = [Mat::Stone, Mat::Plank, Mat::Roof, Mat::Rock, Mat::Timber, Mat::Earth];
}

/// What a piece is, for the grammar (e.g. roofs can be removed, stilts are not landing surfaces).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Rock,
    Body,
    Roof,
    Stilt,
    Chimney,
    Balcony,
    /// Crag stairs, ramps, landings and piers.
    Stair,
    /// Crag retaining walls and parapets.
    Wall,
    /// Soil banked behind crag stairs.
    Fill,
}

/// A solid made of triangles.
#[derive(Clone, Debug)]
pub struct Piece {
    pub tris: Vec<Tri>,
    pub mat: Mat,
    pub kind: Kind,
}

impl Piece {
    pub fn new(tris: Vec<Tri>, mat: Mat, kind: Kind) -> Self {
        Piece { tris, mat, kind }
    }
}

/// Annotation line categories, each a template layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Cat {
    /// Cross-contours: floor lines, rings, rock strata.
    Contour,
    /// Windows, doors, rails.
    Detail,
    /// Where two solids meet and neither mesh has an edge (soil against rock): drawn with the
    /// visible edges.
    Edge,
}

/// A 3D polyline drawn on (just off) a surface.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub cat: Cat,
    pub pts: Vec<DVec3>,
}

/// Unnormalized normal (a→b × a→c); its length is twice the triangle's area.
pub fn tri_normal(t: &Tri) -> DVec3 {
    (t[1] - t[0]).cross(t[2] - t[0])
}

pub fn centroid(t: &Tri) -> DVec3 {
    (t[0] + t[1] + t[2]) / 3.0
}

/// Flip `t` if needed so its normal points away from `inside`.
pub fn orient(t: Tri, inside: DVec3) -> Tri {
    if tri_normal(&t).dot(centroid(&t) - inside) < 0.0 { [t[0], t[2], t[1]] } else { t }
}

/// Push quad a-b-c-d (in order around its rim) as two triangles facing away from `inside`.
pub fn quad(out: &mut Vec<Tri>, a: DVec3, b: DVec3, c: DVec3, d: DVec3, inside: DVec3) {
    out.push(orient([a, b, c], inside));
    out.push(orient([a, c, d], inside));
}

pub fn transform_tris(tris: &mut [Tri], m: &DMat4) {
    for t in tris {
        for p in t {
            *p = m.transform_point3(*p);
        }
    }
}

pub fn transform_pts(pts: &mut [DVec3], m: &DMat4) {
    for p in pts {
        *p = m.transform_point3(*p);
    }
}

/// The renderable result: what the page draws.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub pieces: Vec<Piece>,
    pub lines: Vec<Line>,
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

    /// Every triangle of every piece, in piece order.
    pub fn tris(&self) -> Vec<Tri> {
        self.pieces.iter().flat_map(|p| p.tris.iter().copied()).collect()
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
    pub lines: Vec<Line>,
    /// Crease edges as flat segment pairs (x0 y0 z0 x1 y1 z1 ...), for the "show edges" preview.
    pub edges: Vec<f32>,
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
        let edges = s
            .pieces
            .iter()
            .flat_map(|p| crate::edges::edges(&p.tris).crease)
            .flatten()
            .flat_map(|v| [v.x as f32, v.y as f32, v.z as f32])
            .collect();
        SceneJson { meshes, lines: s.lines.clone(), edges, sphere: (c.to_array(), r) }
    }
}
