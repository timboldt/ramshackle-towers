//! M1: the terraced rock. Sized inside out (plan, decision 1): the summit radius comes from
//! `castle_size`; each tier's ring is as wide as its contents need on the town flank and a
//! narrow ledge on the cliff flank (decision 2); the face run of the tier above is added on top.

use std::f64::consts::{PI, TAU};

use glam::DVec3;

use super::layout::{Layout, Tier, Wall};
use crate::mesh::{Cat, Kind, Line, Mat, Piece, Tri, orient};
use crate::params::Params;
use crate::rng::Rng;

/// Columns around the crag: few, so faces read as large planar facets (decision 4).
pub const COLUMNS: usize = 14;
/// What a town-flank terrace must hold, across its width, in metres.
pub const HOUSE_DEPTH: f64 = 7.0;
pub const PATH_W: f64 = 1.5;
pub const WALL_T: f64 = 1.0;
/// Clearance between a path and the parapet. Outlines are inset radially, so on an oblique chord
/// the square distance is a little less than the radial one: this covers the difference.
pub const PATH_CLEAR: f64 = 0.2;
/// Radial inset of a tier's path centreline from its outer edge.
pub const PATH_IN: f64 = WALL_T + PATH_CLEAR + PATH_W / 2.0;
/// A stair standing on the terrace against the face above (decision 5).
pub const STAIR_W: f64 = 2.0;
/// Minimum radial width of a terrace on the town flank.
pub const TOWN_RING: f64 = HOUSE_DEPTH + PATH_W + WALL_T + STAIR_W;
/// Ledges narrower than this collapse to nothing, so the faces above and below merge into one
/// sheer cliff instead of stepping.
pub const MIN_LEDGE: f64 = 0.6;
/// Apron (lower-town ground) width on each flank.
const APRON_TOWN: f64 = 16.0;
const APRON_CLIFF: f64 = 4.0;
/// Large-scale bulge of each ring's width (fraction added, 0..BULGE), so tiers are not concentric.
const BULGE: f64 = 0.5;
/// The apron's skirt drops this far below ground level.
pub const SKIRT_H: f64 = 5.0;
/// Angular half-width of the blend between the town and cliff flanks.
const FLANK_SOFT: f64 = 30.0 * PI / 180.0;
/// The face's mid row stays this far inside its base line.
const FACE_CLEAR: f64 = 0.3;
/// Annotation lines sit this far off the rock so the depth test sees them.
const LINE_LIFT: f64 = 0.3;
/// A retaining wall covers this fraction of its face's rise, from the top (decision 6).
const WALL_FRAC: (f64, f64) = (0.4, 0.8);
/// A wall's outer face stays at least this far inside the base line of its face, so stairs
/// standing against the face pass in front of it.
const WALL_CLEAR: f64 = 0.6;
/// A terrace needs at least this much width at a column to carry a wall there.
const WALL_MIN_TIER: f64 = 3.0;

/// How one face is cut: the height of the break (a retaining wall's foot, or just a facet edge)
/// and, per column, whether a wall stands there and the rock's radius at each row.
struct Cut {
    foot: f64,
    wall: Vec<bool>,
    /// Rock radius at the face's top edge (cut back to the wall's inner face where there is one).
    top: Vec<f64>,
    /// Rock radius at the foot height: inside the wall's notch, and at its outer face.
    notch: Vec<f64>,
    out: Vec<f64>,
}

