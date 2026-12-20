//! M3: retaining walls and terrace strips, built once the paths are known.
//!
//! Walls (decision 6) were placed by the terrain, which cut the rock back to receive them; here
//! they get parapet gaps where a path crosses their top, arcades on long walls (clear of those
//! crossings), and their solids. Each wall is built straight in elevation (`prims::arcade_wall`)
//! and bent onto its face line, one band boundary per column, so it is one closed solid.
//!
//! Strips are the house band of each town-flank tier (between the face's base line and the path)
//! minus the angular ranges taken by stairs, landings and alleys.

use std::f64::consts::{PI, TAU};

use glam::{DVec2, DVec3};

use super::layout::{EdgeKind, Layout, Strip, Wall};
use super::terrain::{HOUSE_DEPTH, PATH_CLEAR, PATH_IN, PATH_W, TOWN_RING, WALL_T};
use crate::mesh::{Kind, Mat, Piece, Tri};
use crate::params::Params;
use crate::prims::{self, Opening};
use crate::rng::Rng;

pub const PARAPET_H: f64 = 1.0;
/// Parapet gaps reach this far past the crossing path's corridor on each side.
const GAP_PAD: f64 = 0.05;
/// Arches keep this far from a parapet gap (a pier stands under it) and from a bend in the wall.
const ARCH_CLEAR: f64 = 1.0;
const BEND_CLEAR: f64 = 0.8;
/// Masonry between an arcade's crowns and the terrace.
const SPANDREL: f64 = 1.2;
/// Arcade openings: width, the pier between them, and the tallest opening per unit width.
const ARCH_W: (f64, f64) = (3.5, 5.5);
const ARCH_PIER: (f64, f64) = (2.0, 3.5);
const ARCH_TALL: f64 = 1.8;
/// Shortest strip worth keeping, along its band.
pub const MIN_STRIP: f64 = 4.0;
/// Strips stop this far short of a stair or alley.
const STRIP_PAD: f64 = 0.3;

pub struct Sites {
    pub pieces: Vec<Piece>,
}

/// Arc lengths of the polyline's vertices from its start.
pub fn cumulative(pts: &[DVec2]) -> Vec<f64> {
    let mut c = vec![0.0];
    for w in pts.windows(2) {
        c.push(c.last().unwrap() + w[0].distance(w[1]));
    }
    c
}

/// Arc length along the polyline `pts` (with cumulative lengths `cum`) of the point nearest `p`,
/// and the distance to it.
pub fn project(pts: &[DVec2], cum: &[f64], p: DVec2) -> (f64, f64) {
    let mut best = (0.0, f64::INFINITY);
    for j in 0..pts.len() - 1 {
        let (a, b) = (pts[j], pts[j + 1]);
        let len = cum[j + 1] - cum[j];
        let s = ((p - a).dot(b - a) / (len * len)).clamp(0.0, 1.0);
        let d = (a + (b - a) * s).distance(p);
        if d < best.1 {
            best = (cum[j] + s * len, d);
        }
    }
    best
}

