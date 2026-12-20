//! Collision (oriented boxes) and support queries (rays against triangle soup).

use glam::{DMat4, DVec3};

use crate::mesh::{Piece, Tri, tri_normal};

/// Oriented bounding box.
#[derive(Clone, Copy, Debug)]
pub struct Obb {
    pub center: DVec3,
    /// Unit axes.
    pub axes: [DVec3; 3],
    pub half: DVec3,
}

impl Obb {
    /// Box with the given local centre and half-extents, placed by rigid transform `m`.
    pub fn new(m: &DMat4, local_center: DVec3, half: DVec3) -> Self {
        let axes = [m.x_axis.truncate().normalize(), m.y_axis.truncate().normalize(), m.z_axis.truncate().normalize()];
        Obb { center: m.transform_point3(local_center), axes, half }
    }

    /// Separating-axis test: 3 + 3 face axes and 9 edge-pair axes.
    pub fn intersects(&self, o: &Obb) -> bool {
        let d = o.center - self.center;
        let mut candidates: Vec<DVec3> = Vec::with_capacity(15);
        candidates.extend(self.axes);
        candidates.extend(o.axes);
        for a in self.axes {
            for b in o.axes {
                let c = a.cross(b);
                // Parallel edges give a degenerate axis; the face axes already cover that case.
                if c.length_squared() > 1e-12 {
                    candidates.push(c.normalize());
                }
            }
        }
        candidates.iter().all(|&ax| {
            let ra: f64 = (0..3).map(|i| self.half[i] * self.axes[i].dot(ax).abs()).sum();
            let rb: f64 = (0..3).map(|i| o.half[i] * o.axes[i].dot(ax).abs()).sum();
            d.dot(ax).abs() <= ra + rb
        })
    }
}

/// Ray parameter `t` where the ray hits the triangle's front face, if it does.
/// Möller–Trumbore; back faces are ignored, so rays pass out of solids they start inside.
pub fn ray_tri(origin: DVec3, dir: DVec3, t: &Tri) -> Option<f64> {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    if tri_normal(t).dot(dir) >= 0.0 {
        return None;
    }
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = origin - t[0];
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = e2.dot(q) * inv;
    (dist > 0.0).then_some(dist)
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// Distance along the (unit) ray direction.
    pub t: f64,
    pub point: DVec3,
    pub piece: usize,
}

/// Nearest front-face hit within `far` among pieces for which `accept(index, piece)` is true.
/// `dir` must be unit length so that `t` is a distance.
pub fn nearest(origin: DVec3, dir: DVec3, far: f64, pieces: &[Piece], accept: impl Fn(usize, &Piece) -> bool) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    for (i, pc) in pieces.iter().enumerate() {
        if !accept(i, pc) {
            continue;
        }
        for tri in &pc.tris {
            if let Some(t) = ray_tri(origin, dir, tri)
                && t <= far
                && best.is_none_or(|b| t < b.t)
            {
                best = Some(Hit { t, point: origin + dir * t, piece: i });
            }
        }
    }
    best
}

/// Is `p` inside the closed mesh `tris`? Counts crossings of a ray from `p` (either face; its
/// direction is skewed so it rarely runs along an edge).
pub fn inside(p: DVec3, tris: &[Tri]) -> bool {
    let dir = DVec3::new(0.0123, 1.0, 0.0371).normalize();
    let mut n = 0;
    for t in tris {
        let flipped = [t[0], t[2], t[1]];
        if ray_tri(p, dir, t).is_some() || ray_tri(p, dir, &flipped).is_some() {
            n += 1;
        }
    }
    n % 2 == 1
}

