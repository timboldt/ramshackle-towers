//! Soil banked behind the stairs: the innermost leg of each climb holds back a fill that reaches
//! from its inner side into the rock, so a stair reads as a retaining wall rather than a slab
//! standing clear of the face. The bank's top is one smooth slope per leg, below the treads
//! (the caller works out its heights).
//!
//! The fill runs into the rock and the walls, and the template only draws mesh edges, so the
//! lines where its top meets them are computed here ([`edges`]).

use glam::{DMat4, DVec2, DVec3};

use crate::mesh::{Cat, Line, Tri, transform_tris};
use crate::prims;

pub struct Fill {
    pub tris: Vec<Tri>,
    /// Its top surface, as convex planar polygons in world space.
    pub tops: Vec<Vec<DVec3>>,
}

/// `profile` clamped to stay above `base`, with a vertex where it meets `base`.
fn clamped(profile: &[(f64, f64)], base: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (i, &(x, y)) in profile.iter().enumerate() {
        if i > 0 {
            let (px, py) = profile[i - 1];
            if (py - base) * (y - base) < 0.0 {
                let f = (base - py) / (y - py);
                out.push((px + (x - px) * f, base));
            }
        }
        out.push((x, y.max(base)));
    }
    out.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9);
    // No zero-height stretches at the ends: the solid starts where the fill does.
    let flat = |a: (f64, f64), b: (f64, f64)| a.1 <= base + 1e-12 && b.1 <= base + 1e-12;
    while out.len() >= 2 && flat(out[0], out[1]) {
        out.remove(0);
    }
    while out.len() >= 2 && flat(out[out.len() - 2], out[out.len() - 1]) {
        out.pop();
    }
    out
}

/// Fill behind a straight stair run built in frame `m` (x along the run, z across it; the stair
/// spans z in ±`w`/2), on the side `side` (±1, in z) toward the face, `depth` deep, with its top
/// along `profile` (x, height) wherever that is above `base`.
pub fn behind_run(profile: &[(f64, f64)], base: f64, w: f64, side: f64, depth: f64, m: &DMat4) -> Option<Fill> {
    let prof = clamped(profile, base);
    if prof.len() < 2 || prof.iter().all(|p| p.1 <= base + 1e-9) {
        return None;
    }
    let zc = side * (w / 2.0 + depth / 2.0);
    let mut tris = prims::stair_run(&prof, depth, base);
    tris.iter_mut().flatten().for_each(|p| p.z += zc);
    transform_tris(&mut tris, m);
    let (z_in, z_back) = (side * w / 2.0, side * (w / 2.0 + depth));
    let tops = prof
        .windows(2)
        .filter(|s| s[0].1.max(s[1].1) > base + 1e-9)
        .map(|s| {
            let ((xa, ya), (xb, yb)) = (s[0], s[1]);
            [(xa, ya, z_in), (xb, yb, z_in), (xb, yb, z_back), (xa, ya, z_back)].iter().map(|&(x, y, z)| m.transform_point3(DVec3::new(x, y, z))).collect()
        })
        .collect();
    Some(Fill { tris, tops })
}

/// Fill behind a landing block (convex plan polygon), with its top at `top`: the block pushed
/// `depth` toward the crag's centre.
pub fn behind_block(poly: &[DVec2], base: f64, top: f64, depth: f64, hull: impl Fn(Vec<DVec2>) -> Vec<DVec2>) -> Option<Fill> {
    if top <= base + 1e-9 {
        return None;
    }
    let mut pts = poly.to_vec();
    pts.extend(poly.iter().map(|p| *p - p.normalize_or_zero() * depth));
    let foot = hull(pts);
    let tops = vec![foot.iter().map(|p| DVec3::new(p.x, top, p.y)).collect()];
    Some(Fill { tris: prims::prism(&foot, base, top), tops })
}

/// Lines where the fills' tops meet the `others` (rock, walls, stairs), lifted a little so the
/// depth test keeps them.
pub fn edges(fills: &[Fill], others: &[&[Tri]]) -> Vec<Line> {
    let mut out = Vec::new();
    for f in fills {
        for top in &f.tops {
            let n = (top[1] - top[0]).cross(top[2] - top[0]).normalize_or_zero();
            if n == DVec3::ZERO {
                continue;
            }
            let (lo, hi) = top.iter().fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(a, b), p| (a.min(*p), b.max(*p)));
            for t in others.iter().flat_map(|o| o.iter()) {
                let (tl, th) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
                if tl.cmpgt(hi + 1e-6).any() || th.cmplt(lo - 1e-6).any() {
                    continue;
                }
                if let Some((a, b)) = cut(t, top[0], n).and_then(|(a, b)| clip(a, b, top, n))
                    && a.distance(b) > 1e-3
                {
                    let lift = DVec3::Y * 0.02;
                    out.push(Line { cat: Cat::Edge, pts: vec![a + lift, b + lift] });
                }
            }
        }
    }
    out
}

/// Where triangle `t` crosses the plane through `o` with normal `n`.
fn cut(t: &Tri, o: DVec3, n: DVec3) -> Option<(DVec3, DVec3)> {
    let d = t.map(|p| (p - o).dot(n));
    let mut pts = Vec::new();
    for i in 0..3 {
        let j = (i + 1) % 3;
        if (d[i] > 0.0) != (d[j] > 0.0) && (d[i] - d[j]).abs() > 1e-12 {
            let f = d[i] / (d[i] - d[j]);
            pts.push(t[i] + (t[j] - t[i]) * f);
        }
    }
    if pts.len() == 2 { Some((pts[0], pts[1])) } else { None }
}

/// Segment ab clipped to the convex polygon `poly` (in the plane with normal `n`).
fn clip(a: DVec3, b: DVec3, poly: &[DVec3], n: DVec3) -> Option<(DVec3, DVec3)> {
    let c = poly.iter().copied().sum::<DVec3>() / poly.len() as f64;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let d = b - a;
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let mut m = n.cross(q - p);
        if m.dot(c - p) < 0.0 {
            m = -m;
        }
        // Inside where m·(x - p) >= 0.
        let (num, den) = (m.dot(a - p), m.dot(d));
        if den.abs() < 1e-12 {
            if num < 0.0 {
                return None;
            }
        } else {
            let t = -num / den;
            if den > 0.0 { t0 = t0.max(t) } else { t1 = t1.min(t) }
        }
    }
    (t0 < t1).then(|| (a + d * t0, a + d * t1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamped_profile_meets_the_base() {
        let p = clamped(&[(0.0, -0.5), (1.0, 0.5), (2.0, 1.0)], 0.0);
        assert_eq!(p.len(), 3);
        assert!((p[0].0 - 0.5).abs() < 1e-12 && p[0].1 == 0.0);
        assert!((p[2].1 - 1.0).abs() < 1e-12);
    }

    #[test]
    fn clip_keeps_the_inside() {
        let sq: Vec<DVec3> = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].iter().map(|&(x, z)| DVec3::new(x, 0.0, z)).collect();
        let (a, b) = clip(DVec3::new(-1.0, 0.0, 0.5), DVec3::new(2.0, 0.0, 0.5), &sq, DVec3::Y).unwrap();
        assert!(a.distance(DVec3::new(0.0, 0.0, 0.5)) < 1e-12 && b.distance(DVec3::new(1.0, 0.0, 0.5)) < 1e-12);
        assert!(clip(DVec3::new(-1.0, 0.0, 2.0), DVec3::new(2.0, 0.0, 2.0), &sq, DVec3::Y).is_none());
    }
}
