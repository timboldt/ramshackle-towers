//! Primitive solids, built in local space (y up, base on y = 0 unless noted) and returned as
//! outward-facing triangle soup. Callers place them with [`crate::mesh::transform_tris`].

use std::f64::consts::TAU;

use glam::{DVec2, DVec3};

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

/// Upright prism over the convex plan polygon `poly` (x, z), from y = `y0` up to `y1`. Built in
/// place (world space); any winding of `poly` works.
pub fn prism(poly: &[DVec2], y0: f64, y1: f64) -> Vec<Tri> {
    let n = poly.len();
    let c = poly.iter().copied().sum::<DVec2>() / n as f64;
    let inside = v(c.x, (y0 + y1) / 2.0, c.y);
    let at = |p: DVec2, y: f64| v(p.x, y, p.y);
    let mut out = Vec::with_capacity(4 * n);
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        quad(&mut out, at(a, y0), at(b, y0), at(b, y1), at(a, y1), inside);
    }
    for i in 1..n - 1 {
        for y in [y0, y1] {
            out.push(orient([at(poly[0], y), at(poly[i], y), at(poly[i + 1], y)], inside));
        }
    }
    out
}

/// Sloped block: rises from (0, 0) to (`run`, `rise`) along +x, `w` wide in z (centred), with
/// its underside `drop` below the low end (0 gives a wedge whose underside is y = 0).
pub fn wedge(run: f64, rise: f64, w: f64, drop: f64) -> Vec<Tri> {
    let hz = w / 2.0;
    let mut prof = vec![(0.0, 0.0), (run, rise), (run, -drop)];
    if drop > 0.0 {
        prof.push((0.0, -drop));
    }
    let cx = prof.iter().map(|p| p.0).sum::<f64>() / prof.len() as f64;
    let cy = prof.iter().map(|p| p.1).sum::<f64>() / prof.len() as f64;
    let inside = v(cx, cy, 0.0);
    let mut out = Vec::new();
    let m = prof.len();
    for i in 0..m {
        let (a, b) = (prof[i], prof[(i + 1) % m]);
        quad(&mut out, v(a.0, a.1, -hz), v(b.0, b.1, -hz), v(b.0, b.1, hz), v(a.0, a.1, hz), inside);
    }
    for i in 1..m - 1 {
        for z in [-hz, hz] {
            out.push(orient([v(prof[0].0, prof[0].1, z), v(prof[i].0, prof[i].1, z), v(prof[i + 1].0, prof[i + 1].1, z)], inside));
        }
    }
    out
}

/// [`quad`], leaving out triangles with a repeated corner (where a profile meets its base).
fn quad_nz(out: &mut Vec<Tri>, a: DVec3, b: DVec3, c: DVec3, d: DVec3, inside: DVec3) {
    for t in [[a, b, c], [a, c, d]] {
        if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
            out.push(orient(t, inside));
        }
    }
}

/// A straight run of stair flights and landings as one solid: the top follows `profile` (points
/// (x, y) with x increasing, flights as slopes and landings as level stretches), the underside is
/// y = `base`, and it is `w` wide in z (centred). One solid, so a run draws as a single slab
/// rather than a block per flight; treads are drawn as lines by the caller (plan decision 8).
pub fn stair_run(profile: &[(f64, f64)], w: f64, base: f64) -> Vec<Tri> {
    let hz = w / 2.0;
    let mut out = Vec::new();
    let m = profile.len();
    let (x0, x1) = (profile[0].0, profile[m - 1].0);
    let mid = profile.iter().map(|p| p.1).sum::<f64>() / m as f64;
    // Each strip below one profile segment: its own inside point, so a strip's faces face out of it.
    for i in 0..m - 1 {
        let ((xa, ya), (xb, yb)) = (profile[i], profile[i + 1]);
        let inside = v((xa + xb) / 2.0, (base + (ya + yb) / 2.0) / 2.0, 0.0);
        quad_nz(&mut out, v(xa, ya, -hz), v(xb, yb, -hz), v(xb, yb, hz), v(xa, ya, hz), inside);
        quad_nz(&mut out, v(xa, base, -hz), v(xb, base, -hz), v(xb, base, hz), v(xa, base, hz), inside);
        for z in [-hz, hz] {
            quad_nz(&mut out, v(xa, base, z), v(xb, base, z), v(xb, yb, z), v(xa, ya, z), inside);
        }
    }
    let inside = v((x0 + x1) / 2.0, (base + mid) / 2.0, 0.0);
    for (x, y) in [profile[0], profile[m - 1]] {
        quad_nz(&mut out, v(x, base, -hz), v(x, base, hz), v(x, y, hz), v(x, y, -hz), inside);
    }
    out
}

/// Tread lines across a flight from (x0, y0) to (x1, y1) in a [`stair_run`]'s frame, `w` wide:
/// a few, not one per step.
pub fn tread_lines(x0: f64, y0: f64, x1: f64, y1: f64, w: f64, risers: usize) -> Vec<Vec<DVec3>> {
    let n = (risers / 5).clamp(1, 4);
    let lift = DVec3::new(-(y1 - y0), x1 - x0, 0.0).normalize() * 0.03;
    (1..=n)
        .map(|i| {
            let f = i as f64 / (n + 1) as f64;
            let (x, y) = (x0 + (x1 - x0) * f, y0 + (y1 - y0) * f);
            vec![v(x, y, -w / 2.0) + lift, v(x, y, w / 2.0) + lift]
        })
        .collect()
}

/// A ramp: the same sloped block as a stair, with no tread lines.
pub fn ramp(run: f64, rise: f64, w: f64, drop: f64) -> Vec<Tri> {
    wedge(run, rise, w, drop)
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

    fn prism_area(p: &[DVec2]) -> f64 {
        (0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum::<f64>().abs() / 2.0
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
        // Stair and ramp: trapezoid profile run*drop + run*rise/2, times width; or a bare wedge.
        // A flight, a landing and a flight over a base 1 below the start.
        let prof = [(0.0, 0.0), (2.0, 1.0), (3.0, 1.0), (5.0, 2.0)];
        check("stair run", stair_run(&prof, 1.5, -1.0), (2.0 * 1.5 + 1.0 * 2.0 + 2.0 * 2.5) * 1.5);
        check("ramp", ramp(10.0, 2.0, 3.0, 0.0), 10.0 * 3.0);
        let quad = [DVec2::new(0.0, 0.0), DVec2::new(3.0, 0.0), DVec2::new(3.0, 2.0), DVec2::new(1.0, 2.5)];
        check("prism", prism(&quad, -1.0, 1.0), prism_area(&quad) * 2.0);
        let rev: Vec<DVec2> = quad.iter().rev().copied().collect();
        check("prism reversed", prism(&rev, -1.0, 1.0), prism_area(&quad) * 2.0);
        // Hip: prism minus two corner pyramids; just require closed and positive.
        let (h, _) = roof(4.0, 2.0, 1.0, 1.0, true, 0.0);
        assert_closed(&h);
        assert!(signed_volume(&h) > 0.0);
    }
}
