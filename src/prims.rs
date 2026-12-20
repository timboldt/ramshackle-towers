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

/// Upright frustum with `n = rb.len()` sides at angles `ang` (increasing, within one turn): radius
/// `rb[i]` at y = 0 and `rt[i]` at y = `h`. Jagged radii make a rock pillar.
pub fn frustum(ang: &[f64], rb: &[f64], rt: &[f64], h: f64) -> Vec<Tri> {
    let n = ang.len();
    let at = |i: usize, r: f64, y: f64| v(ang[i % n].cos() * r, y, ang[i % n].sin() * r);
    let inside = v(0.0, h / 2.0, 0.0);
    let (cb, ct) = (v(0.0, 0.0, 0.0), v(0.0, h, 0.0));
    let mut out = Vec::with_capacity(4 * n);
    for i in 0..n {
        let j = (i + 1) % n;
        let (b0, b1, t0, t1) = (at(i, rb[i], 0.0), at(j, rb[j], 0.0), at(i, rt[i], h), at(j, rt[j], h));
        quad(&mut out, b0, b1, t1, t0, inside);
        out.push(orient([cb, b0, b1], inside));
        out.push(orient([ct, t0, t1], inside));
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

/// One solid span of a wall band in elevation: bottom and top heights at the band's two ends.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub lo: [f64; 2],
    pub hi: [f64; 2],
}

/// Push triangle `t` wound so its normal points along `n`.
fn facing(out: &mut Vec<Tri>, t: Tri, n: DVec3) {
    out.push(if crate::mesh::tri_normal(&t).dot(n) < 0.0 { [t[0], t[2], t[1]] } else { t });
}

/// A wall drawn in elevation and pushed through its thickness: x along the wall, y up, z from 0
/// (the front face) to `t` (the back face). Band `i` runs from `xs[i]` to `xs[i + 1]` and holds
/// `spans[i]`: disjoint, bottom to top, each with positive height at both ends, and never just
/// touching a span of a neighbouring band at a single height. Openings (arches, gaps) are where
/// a band has no span. Closed and outward even with openings through it.
pub fn elevation(xs: &[f64], spans: &[Vec<Span>], t: f64) -> Vec<Tri> {
    let mut out = Vec::new();
    let nb = spans.len();
    assert_eq!(xs.len(), nb + 1);
    // Heights at boundary i where some span starts or stops, from either side: every face that
    // meets the boundary is split there, so edges twin without T-junctions.
    let side = |i: usize| -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
        let left = if i > 0 { spans[i - 1].iter().map(|s| [s.lo[1], s.hi[1]]).collect() } else { vec![] };
        let right = if i < nb { spans[i].iter().map(|s| [s.lo[0], s.hi[0]]).collect() } else { vec![] };
        (left, right)
    };
    let splits: Vec<Vec<f64>> = (0..=nb)
        .map(|i| {
            let (l, r) = side(i);
            let mut ys: Vec<f64> = l.iter().chain(&r).flat_map(|s| [s[0], s[1]]).collect();
            ys.sort_by(f64::total_cmp);
            ys.dedup();
            ys
        })
        .collect();
    let p = |x: f64, y: f64, z: f64| v(x, y, z);
    for (i, band) in spans.iter().enumerate() {
        let (x0, x1) = (xs[i], xs[i + 1]);
        for s in band {
            let chain = |b: usize, lo: f64, hi: f64| -> Vec<f64> {
                let mut c = vec![lo];
                c.extend(splits[b].iter().copied().filter(|&y| y > lo && y < hi));
                c.push(hi);
                c
            };
            let (l, r) = (chain(i, s.lo[0], s.hi[0]), chain(i + 1, s.lo[1], s.hi[1]));
            // Front and back: zip the two vertical chains together.
            let (mut a, mut b) = (0, 0);
            let fl = |k: usize| (l[k] - l[0]) / (l[l.len() - 1] - l[0]);
            let fr = |k: usize| (r[k] - r[0]) / (r[r.len() - 1] - r[0]);
            while a + 1 < l.len() || b + 1 < r.len() {
                let tri2 = if b + 1 == r.len() || (a + 1 < l.len() && fl(a + 1) <= fr(b + 1)) {
                    a += 1;
                    [(x0, l[a - 1]), (x1, r[b]), (x0, l[a])]
                } else {
                    b += 1;
                    [(x0, l[a]), (x1, r[b - 1]), (x1, r[b])]
                };
                for (z, n) in [(0.0, -DVec3::Z), (t, DVec3::Z)] {
                    facing(&mut out, tri2.map(|(x, y)| p(x, y, z)), n);
                }
            }
            // Top and bottom (or soffit) of the span.
            let up = DVec3::new(-(s.hi[1] - s.hi[0]), x1 - x0, 0.0);
            let down = DVec3::new(s.lo[1] - s.lo[0], -(x1 - x0), 0.0);
            for ((ya, yb), n) in [((s.hi[0], s.hi[1]), up), ((s.lo[0], s.lo[1]), down)] {
                facing(&mut out, [p(x0, ya, 0.0), p(x1, yb, 0.0), p(x1, yb, t)], n);
                facing(&mut out, [p(x0, ya, 0.0), p(x1, yb, t), p(x0, ya, t)], n);
            }
        }
    }
    // Faces across the thickness at each boundary, where one side is solid and the other is not.
    for (i, ys) in splits.iter().enumerate() {
        let (l, r) = side(i);
        let inside = |set: &[[f64; 2]], y: f64| set.iter().any(|s| y > s[0] && y < s[1]);
        for w in ys.windows(2) {
            let mid = (w[0] + w[1]) / 2.0;
            let (sl, sr) = (inside(&l, mid), inside(&r, mid));
            if sl == sr {
                continue;
            }
            let n = if sl { DVec3::X } else { -DVec3::X };
            let x = xs[i];
            facing(&mut out, [p(x, w[0], 0.0), p(x, w[1], 0.0), p(x, w[1], t)], n);
            facing(&mut out, [p(x, w[0], 0.0), p(x, w[1], t), p(x, w[0], t)], n);
        }
    }
    out
}