/// Where triangle `t` crosses the plane through `o` with unit normal `n`: only if it has corners
/// strictly on both sides, so a face resting on the plane, or touching it along an edge, does
/// not count.
fn plane_cut(t: &Tri, o: DVec3, n: DVec3) -> Option<(DVec3, DVec3)> {
    const EPS: f64 = 1e-9;
    let d = t.map(|p| (p - o).dot(n));
    if !(d.iter().any(|&x| x > EPS) && d.iter().any(|&x| x < -EPS)) {
        return None;
    }
    let mut pts = Vec::with_capacity(2);
    for i in 0..3 {
        let j = (i + 1) % 3;
        if d[i].abs() <= EPS {
            pts.push(t[i]);
        } else if d[j].abs() > EPS && (d[i] > 0.0) != (d[j] > 0.0) {
            pts.push(t[i] + (t[j] - t[i]) * (d[i] / (d[i] - d[j])));
        }
    }
    (pts.len() == 2).then(|| (pts[0], pts[1]))
}

/// The segment where triangles `a` and `b` cross, if they do. Coplanar and merely touching
/// triangles give none.
pub fn tri_tri(a: &Tri, b: &Tri) -> Option<[DVec3; 2]> {
    let (na, nb) = (tri_normal(a).normalize_or_zero(), tri_normal(b).normalize_or_zero());
    let dir = na.cross(nb);
    if dir.length_squared() < 1e-12 {
        return None;
    }
    let dir = dir.normalize();
    let sa = plane_cut(a, b[0], nb)?;
    let sb = plane_cut(b, a[0], na)?;
    // Both segments lie on the planes' common line: keep their overlap along it.
    let span = |s: (DVec3, DVec3)| {
        let (p, q) = (s.0.dot(dir), s.1.dot(dir));
        if p <= q { (p, q, s.0, s.1) } else { (q, p, s.1, s.0) }
    };
    let (a0, a1, pa, _) = span(sa);
    let (b0, b1, _, _) = span(sb);
    let (lo, hi) = (a0.max(b0), a1.min(b1));
    (hi - lo > 1e-6).then(|| [pa + dir * (lo - a0), pa + dir * (hi - a0)])
}

