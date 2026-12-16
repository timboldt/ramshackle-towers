//! Primitive solids, built in local space (y up, base on y = 0 unless noted) and returned as
//! outward-facing triangle soup. Callers place them with [`crate::mesh::transform_tris`].

use std::f64::consts::TAU;

use glam::DVec3;

use crate::mesh::{Tri, orient, quad};

const fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Box `2*hx` × `h` × `2*hz`, centred on the y axis, from y = 0 up to y = `h`.
pub fn cuboid(hx: f64, h: f64, hz: f64) -> Vec<Tri> {
    let c = |i: usize| v(if i & 1 == 0 { -hx } else { hx }, if i & 4 == 0 { 0.0 } else { h }, if i & 2 == 0 { -hz } else { hz });
    let inside = v(0.0, h / 2.0, 0.0);
    let mut out = Vec::with_capacity(12);
    for [a, b, cc, d] in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] {
        quad(&mut out, c(a), c(b), c(cc), c(d), inside);
    }
    out
}

/// Closed ring of `n` points of radius `r` at height `y` (first point repeated at the end).
pub fn ring_pts(r: f64, y: f64, n: usize) -> Vec<DVec3> {
    (0..=n).map(|i| {
        let t = i as f64 / n as f64 * TAU;
        v(t.cos() * r, y, t.sin() * r)
    }).collect()
}

/// Closed rectangle outline at height `y`.
pub fn rect_xz(hx: f64, hz: f64, y: f64) -> Vec<DVec3> {
    vec![v(-hx, y, -hz), v(hx, y, -hz), v(hx, y, hz), v(-hx, y, hz), v(-hx, y, -hz)]
}

/// Capped cylinder of radius `r` from y = 0 to `h`, with `n` sides.
pub fn cylinder(r: f64, h: f64, n: usize) -> Vec<Tri> {
    let lo = ring_pts(r, 0.0, n);
    let hi = ring_pts(r, h, n);
    let inside = v(0.0, h / 2.0, 0.0);
    let (cb, ct) = (v(0.0, 0.0, 0.0), v(0.0, h, 0.0));
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        quad(&mut out, lo[i], lo[i + 1], hi[i + 1], hi[i], inside);
        out.push(orient([cb, lo[i], lo[i + 1]], inside));
        out.push(orient([ct, hi[i], hi[i + 1]], inside));
    }
    out
}

/// Cone with base radius `r` at height `y0` and apex at `y0 + h`.
pub fn cone(r: f64, y0: f64, h: f64, n: usize) -> Vec<Tri> {
    let base = ring_pts(r, y0, n);
    let (apex, cb) = (v(0.0, y0 + h, 0.0), v(0.0, y0, 0.0));
    let inside = v(0.0, y0 + h / 4.0, 0.0);
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        out.push(orient([apex, base[i], base[i + 1]], inside));
        out.push(orient([cb, base[i], base[i + 1]], inside));
    }
    out
}

/// Gable (or hip) roof over a `w` × `d` footprint whose eaves sit at height `y`,
/// overhanging by `eave` on every side. The ridge runs along the longer side.
/// Returns the triangles and the roof's rise above the eaves.
pub fn roof(w: f64, d: f64, y: f64, pitch: f64, hip: bool, eave: f64) -> (Vec<Tri>, f64) {
    let swap = d > w;
    let (hw, hd) = if swap { (d / 2.0 + eave, w / 2.0 + eave) } else { (w / 2.0 + eave, d / 2.0 + eave) };
    let rise = pitch * hd;
    let (a, b, c, e) = (v(-hw, y, -hd), v(hw, y, -hd), v(hw, y, hd), v(-hw, y, hd));
    // A hip roof pulls the ridge ends in by the half-depth; keep a tiny ridge so faces stay non-degenerate.
    let (x1, x2) = if hip { ((-hw + hd).min(-0.001), (hw - hd).max(0.001)) } else { (-hw, hw) };
    let (r1, r2) = (v(x1, y + rise, 0.0), v(x2, y + rise, 0.0));
    let inside = v(0.0, y + rise * 0.3, 0.0);
    let mut out = Vec::with_capacity(8);
    quad(&mut out, e, c, r2, r1, inside);
    quad(&mut out, a, r1, r2, b, inside);
    out.push(orient([a, e, r1], inside));
    out.push(orient([b, r2, c], inside));
    quad(&mut out, a, b, c, e, inside);
    if swap {
        // Rotate 90° about y so the ridge runs along z. Orientation is preserved by rotation.
        for t in &mut out {
            for p in t {
                *p = v(p.z, p.y, -p.x);
            }
        }
    }
    (out, rise)
}