/// An arched opening through a wall, in the wall's elevation: from `x0`, `w` wide, open from
/// `sill` up to the springing line `spring`, then a round or pointed (equilateral) arch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub x0: f64,
    pub w: f64,
    pub sill: f64,
    pub spring: f64,
    pub pointed: bool,
}

impl Opening {
    /// Height of the arch's crown.
    pub fn apex(&self) -> f64 {
        self.spring + if self.pointed { self.w * 0.75f64.sqrt() } else { self.w / 2.0 }
    }

    pub fn x1(&self) -> f64 {
        self.x0 + self.w
    }

    /// The arch's intrados from jamb to jamb, x increasing.
    pub fn arch(&self) -> Vec<(f64, f64)> {
        let (w, s, x0, x1) = (self.w, self.spring, self.x0, self.x1());
        let deg = |d: f64| d.to_radians();
        if self.pointed {
            // Left arc about the right springing point, right arc about the left one.
            let mut pts: Vec<(f64, f64)> = (0..=4).map(|i| deg(180.0 - 15.0 * i as f64)).map(|a| (x1 + w * a.cos(), s + w * a.sin())).collect();
            pts.extend((1..=4).map(|i| deg(60.0 - 15.0 * i as f64)).map(|a| (x0 + w * a.cos(), s + w * a.sin())));
            pts[4].0 = x0 + w / 2.0;
            pts
        } else {
            let r = w / 2.0;
            (0..=8).map(|i| deg(180.0 - 22.5 * i as f64)).map(|a| (x0 + r + r * a.cos(), s + r * a.sin())).collect()
        }
    }