/// Lines where the surfaces of two solids cross: the template draws only mesh edges, so where
/// one solid runs into another (a wall into a tower) the junction has to be added as lines.
pub fn meet(a: &[Tri], b: &[Tri]) -> Vec<[DVec3; 2]> {
    let bbox = |t: &[Tri]| t.iter().flatten().fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(l, h), p| (l.min(*p), h.max(*p)));
    let tri_box = |t: &Tri| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
    let apart = |(l0, h0): (DVec3, DVec3), (l1, h1): (DVec3, DVec3)| l0.cmpgt(h1 + 1e-9).any() || l1.cmpgt(h0 + 1e-9).any();
    let (ba, bb) = (bbox(a), bbox(b));
    if apart(ba, bb) {
        return Vec::new();
    }
    let near_b: Vec<(&Tri, (DVec3, DVec3))> = b.iter().map(|t| (t, tri_box(t))).filter(|(_, bx)| !apart(*bx, ba)).collect();
    let mut out = Vec::new();
    for ta in a {
        let bx = tri_box(ta);
        if apart(bx, bb) {
            continue;
        }
        for (tb, bxb) in &near_b {
            if !apart(bx, *bxb)
                && let Some(s) = tri_tri(ta, tb)
            {
                out.push(s);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use glam::DQuat;

    use super::*;
    use crate::mesh::{Kind, Mat};
    use crate::prims::cuboid;

    fn obb(x: f64, z: f64, yaw: f64, half: f64) -> Obb {
        let m = DMat4::from_rotation_translation(DQuat::from_rotation_y(yaw), DVec3::new(x, 0.0, z));
        Obb::new(&m, DVec3::ZERO, DVec3::splat(half))
    }

    #[test]
    fn obb_overlap() {
        assert!(obb(0.0, 0.0, 0.0, 1.0).intersects(&obb(1.5, 0.0, 0.0, 1.0)));
        assert!(obb(0.0, 0.0, 0.0, 1.0).intersects(&obb(2.0, 0.0, 0.0, 1.0)), "touching counts");
        assert!(!obb(0.0, 0.0, 0.0, 1.0).intersects(&obb(2.1, 0.0, 0.0, 1.0)));
        // Rotated 45°, the corner reaches sqrt(2): overlaps at 2.3, clear at 2.5.
        let q = std::f64::consts::FRAC_PI_4;
        assert!(obb(0.0, 0.0, 0.0, 1.0).intersects(&obb(2.3, 0.0, q, 1.0)));
        assert!(!obb(0.0, 0.0, 0.0, 1.0).intersects(&obb(2.5, 0.0, q, 1.0)));
        // Diagonal neighbours whose AABBs would overlap but which are separated by an edge axis.
        assert!(!obb(0.0, 0.0, q, 1.0).intersects(&obb(1.5, 1.5, q, 1.0)));
    }

    #[test]
    fn meeting_solids() {
        // A bar through a box: four lines round each of the two places it crosses the box's faces.
        let bx = cuboid(1.0, 2.0, 1.0);
        let mut bar = cuboid(2.0, 0.5, 0.25);
        crate::mesh::transform_tris(&mut bar, &DMat4::from_translation(DVec3::new(0.0, 0.5, 0.0)));
        let segs = meet(&bx, &bar);
        let len: f64 = segs.iter().map(|s| s[0].distance(s[1])).sum();
        assert!((len - 2.0 * (2.0 * 0.5 + 2.0 * 0.5)).abs() < 1e-9, "junction length {len}");
        // A box resting on another meets it nowhere.
        let mut on = cuboid(0.5, 1.0, 0.5);
        crate::mesh::transform_tris(&mut on, &DMat4::from_translation(DVec3::new(0.0, 2.0, 0.0)));
        assert!(meet(&bx, &on).is_empty());
    }

    #[test]
    fn inside_a_solid() {
        let bx = cuboid(1.0, 2.0, 1.0);
        assert!(inside(DVec3::new(0.3, 1.0, -0.2), &bx));
        assert!(!inside(DVec3::new(0.3, 2.1, -0.2), &bx));
        assert!(!inside(DVec3::new(1.3, 1.0, 0.0), &bx));
    }

    #[test]
    fn rays() {
        let mut top = cuboid(1.0, 1.0, 1.0);
        crate::mesh::transform_tris(&mut top, &DMat4::from_translation(DVec3::new(0.0, -1.0, 0.0)));
        let mut high = cuboid(0.5, 0.5, 0.5);
        crate::mesh::transform_tris(&mut high, &DMat4::from_translation(DVec3::new(0.0, 1.0, 0.0)));
        let pieces = vec![Piece::new(top, Mat::Rock, Kind::Rock), Piece::new(high, Mat::Stone, Kind::Body)];
        let down = DVec3::NEG_Y;
        let h = nearest(DVec3::new(0.2, 5.0, 0.2), down, 10.0, &pieces, |_, _| true).unwrap();
        assert_eq!(h.piece, 1);
        assert!((h.t - 3.5).abs() < 1e-9);
        let h = nearest(DVec3::new(0.2, 5.0, 0.2), down, 10.0, &pieces, |i, _| i != 1).unwrap();
        assert!((h.point.y - 0.0).abs() < 1e-9);
        assert!(nearest(DVec3::new(0.2, 5.0, 0.2), down, 4.0, &pieces, |i, _| i != 1).is_none(), "beyond far");
        assert!(nearest(DVec3::new(3.0, 5.0, 0.0), down, 10.0, &pieces, |_, _| true).is_none(), "miss");
        // Starting inside the high box, the ray ignores its back faces and lands on the rock.
        let h = nearest(DVec3::new(0.0, 1.2, 0.0), down, 10.0, &pieces, |_, _| true).unwrap();
        assert_eq!(h.piece, 0);
    }
}
