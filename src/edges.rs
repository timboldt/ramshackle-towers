//! Edge extraction from triangle soup.
//!
//! Crease edges (sharp dihedral angle, or open/non-manifold) are drawn from every viewpoint.
//! Smooth edges (e.g. between cylinder facets) are drawn only where they are silhouettes, which
//! depends on the camera, so they keep both face normals.

use std::collections::HashMap;

use glam::DVec3;

use crate::mesh::{Tri, tri_normal};

/// Faces meeting at more than this angle form a crease.
const CREASE_DEG: f64 = 25.0;
/// Vertices closer than 1/QUANT units are treated as the same point.
const QUANT: f64 = 1e4;

#[derive(Clone, Copy, Debug)]
pub struct SmoothEdge {
    pub a: DVec3,
    pub b: DVec3,
    /// Unit normals of the two faces.
    pub n: [DVec3; 2],
}

impl SmoothEdge {
    /// True if one face looks toward `eye` and the other away: the edge is on the outline.
    pub fn is_silhouette(&self, eye: DVec3) -> bool {
        let to_eye = eye - self.a;
        (self.n[0].dot(to_eye) > 0.0) != (self.n[1].dot(to_eye) > 0.0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Edges {
    pub crease: Vec<[DVec3; 2]>,
    pub smooth: Vec<SmoothEdge>,
}

pub fn edges(tris: &[Tri]) -> Edges {
    type Key = (i64, i64, i64);
    let key = |p: DVec3| -> Key { ((p.x * QUANT).round() as i64, (p.y * QUANT).round() as i64, (p.z * QUANT).round() as i64) };
    let mut map: HashMap<(Key, Key), (DVec3, DVec3, Vec<DVec3>)> = HashMap::new();
    for t in tris {
        let n = tri_normal(t);
        if n.length_squared() < 1e-20 {
            continue; // degenerate
        }
        let n = n.normalize();
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let (ka, kb) = (key(a), key(b));
            if ka == kb {
                continue;
            }
            let k = if ka < kb { (ka, kb) } else { (kb, ka) };
            map.entry(k).or_insert_with(|| (a, b, Vec::new())).2.push(n);
        }
    }
    let cos_crease = CREASE_DEG.to_radians().cos();
    let mut out = Edges::default();
    // Sort for deterministic output order (HashMap iteration order is random).
    let mut entries: Vec<_> = map.into_iter().collect();
    entries.sort_by_key(|(k, _)| *k);
    for (_, (a, b, ns)) in entries {
        if ns.len() != 2 {
            out.crease.push([a, b]);
            continue;
        }
        let d = ns[0].dot(ns[1]);
        if d < cos_crease {
            out.crease.push([a, b]);
        } else if d < 0.99999 {
            out.smooth.push(SmoothEdge { a, b, n: [ns[0], ns[1]] });
        } // else coplanar (a quad's diagonal): never drawn
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prims::{cuboid, cylinder};

    #[test]
    fn cube_has_twelve_creases() {
        let e = edges(&cuboid(1.0, 1.0, 1.0));
        assert_eq!(e.crease.len(), 12);
        assert!(e.smooth.is_empty());
    }

    #[test]
    fn cylinder_sides_are_smooth_rims_are_creases() {
        let e = edges(&cylinder(1.0, 2.0, 24));
        assert_eq!(e.crease.len(), 48); // two rims
        assert_eq!(e.smooth.len(), 24); // vertical seams between facets
        // Seen from far along +x, the seams near ±z are the silhouette.
        let sil: Vec<_> = e.smooth.iter().filter(|s| s.is_silhouette(DVec3::new(100.0, 1.0, 0.0))).collect();
        assert_eq!(sil.len(), 2);
        assert!(sil.iter().all(|s| s.a.z.abs() > 0.9));
    }
}