    /// Height of the intrados at `x` (between the jambs).
    fn at(&self, x: f64) -> f64 {
        let a = self.arch();
        for w in a.windows(2) {
            if x <= w[1].0 {
                let f = ((x - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0);
                return w[0].1 + (w[1].1 - w[0].1) * f;
            }
        }
        a.last().unwrap().1
    }
}

/// A wall `len` long, `h` high and `t` thick (x along it, y up, z from 0 to `t`) with arched
/// `openings` through it. `breaks` are extra x positions to put band boundaries at (where the
/// caller bends the wall). Openings must lie inside the wall, apart, with crowns below `h`.
pub fn arcade_wall(len: f64, h: f64, t: f64, openings: &[Opening], breaks: &[f64]) -> Vec<Tri> {
    let mut xs = vec![0.0, len];
    xs.extend(breaks.iter().copied().filter(|&x| x > 0.0 && x < len));
    for o in openings {
        xs.extend(o.arch().iter().map(|p| p.0));
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let spans: Vec<Vec<Span>> = xs
        .windows(2)
        .map(|w| {
            let m = (w[0] + w[1]) / 2.0;
            match openings.iter().find(|o| m > o.x0 && m < o.x1()) {
                Some(o) => {
                    let mut s = Vec::new();
                    if o.sill > 0.0 {
                        s.push(Span { lo: [0.0; 2], hi: [o.sill; 2] });
                    }
                    s.push(Span { lo: [o.at(w[0]), o.at(w[1])], hi: [h; 2] });
                    s
                }
                None => vec![Span { lo: [0.0; 2], hi: [h; 2] }],
            }
        })
        .collect();
    elevation(&xs, &spans, t)
}

/// A wall with the opening `o` (its `x0` ignored) at its middle: a gateway, later a bridge span.
pub fn arched_wall(len: f64, h: f64, t: f64, o: Opening) -> Vec<Tri> {
    arcade_wall(len, h, t, &[Opening { x0: (len - o.w) / 2.0, ..o }], &[])
}

/// A wall with `n` openings like `o` (its `x0` ignored), evenly spaced with equal piers between
/// them and at the ends.
pub fn arcade(len: f64, h: f64, t: f64, n: usize, o: Opening) -> Vec<Tri> {
    let pier = (len - n as f64 * o.w) / (n + 1) as f64;
    let ops: Vec<Opening> = (0..n).map(|i| Opening { x0: pier + i as f64 * (o.w + pier), ..o }).collect();
    arcade_wall(len, h, t, &ops, &[])
}

/// Crenellation spacing: merlon width, crenel (gap) width, merlon height, depth (for boxes).
#[derive(Clone, Copy, Debug)]
pub struct Crenels {
    pub merlon: f64,
    pub gap: f64,
    pub h: f64,
    pub depth: f64,
}

/// A crenellated parapet `len` long and `t` thick (x along it, y up, z from 0 to `t`): solid up
/// to `h`, then merlons `c.h` higher with crenels between them, centred along the length.
/// `breaks` are extra band boundaries (where the caller bends it). One closed solid.
pub fn crenellated(len: f64, h: f64, t: f64, c: Crenels, breaks: &[f64]) -> Vec<Tri> {
    let pitch = c.merlon + c.gap;
    let n = ((len - c.gap) / pitch).floor().max(0.0) as usize;
    let start = (len - (n as f64 * pitch - c.gap)) / 2.0;
    let mut xs = vec![0.0, len];
    xs.extend(breaks.iter().copied().filter(|&x| x > 0.0 && x < len));
    for i in 0..n {
        let x = start + i as f64 * pitch;
        xs.extend([x, x + c.merlon]);
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let merlon = |m: f64| (0..n).any(|i| {
        let x = start + i as f64 * pitch;
        m > x && m < x + c.merlon
    });
    let spans: Vec<Vec<Span>> = xs
        .windows(2)
        .map(|w| {
            let top = if merlon((w[0] + w[1]) / 2.0) { h + c.h } else { h };
            vec![Span { lo: [0.0; 2], hi: [top; 2] }]
        })
        .collect();
    elevation(&xs, &spans, t)
}

/// Merlons as boxes standing on the rim of a circle of radius `r` at height `y` (centred on the
/// y axis), `c.depth` deep from the rim inward.
pub fn merlon_ring(r: f64, y: f64, c: Crenels) -> Vec<Tri> {
    let n = ((TAU * (r - c.depth / 2.0) / (c.merlon + c.gap)).round() as usize).max(4);
    let mut out = Vec::new();
    for i in 0..n {
        let a = i as f64 / n as f64 * TAU;
        let mut b = cuboid(c.merlon / 2.0, c.h, c.depth / 2.0);
        let m = glam::DMat4::from_rotation_translation(glam::DQuat::from_rotation_y(-a - std::f64::consts::FRAC_PI_2), v(a.cos() * (r - c.depth / 2.0), y, a.sin() * (r - c.depth / 2.0)));
        crate::mesh::transform_tris(&mut b, &m);
        out.extend(b);
    }
    out
}

/// Merlons as boxes along the edges of a `2*hx` × `2*hz` rectangle (centred on the y axis) at
/// height `y`: a square one at each corner, the rest spaced along each side, none touching.
pub fn merlon_rect(hx: f64, hz: f64, y: f64, c: Crenels) -> Vec<Tri> {
    let d = c.depth;
    let mut out = Vec::new();
    let mut put = |x: f64, z: f64, ex: f64, ez: f64| {
        let mut b = cuboid(ex, c.h, ez);
        b.iter_mut().flatten().for_each(|p| *p += v(x, y, z));
        out.extend(b);
    };
    for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        put(sx * (hx - d / 2.0), sz * (hz - d / 2.0), d / 2.0, d / 2.0);
    }
    // Along a side of half-length `half`: merlons between the corner ones, a crenel from each.
    let along = |half: f64| -> Vec<f64> {
        let free = 2.0 * (half - d) - c.gap;
        let pitch = c.merlon + c.gap;
        let n = (free / pitch).floor().max(0.0) as usize;
        let x0 = -(n as f64 * pitch - c.gap) / 2.0 + c.merlon / 2.0;
        (0..n).map(|i| x0 + i as f64 * pitch).collect()
    };
    for x in along(hx) {
        for sz in [-1.0, 1.0] {
            put(x, sz * (hz - d / 2.0), c.merlon / 2.0, d / 2.0);
        }
    }
    for z in along(hz) {
        for sx in [-1.0, 1.0] {
            put(sx * (hx - d / 2.0), z, d / 2.0, c.merlon / 2.0);
        }
    }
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

    fn prism_area(p: &[DVec2]) -> f64 {
        (0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum::<f64>().abs() / 2.0
    }

    #[test]
    fn primitives_are_closed_and_outward() {
        check("cuboid", cuboid(1.0, 2.0, 0.5), 4.0);
        // A 64-gon is within 0.2% of the circle's area.
        check("cylinder", cylinder(1.0, 2.0, 64), std::f64::consts::PI * 2.0);
        check("cone", cone(1.0, 0.5, 3.0, 64), std::f64::consts::PI);
        // A frustum of 64 sides: π h (R² + R r + r²) / 3.
        let ang: Vec<f64> = (0..64).map(|i| i as f64 / 64.0 * TAU).collect();
        check("frustum", frustum(&ang, &[2.0; 64], &[1.0; 64], 3.0), std::f64::consts::PI * 3.0 * 7.0 / 3.0);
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
        // Walls in elevation: the slab minus each opening's area, times the thickness.
        let hole = |o: &Opening| {
            let mut pts = vec![DVec2::new(o.x0, o.sill)];
            pts.extend(o.arch().iter().map(|p| DVec2::new(p.0, p.1)));
            pts.push(DVec2::new(o.x1(), o.sill));
            prism_area(&pts)
        };
        for pointed in [false, true] {
            let o = Opening { x0: 2.5, w: 3.0, sill: 0.5, spring: 2.0, pointed };
            check("arched wall", arched_wall(8.0, 6.0, 1.2, o), (48.0 - hole(&o)) * 1.2);
            let to_ground = Opening { sill: 0.0, ..o };
            check("arched wall to the ground", arched_wall(8.0, 6.0, 1.2, to_ground), (48.0 - hole(&to_ground)) * 1.2);
            let ops: Vec<Opening> = (0..3).map(|i| Opening { x0: 1.0 + 4.0 * i as f64, w: 2.5, sill: 0.0, spring: 1.5, pointed }).collect();
            let area: f64 = ops.iter().map(hole).sum();
            // Bends inside an opening and between them split bands without changing the solid.
            check("arcade with breaks", arcade_wall(13.0, 5.0, 1.0, &ops, &[2.0, 4.5, 9.3]), (65.0 - area) * 1.0);
            let o = Opening { x0: 0.0, w: 2.5, sill: 0.0, spring: 1.5, pointed };
            check("arcade", arcade(14.0, 5.0, 1.0, 3, o), (70.0 - 3.0 * hole(&o)) * 1.0);
        }
        check("plain wall", arcade_wall(5.0, 2.0, 0.5, &[], &[1.0, 3.0]), 5.0);
        // Crenellations: 3 merlons in a 5.4 wall (centred, 0.6 crenels), with bends.
        let c = Crenels { merlon: 1.0, gap: 0.6, h: 0.8, depth: 0.5 };
        check("crenellated", crenellated(5.4, 1.0, 0.5, c, &[0.3, 2.5]), (5.4 * 1.0 + 3.0 * 1.0 * 0.8) * 0.5);
        let ring = merlon_ring(3.0, 2.0, c);
        let n = ring.len() / 12;
        check("merlon ring", ring, n as f64 * 1.0 * 0.8 * 0.5);
        let rect = merlon_rect(4.0, 3.0, 2.0, c);
        let n = rect.len() / 12;
        assert!(n > 8, "merlon rect: {n} merlons");
        assert_closed(&rect);
        // Hip: prism minus two corner pyramids; just require closed and positive.
        let (h, _) = roof(4.0, 2.0, 1.0, 1.0, true, 0.0);
        assert_closed(&h);
        assert!(signed_volume(&h) > 0.0);
    }
}