/// Do segments ab and cd cross?
pub fn crosses(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// Bend a solid built along +x (x = arc length along the face line, z = 0..`t` from the outer
/// face in) onto the wall's face lines, lifted by `y0`.
pub fn bend(tris: Vec<Tri>, outer: &[DVec2], inner: &[DVec2], cum: &[f64], y0: f64, t: f64) -> Vec<Tri> {
    let m = outer.len();
    let map = |p: DVec3| -> DVec3 {
        let j = (0..m - 1).find(|&j| p.x <= cum[j + 1] + 1e-9).unwrap_or(m - 2);
        let f = (p.x - cum[j]) / (cum[j + 1] - cum[j]);
        let front = outer[j].lerp(outer[j + 1], f);
        let back = inner[j].lerp(inner[j + 1], f);
        let q = front.lerp(back, p.z / t);
        DVec3::new(q.x, y0 + p.y, q.y)
    };
    let mut out: Vec<Tri> = tris.into_iter().map(|tr| tr.map(map)).collect();
    // The bend may mirror the solid (depending on which way the face line runs): undo that.
    let vol: f64 = out.iter().map(|t| t[0].dot(t[1].cross(t[2]))).sum();
    if vol < 0.0 {
        out.iter_mut().for_each(|t| t.swap(1, 2));
    }
    out
}

pub fn build(l: &mut Layout, par: &Params, rng: &mut Rng) -> Sites {
    let mut pieces = Vec::new();
    let mut walls = std::mem::take(&mut l.walls);
    for w in &mut walls {
        plan_wall(l, w, rng);
        pieces.extend(wall_pieces(l, w));
    }
    l.walls = walls;
    l.strips = strips(l, par);
    Sites { pieces }
}

/// Parapet gaps where a path crosses the wall's top, then arcades.
fn plan_wall(l: &Layout, w: &mut Wall, rng: &mut Rng) {
    let (outer, inner) = w.lines(l, WALL_T);
    let cum = cumulative(&outer);
    let len = *cum.last().unwrap();
    let top = l.tiers[w.tier].y;
    let p = &l.paths;
    let mut gaps: Vec<(f64, f64)> = Vec::new();
    for e in &p.edges {
        let a = p.nodes[e.a].p;
        if e.kind != EdgeKind::Walk || a.y != top {
            continue;
        }
        let corr = p.corridor(e);
        let quads = (0..outer.len() - 1).map(|j| [outer[j], outer[j + 1], inner[j + 1], inner[j]]);
        if !quads.into_iter().any(|q| overlap(&shrink(&corr, 0.05), &q)) {
            continue;
        }
        let ss: Vec<f64> = corr.iter().map(|&q| project(&outer, &cum, q).0).collect();
        let lo = ss.iter().copied().fold(f64::INFINITY, f64::min) - GAP_PAD;
        let hi = ss.iter().copied().fold(f64::NEG_INFINITY, f64::max) + GAP_PAD;
        gaps.push((lo.max(0.0), hi.min(len)));
    }
    gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for g in gaps {
        match merged.last_mut() {
            Some(m) if g.0 <= m.1 => m.1 = m.1.max(g.1),
            _ => merged.push(g),
        }
    }
    w.gaps = merged;

    // Arcades on long, tall walls: one per straight stretch, centred, clear of bends and gaps.
    let body = top - w.foot;
    let (aw, pier, pointed) = (rng.range(ARCH_W.0, ARCH_W.1), rng.range(ARCH_PIER.0, ARCH_PIER.1), rng.chance(0.3));
    let probe = Opening { x0: 0.0, w: aw, sill: 0.0, spring: 0.0, pointed };
    // Crowns a spandrel below the terrace, openings at most ARCH_TALL times as high as wide.
    let spring = (body - SPANDREL).min(ARCH_TALL * aw) - probe.apex();
    if len < 15.0 || spring < 1.0 || !rng.chance(0.75) {
        return;
    }
    for j in 0..outer.len() - 1 {
        // Some straight stretches stay blank.
        if !rng.chance(0.7) {
            continue;
        }
        let (a, b) = (cum[j] + BEND_CLEAR, cum[j + 1] - BEND_CLEAR);
        let n = ((b - a + pier) / (aw + pier)).floor();
        if n < 1.0 {
            continue;
        }
        let start = a + (b - a - (n * aw + (n - 1.0) * pier)) / 2.0;
        for i in 0..n as usize {
            let x0 = start + i as f64 * (aw + pier);
            if w.gaps.iter().any(|g| x0 - ARCH_CLEAR < g.1 && x0 + aw + ARCH_CLEAR > g.0) {
                continue;
            }
            w.openings.push(Opening { x0, w: aw, sill: 0.0, spring, pointed });
        }
    }
}

/// The wall's body (from its ledge to the terrace, arcaded) and its parapet stretches. Body and
/// parapet are separate solids, so the terrace level shows as a line along the wall.
fn wall_pieces(l: &Layout, w: &Wall) -> Vec<Piece> {
    let (outer, inner) = w.lines(l, WALL_T);
    let cum = cumulative(&outer);
    let len = *cum.last().unwrap();
    let top = l.tiers[w.tier].y;
    let breaks = &cum[1..cum.len() - 1];
    let mut out = Vec::new();
    let body = prims::arcade_wall(len, top - w.foot, WALL_T, &w.openings, breaks);
    out.push(Piece::new(bend(body, &outer, &inner, &cum, w.foot, WALL_T), Mat::Stone, Kind::Wall));
    let mut s0 = 0.0;
    let mut stretches = Vec::new();
    for g in &w.gaps {
        stretches.push((s0, g.0));
        s0 = g.1;
    }
    stretches.push((s0, len));
    for (a, b) in stretches {
        if b - a < 0.3 {
            continue;
        }
        let local: Vec<f64> = breaks.iter().map(|x| x - a).collect();
        let mut tris = prims::arcade_wall(b - a, PARAPET_H, WALL_T, &[], &local);
        tris.iter_mut().flatten().for_each(|p| p.x += a);
        out.push(Piece::new(bend(tris, &outer, &inner, &cum, top, WALL_T), Mat::Stone, Kind::Wall));
    }
    out
}

/// Angle `a` unwrapped to (-π, π] about `dir`.
fn unwrap(a: f64, dir: f64) -> f64 {
    (a - dir + PI).rem_euclid(TAU) - PI
}

pub fn point_in(poly: &[DVec2], p: DVec2) -> bool {
    let n = poly.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// Distance from `q` to the closed polygon `poly`'s boundary.
pub fn dist_to(poly: &[DVec2], q: DVec2) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let t = ((q - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            (a + (b - a) * t).distance(q)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The rectangle `c` (corners in order) shrunk by `d` on every side.
fn shrink(c: &[DVec2; 4], d: f64) -> [DVec2; 4] {
    let m = (c[0] + c[2]) / 2.0;
    let (u, v) = ((c[1] - c[0]).normalize_or_zero(), (c[3] - c[0]).normalize_or_zero());
    c.map(|q| {
        let r = q - m;
        q - u * d * r.dot(u).signum() - v * d * r.dot(v).signum()
    })
}

/// Do the polygons `a` (convex) and `b` (simple) overlap?
pub fn overlap(a: &[DVec2], b: &[DVec2]) -> bool {
    let edges = |p: &[DVec2]| -> Vec<(DVec2, DVec2)> { (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).collect() };
    let (ea, eb) = (edges(a), edges(b));
    a.iter().any(|&q| point_in(b, q)) || b.iter().any(|&q| point_in(a, q)) || ea.iter().any(|&(p, q)| eb.iter().any(|&(r, s)| crosses(p, q, r, s)))
}

/// Sample points over a corridor rectangle, shrunk by `along` at its ends and `across` at its sides.
pub fn samples(c: &[DVec2; 4], along: f64, across: f64) -> Vec<DVec2> {
    let (u, v) = (c[1] - c[0], c[3] - c[0]);
    let (lu, lv) = (u.length(), v.length());
    let (fu, fv) = ((along / lu).min(0.5), (across / lv).min(0.5));
    let mut out = Vec::new();
    for i in 0..=6 {
        for j in 0..=4 {
            let a = fu + (1.0 - 2.0 * fu) * i as f64 / 6.0;
            let b = fv + (1.0 - 2.0 * fv) * j as f64 / 4.0;
            out.push(c[0] + u * a + v * b);
        }
    }
    out
}

/// The house band of tier `i`: between its face's base line (the inner outline) and the path
/// band's inner edge.
pub fn house_band(l: &Layout, i: usize) -> (Vec<f64>, Vec<f64>) {
    let t = &l.tiers[i];
    let inner = t.inner.clone().expect("not the summit");
    let outer = l.inset(&t.outer, PATH_IN + PATH_W / 2.0 + PATH_CLEAR);
    (inner, outer)
}

fn strips(l: &Layout, par: &Params) -> Vec<Strip> {
    let n = l.angles.len();
    let nt = l.tiers.len();
    let dir = par.town_dir.to_radians();
    let k0 = (0..n).min_by(|&a, &b| unwrap(l.angles[a], dir).abs().total_cmp(&unwrap(l.angles[b], dir).abs())).unwrap();
    let p = &l.paths;
    let mut out = Vec::new();
    for i in 0..nt - 1 {
        let wd = l.tiers[i].width();
        let (inner, outer) = house_band(l, i);
        let (ip, op) = (l.polygon(&inner), l.polygon(&outer));
        // Wide enough radially, and a house deep square to the face's base line.
        let ok = |k: usize| wd[k] >= TOWN_RING - 1e-9 && dist_to(&ip, op[k]) >= HOUSE_DEPTH;
        if !ok(k0) {
            continue;
        }
        // Contiguous wide columns around the town direction, as an unwrapped angular range.
        let (mut a, mut b, mut count) = (k0, k0, 1);
        while count < n && ok((a + n - 1) % n) {
            a = (a + n - 1) % n;
            count += 1;
        }
        while count < n && ok((b + 1) % n) {
            b = (b + 1) % n;
            count += 1;
        }
        if count < 2 {
            continue;
        }
        let (ua, ub) = (unwrap(l.angles[a], dir), unwrap(l.angles[b], dir));
        // The band between unwrapped angles u0 and u1: inner edge out, outer edge back.
        let sector = |u0: f64, u1: f64| -> Vec<DVec2> {
            let mut mids: Vec<usize> = (0..n).filter(|&k| unwrap(l.angles[k], dir) > u0 && unwrap(l.angles[k], dir) < u1).collect();
            mids.sort_by(|&a, &b| unwrap(l.angles[a], dir).total_cmp(&unwrap(l.angles[b], dir)));
            let chain = |radii: &[f64], poly: &[DVec2]| -> Vec<DVec2> {
                let at = |u: f64| DVec2::from_angle(u + dir) * l.radius_at(radii, u + dir);
                let mut c = vec![at(u0)];
                c.extend(mids.iter().map(|&k| poly[k]));
                c.push(at(u1));
                c
            };
            let mut poly = chain(&inner, &ip);
            poly.extend(chain(&outer, &op).into_iter().rev());
            poly
        };
        let whole = sector(ua, ub);
        // Angular ranges taken by stairs, landings and alleys on this tier.
        let (y0, y1) = (l.tiers[i].y, l.tiers[i + 1].y);
        let mut cuts: Vec<(f64, f64)> = Vec::new();
        for e in &p.edges {
            let (pa, pb) = (p.nodes[e.a].p, p.nodes[e.b].p);
            if pa.y.min(pb.y) < y0 || pa.y.max(pb.y) > y1 {
                continue;
            }
            // Walks along the path band only cut a strip where they turn into it (PATH_CLEAR
            // keeps them out elsewhere).
            let c = p.corridor(e);
            if !overlap(&shrink(&c, 0.05), &whole) {
                continue;
            }
            let us: Vec<f64> = c.iter().map(|q| unwrap(q.y.atan2(q.x), dir)).collect();
            let r = c.iter().map(|q| q.length()).fold(f64::INFINITY, f64::min);
            let pad = STRIP_PAD / r;
            cuts.push((us.iter().copied().fold(f64::INFINITY, f64::min) - pad, us.iter().copied().fold(f64::NEG_INFINITY, f64::max) + pad));
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut free = Vec::new();
        let mut u = ua;
        for (c0, c1) in cuts {
            if c0 > u {
                free.push((u, c0.min(ub)));
            }
            u = u.max(c1);
        }
        if u < ub {
            free.push((u, ub));
        }
        for (u0, u1) in free {
            if u1 <= u0 {
                continue;
            }
            let (a0, a1) = (u0 + dir, u1 + dir);
            let mid_r = (l.radius_at(&inner, (a0 + a1) / 2.0) + l.radius_at(&outer, (a0 + a1) / 2.0)) / 2.0;
            if (u1 - u0) * mid_r < MIN_STRIP {
                continue;
            }
            out.push(Strip { tier: i, a0, a1, poly: sector(u0, u1) });
        }
    }
    out
}