pub struct Terrain {
    pub layout: Layout,
    pub piece: Piece,
    pub lines: Vec<Line>,
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Town-flank weight of direction `a`: 1 inside the town sector, 0 outside, blended at the edges.
fn town_weight(a: f64, dir: f64, width: f64) -> f64 {
    let d = (a - dir).rem_euclid(TAU);
    let d = d.min(TAU - d);
    let half = width / 2.0;
    1.0 - smoothstep(half - FLANK_SOFT, half + FLANK_SOFT, d)
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// A smooth random function of angle in [0, 1]: two low harmonics with random phases.
fn lumps(rng: &mut Rng) -> impl Fn(f64) -> f64 + use<> {
    let (p2, p3, mix3) = (rng.range(0.0, TAU), rng.range(0.0, TAU), rng.range(0.3, 0.7));
    move |a: f64| 0.5 + 0.5 * ((1.0 - mix3) * (2.0 * a + p2).sin() + mix3 * (3.0 * a + p3).sin())
}

pub fn build(par: &Params, rng: &mut Rng) -> Terrain {
    let n = COLUMNS;
    let nt = par.tiers.clamp(3, 9);
    let angles: Vec<f64> = (0..n).map(|k| (k as f64 + rng.range(-0.3, 0.3)) / n as f64 * TAU).collect();
    let town: Vec<f64> = angles.iter().map(|&a| town_weight(a, par.town_dir.to_radians(), par.town_width.to_radians())).collect();

    // Heights: equal shares of crag_height, jittered, rescaled to the exact total.
    let mut rises: Vec<f64> = (1..nt).map(|_| rng.range(0.8, 1.2)).collect();
    let total: f64 = rises.iter().sum();
    rises.iter_mut().for_each(|r| *r *= par.crag_height / total);
    let mut ys = vec![0.0];
    for r in &rises {
        ys.push(ys.last().unwrap() + r);
    }

    // Inside out: summit, then each tier below wraps the face run of the one above plus its own ring.
    let cliff_ring = TOWN_RING * 0.6 * (1.0 - par.lean.clamp(0.0, 1.0)).powi(2);
    let mut tiers_rev: Vec<Tier> = Vec::new();
    let lump = lumps(rng);
    let summit: Vec<f64> = (0..n).map(|k| par.castle_size * (1.0 + 0.3 * lump(angles[k])) * rng.range(1.0, 1.1)).collect();
    let face_run = |rng: &mut Rng, rise: f64, w: f64| {
        let deg = mix(rng.range(80.0, 86.0), rng.range(70.0, 80.0), w);
        rise / deg.to_radians().tan()
    };
    let run: Vec<f64> = (0..n).map(|k| face_run(rng, rises[nt - 2], town[k])).collect();
    tiers_rev.push(Tier { y: ys[nt - 1], outer: summit, inner: None, run });
    for i in (0..nt - 1).rev() {
        let above = tiers_rev.last().unwrap();
        let inner: Vec<f64> = (0..n).map(|k| above.outer[k] + above.run[k]).collect();
        let lump = lumps(rng);
        let outer: Vec<f64> = (0..n)
            .map(|k| {
                let w = if i == 0 {
                    mix(APRON_CLIFF, APRON_TOWN, town[k]) * rng.range(0.9, 1.3)
                } else {
                    let w = mix(cliff_ring, TOWN_RING, town[k]) * (1.0 + BULGE * lump(angles[k])) * rng.range(1.0, 1.15);
                    if w < MIN_LEDGE { 0.0 } else { w }
                };
                inner[k] + w
            })
            .collect();
        let run = if i == 0 { vec![0.0; n] } else { (0..n).map(|k| face_run(rng, rises[i - 1], town[k])).collect() };
        tiers_rev.push(Tier { y: ys[i], outer, inner: Some(inner), run });
    }
    tiers_rev.reverse();
    let mut layout = Layout { angles, town, tiers: tiers_rev, paths: Default::default(), walls: Vec::new(), strips: Vec::new(), castle: None, plots: Vec::new(), houses: Vec::new(), town_gate: None };
    let cuts = cut_faces(&mut layout, par, rng);

    // Profile of each column from the summit edge down to the skirt's foot: (radius, height) rows.
    // Per face: its top edge, the rock at the foot height (inside a wall's notch, then at the
    // wall's outer face; the same point where there is no wall), a mid row with radial jitter so
    // faces break into a few large facets, and the base line; then the tier's outer edge.
    let mut rows: Vec<Vec<(f64, f64)>> = Vec::new();
    let top = layout.summit();
    rows.push((0..n).map(|k| (top.outer[k], top.y)).collect());
    for i in (0..nt - 1).rev() {
        let lo = &layout.tiers[i];
        let c = &cuts[i];
        let inner = lo.inner.as_ref().unwrap();
        rows.push((0..n).map(|k| (c.notch[k], c.foot)).collect());
        rows.push((0..n).map(|k| (c.out[k], c.foot)).collect());
        rows.push(
            (0..n)
                .map(|k| {
                    let t = rng.range(0.35, 0.65);
                    let span = inner[k] - c.out[k];
                    let r = c.out[k] + (1.0 - t) * span + rng.signed() * (0.3 * span + 0.3);
                    // Never past the face's base line: stairs stand against it (decision 5).
                    let r = r.min(inner[k] - FACE_CLEAR).max(c.out[k]);
                    (r, lo.y + t * (c.foot - lo.y))
                })
                .collect(),
        );
        rows.push((0..n).map(|k| (inner[k], lo.y)).collect());
        let edge = if i > 0 { cuts[i - 1].top.clone() } else { lo.outer.clone() };
        rows.push((0..n).map(|k| (edge[k], lo.y)).collect());
    }
    let apron = &layout.tiers[0];
    let skirt_run: Vec<f64> = (0..n).map(|_| SKIRT_H / rng.range(55.0f64, 65.0).to_radians().tan()).collect();
    rows.push((0..n).map(|k| (apron.outer[k] + skirt_run[k] * rng.range(0.4, 0.6), -SKIRT_H * rng.range(0.4, 0.6))).collect());
    rows.push((0..n).map(|k| (apron.outer[k] + skirt_run[k], -SKIRT_H)).collect());

    let pts: Vec<Vec<DVec3>> = rows.iter().map(|row| row.iter().enumerate().map(|(k, &(r, y))| layout.point(k, r, y)).collect()).collect();
    let mut tris: Vec<Tri> = Vec::new();
    for j in 0..pts.len() - 1 {
        for k in 0..n {
            let k1 = (k + 1) % n;
            let (a, b, c, d) = (pts[j][k], pts[j][k1], pts[j + 1][k1], pts[j + 1][k]);
            let ymean = (a.y + b.y + c.y + d.y) / 4.0;
            let inside = DVec3::new(0.0, ymean - 1.0, 0.0);
            // A collapsed ledge (decision: MIN_LEDGE) makes zero-area triangles: leave them out.
            for t in [[a, b, c], [a, c, d]] {
                if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                    tris.push(orient(t, inside));
                }
            }
        }
    }
    let (top_c, bot_c) = (DVec3::new(0.0, top.y, 0.0), DVec3::new(0.0, -SKIRT_H, 0.0));
    let last = pts.last().unwrap();
    for k in 0..n {
        let k1 = (k + 1) % n;
        tris.push(orient([top_c, pts[0][k], pts[0][k1]], top_c - DVec3::Y));
        tris.push(orient([bot_c, last[k1], last[k]], bot_c + DVec3::Y));
    }

    let lines = face_lines(&layout, &cuts, &pts, rng);
    Terrain { layout, piece: Piece::new(tris, Mat::Rock, Kind::Rock), lines }
}

/// Decide where each face breaks and where the town flank gets retaining walls (decision 6);
/// record the walls and move each walled tier's outer edge out to the wall's face.
fn cut_faces(l: &mut Layout, par: &Params, rng: &mut Rng) -> Vec<Cut> {
    let n = l.angles.len();
    let nt = l.tiers.len();
    let dir = par.town_dir.to_radians();
    let off = |a: f64| {
        let d = (a - dir).rem_euclid(TAU);
        d.min(TAU - d)
    };
    let k0 = (0..n).min_by(|&a, &b| off(l.angles[a]).total_cmp(&off(l.angles[b]))).unwrap();
    let mut cuts = Vec::new();
    for i in 0..nt - 1 {
        let (lo, up) = (&l.tiers[i], &l.tiers[i + 1]);
        let inner = lo.inner.as_ref().unwrap();
        let rise = up.y - lo.y;
        let foot = up.y - rng.range(WALL_FRAC.0, WALL_FRAC.1) * rise;
        let natural = |k: usize| inner[k] + (up.outer[k] - inner[k]) * (foot - lo.y) / rise;
        // Contiguous town columns around the town direction, under a terrace (not the summit).
        let wu = up.width();
        let ok = |k: usize| i + 2 < nt && l.town[k] > 0.5 && wu[k] >= WALL_MIN_TIER;
        let mut cols = Vec::new();
        if ok(k0) {
            let (mut a, mut count) = (k0, 1);
            while count < n - 1 && ok((a + n - 1) % n) {
                a = (a + n - 1) % n;
                count += 1;
            }
            let mut b = k0;
            while count < n - 1 && ok((b + 1) % n) {
                b = (b + 1) % n;
                count += 1;
            }
            cols = (0..count).map(|j| (a + j) % n).collect();
        }
        if cols.len() < 2 {
            cols.clear();
        }
        let mut wall = vec![false; n];
        cols.iter().for_each(|&k| wall[k] = true);
        let mut c = Cut { foot, wall, top: up.outer.clone(), notch: vec![0.0; n], out: vec![0.0; n] };
        for k in 0..n {
            let run = inner[k] - up.outer[k];
            if c.wall[k] {
                let r = natural(k).min(inner[k] - WALL_CLEAR);
                c.out[k] = r;
                c.notch[k] = r - WALL_T;
                c.top[k] = r - WALL_T;
            } else {
                let r = natural(k) + rng.signed() * (0.2 * run + 0.3);
                let r = r.min(inner[k] - FACE_CLEAR).max(up.outer[k] + 0.05 * run);
                c.out[k] = r;
                c.notch[k] = r;
            }
        }
        if !cols.is_empty() {
            let outer: Vec<f64> = cols.iter().map(|&k| c.out[k]).collect();
            l.walls.push(Wall { tier: i + 1, cols: cols.clone(), foot, outer, gaps: Vec::new(), openings: Vec::new() });
        }
        cuts.push(c);
    }
    // The wall's top is the terrace's new outer edge (the parapet's outer face).
    for w in &l.walls {
        for (j, &k) in w.cols.iter().enumerate() {
            l.tiers[w.tier].outer[k] = w.outer[j];
        }
    }
    cuts
}

/// Fracture lines down each face, lifted off the surface. No horizontal strata: on near-vertical
/// faces they stack into cake layers.
fn face_lines(layout: &Layout, cuts: &[Cut], pts: &[Vec<DVec3>], rng: &mut Rng) -> Vec<Line> {
    let n = layout.angles.len();
    let lift = |p: DVec3| {
        let h = DVec3::new(p.x, 0.0, p.z);
        p + h.normalize_or_zero() * LINE_LIFT
    };
    let mut lines = Vec::new();
    // Face f (from the top) joins rows 5f (top edge), 5f+2 (foot), 5f+3 (mid) and 5f+4 (base).
    let faces = layout.tiers.len() - 1;
    for f in 0..faces {
        let (top, foot, mid, base) = (&pts[5 * f], &pts[5 * f + 2], &pts[5 * f + 3], &pts[5 * f + 4]);
        let wall = &cuts[faces - 1 - f].wall;
        for _ in 0..5 + rng.below(5) {
            let k = rng.below(n);
            let k1 = (k + 1) % n;
            let s = rng.range(0.15, 0.85);
            let at = |row: &Vec<DVec3>, s: f64| lift(row[k].lerp(row[k1], s.clamp(0.05, 0.95)));
            let mut line = Vec::new();
            // On masonry, fractures stop at the wall's foot.
            if !(wall[k] || wall[k1]) && rng.chance(0.6) {
                line.push(at(top, s));
            }
            line.push(at(foot, s + rng.signed() * 0.05));
            line.push(at(mid, s + rng.signed() * 0.08));
            line.push(at(base, s + rng.signed() * 0.1));
            lines.push(Line { cat: Cat::Contour, pts: line });
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::tri_normal;
    use crate::params::Mode;
    use crate::prims::tests::{assert_closed, signed_volume};

    fn terrain(seed: u64) -> Terrain {
        let par = Params { mode: Mode::Crag, seed, ..Default::default() };
        build(&par, &mut Rng::new(seed))
    }

    #[test]
    fn rock_is_closed_and_outward() {
        for seed in 0..20 {
            let t = terrain(seed);
            assert_closed(&t.piece.tris);
            assert!(signed_volume(&t.piece.tris) > 0.0, "seed {seed}: inward");
        }
    }

    #[test]
    fn upward_faces_are_tier_tops() {
        let t = terrain(3);
        let ys: Vec<f64> = t.layout.tiers.iter().map(|t| t.y).collect();
        let feet: Vec<f64> = t.layout.walls.iter().map(|w| w.foot).collect();
        assert!(!feet.is_empty(), "no retaining walls");
        for tri in &t.piece.tris {
            let n = tri_normal(tri).normalize();
            let flat = tri.iter().all(|p| p.y == tri[0].y);
            if flat && n.y > 0.0 {
                assert!(ys.contains(&tri[0].y) || feet.contains(&tri[0].y), "flat top at {} is not a tier or a wall's ledge", tri[0].y);
            }
            if ys.contains(&tri[0].y) && flat {
                assert!(n.y > 0.999, "triangle at a tier height faces {n:?}");
            }
        }
    }
}