/// Square timber of side `t` running from `p` to `q` (world space).
pub fn beam(p: DVec3, q: DVec3, t: f64) -> Vec<Tri> {
    let d = q - p;
    let dir = d.normalize_or(DVec3::Y);
    let u = dir.any_orthonormal_vector() * (t / 2.0);
    let w = dir.cross(u);
    let ring = |o: DVec3| [o - u - w, o + u - w, o + u + w, o - u + w];
    let (lo, hi) = (ring(p), ring(q));
    let inside = (p + q) / 2.0;
    let mut out = Vec::with_capacity(12);
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad(&mut out, lo[i], lo[j], hi[j], hi[i], inside);
    }
    quad(&mut out, lo[0], lo[1], lo[2], lo[3], inside);
    quad(&mut out, hi[0], hi[1], hi[2], hi[3], inside);
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;

    use glam::{DMat4, DQuat};

    use super::*;
    use crate::mesh::transform_tris;

    pub fn signed_volume(tris: &[Tri]) -> f64 {
        tris.iter().map(|t| t[0].dot(t[1].cross(t[2]))).sum::<f64>() / 6.0
    }

    /// Every directed edge a→b must be matched by exactly one b→a: closed and consistently wound.
    pub fn assert_closed(tris: &[Tri]) {
        let key = |p: DVec3| ((p.x * 1e6).round() as i64, (p.y * 1e6).round() as i64, (p.z * 1e6).round() as i64);
        let mut count: HashMap<_, i32> = HashMap::new();
        for t in tris {
            for i in 0..3 {
                *count.entry((key(t[i]), key(t[(i + 1) % 3]))).or_default() += 1;
            }
        }
        for (&(a, b), &n) in &count {
            assert_eq!(n, 1, "directed edge used {n} times");
            assert_eq!(count.get(&(b, a)), Some(&1), "edge without a twin");
        }
    }

    fn check(name: &str, tris: Vec<Tri>, volume: f64) {
        let m = DMat4::from_rotation_translation(DQuat::from_euler(glam::EulerRot::YXZ, 0.7, 0.1, -0.2), v(3.0, 1.0, -2.0));
        let mut moved = tris.clone();
        transform_tris(&mut moved, &m);
        for t in [&tris, &moved] {
            assert_closed(t);
            let vol = signed_volume(t);
            assert!((vol - volume).abs() < volume * 0.02 + 1e-9, "{name}: volume {vol}, expected {volume}");
        }
    }

    #[test]
    fn primitives_are_closed_and_outward() {
        check("cuboid", cuboid(1.0, 2.0, 0.5), 4.0);
        // A 64-gon is within 0.2% of the circle's area.
        check("cylinder", cylinder(1.0, 2.0, 64), std::f64::consts::PI * 2.0);
        check("cone", cone(1.0, 0.5, 3.0, 64), std::f64::consts::PI);
        check("beam", beam(v(0.0, 0.0, 0.0), v(1.0, 2.0, 2.0), 0.1), 0.01 * 3.0);
        // Gable prism: triangle area (2*hd*rise/2) × length 2*hw.
        let (g, rise) = roof(4.0, 2.0, 1.0, 1.0, false, 0.0);
        assert_eq!(rise, 1.0);
        check("gable", g, 4.0);
        let (g, _) = roof(2.0, 4.0, 1.0, 1.0, false, 0.0);
        check("gable swapped", g, 4.0);
        // Hip: prism minus two corner pyramids; just require closed and positive.
        let (h, _) = roof(4.0, 2.0, 1.0, 1.0, true, 0.0);
        assert_closed(&h);
        assert!(signed_volume(&h) > 0.0);
    }
}
