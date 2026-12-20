//! M2: circulation. A path graph from the town gate on the apron's rim to the summit, plus the
//! stairs, landings, piers and approach ramp it implies.
//!
//! Each tier climb stands on the lower terrace against the face (plan, decision 5): flights run
//! along the face's base line, with landings between them and at every column corner. A climb too
//! long for the town flank switches back on the next band out, so a climb of `n` legs uses `n`
//! stair widths of terrace. The topmost leg is always on the innermost band; a pier at its top
//! bridges the face's run to the terrace above. Walks run along each terrace's path band (just
//! inside its parapet) from where one climb arrives to where the next leaves, and an alley crosses
//! the house band to the foot of each climb.

use std::f64::consts::{PI, TAU};

use glam::{DMat4, DVec2, DVec3};

use super::fill;
use super::layout::{Edge, EdgeKind, Layout, Node, Paths, ray_hit};
use super::terrain::{PATH_CLEAR, PATH_IN, PATH_W, SKIRT_H, STAIR_W, WALL_T};
use crate::mesh::{Cat, Kind, Line, Mat, Piece, Tri, transform_pts, transform_tris};
use crate::params::Params;
use crate::prims;
use crate::rng::Rng;

pub const MAX_RISERS: usize = 16;
pub const MAX_FLIGHT_DEG: f64 = 40.0;
pub const MAX_RAMP_DEG: f64 = 12.0;
/// Shortest flight worth building; a shorter run becomes part of a landing.
const MIN_RISERS: usize = 3;
/// Most risers and their tread: the comfortable stair first, then a steep one for long climbs.
const STEPS: [(f64, f64); 2] = [(0.18, 0.28), (0.20, 0.25)];
/// Length of a landing between two flights on a straight run.
const LANDING: f64 = 1.5;
/// Most switchback legs in one climb.
pub const MAX_LEGS: usize = 4;
/// Clearance between the face's base line and the innermost stair band.
const GAP: f64 = 0.1;
/// Terrace width that must stay free beside a stair stack (besides the path and parapet).
const SPARE: f64 = 0.5;
/// The approach ramp's grade and width.
const RAMP_DEG: f64 = 11.0;
pub const ROAD_W: f64 = 3.0;
/// The path arrives this far inside the summit's edge (where the castle gate goes, M4).
const SUMMIT_IN: f64 = 3.0;
/// Climbs only use columns within this angle of `town_dir`, so nothing wraps round the crag.
const MAX_SPREAD: f64 = 160.0 * PI / 180.0;

pub struct Circulation {
    pub paths: Paths,
    pub pieces: Vec<Piece>,
    /// Soil banked behind the innermost stair legs (not in `pieces`: the caller adds them, and
    /// the lines where they meet the rock and walls).
    pub fills: Vec<fill::Fill>,
    pub lines: Vec<Line>,
    /// Most switchback legs any climb needed.
    pub max_legs: usize,
}

/// One step of a planned climb, in order from its foot.
enum Op {
    /// The legs that follow run on band `n` (0: innermost, against the face).
    Band(usize),
    /// A straight flight from the current point to `to`, `risers` risers of `riser`.
    Flight { to: DVec2, risers: usize },
    /// Level, from the current point to `to`.
    Level(DVec2),
    /// A landing on a straight run, between two flights, ending at `to`.
    Landing(DVec2),
    /// A landing block (convex plan polygon) at the current height.
    Block(Vec<DVec2>),
}

struct Climb {
    ops: Vec<Op>,
    riser: f64,
    /// Foot of the first flight, and the alley's end on the lower tier's path band.
    foot: DVec2,
    alley: DVec2,
    /// Top landing: centre and travel direction.
    top: DVec2,
    top_t: DVec2,
    /// Where the pier lands on the tier above.
    arrive: DVec2,
    /// Travel direction (+1: increasing angle) of the last leg.
    last_dir: i32,
    legs: usize,
}

/// A straight run of flights and landings being built: start, direction, profile (x along the
/// direction, y) and tread lines, in the run's frame; and the climb's arc length at its start.
type StraightRun = (DVec2, DVec2, Vec<(f64, f64)>, Vec<Vec<DVec3>>, f64);

/// The bank behind the innermost leg sits at least this far below its treads and landings.
const BANK_BELOW: f64 = 0.4;

/// Height of the bank behind the innermost leg at arc length `s` along the climb: one straight
/// slope from the leg's foot to its top, lowered until it is `BANK_BELOW` under the stair
/// everywhere. None if the climb has no innermost leg.
fn bank(c: &Climb, foot: DVec2, base: f64) -> Option<impl Fn(f64) -> f64 + use<>> {
    let (mut p, mut h, mut s, mut band) = (foot, base, 0.0, usize::MAX);
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for op in &c.ops {
        let to = match op {
            Op::Band(b) => {
                band = *b;
                if band == 0 {
                    pts.push((s, h));
                }
                continue;
            }
            Op::Block(_) => continue,
            Op::Flight { to, risers } => {
                h += *risers as f64 * c.riser;
                *to
            }
            Op::Landing(to) | Op::Level(to) => *to,
        };
        s += p.distance(to);
        p = to;
        if band == 0 {
            pts.push((s, h));
        }
    }
    let (&(s0, y0), &(s1, y1)) = (pts.first()?, pts.last()?);
    let slope = if s1 > s0 { (y1 - y0) / (s1 - s0) } else { 0.0 };
    let line = move |s: f64| y0 + (s - s0) * slope;
    let under = pts.iter().map(|&(s, y)| line(s) - y).fold(0.0, f64::max) + BANK_BELOW;
    Some(move |s: f64| line(s) - under)
}

/// What [`plan`] returns: the ops, the first flight's foot, the top landing (centre, travel
/// direction, outward normal), the last leg's direction and the legs used.
struct Planned {
    ops: Vec<Op>,
    foot: DVec2,
    top: [DVec2; 3],
    last_dir: i32,
    legs: usize,
}

/// A polyline being walked: segment `j`, distance `s` along it.
struct Run<'a> {
    pts: &'a [DVec2],
}

impl Run<'_> {
    fn len(&self, j: usize) -> f64 {
        (self.pts[j + 1] - self.pts[j]).length()
    }
    fn dir(&self, j: usize) -> DVec2 {
        (self.pts[j + 1] - self.pts[j]).normalize()
    }
    fn at(&self, j: usize, s: f64) -> DVec2 {
        self.pts[j] + self.dir(j) * s
    }
    /// The band's two edges at (j, s): the cross-section of a `STAIR_W` band.
    fn cross(&self, j: usize, s: f64) -> [DVec2; 2] {
        let n = self.dir(j).perp() * (STAIR_W / 2.0);
        let p = self.at(j, s);
        [p - n, p + n]
    }
    fn total(&self) -> f64 {
        (0..self.pts.len() - 1).map(|j| self.len(j)).sum()
    }
    /// (segment, distance) at arc length `s` from the start.
    fn locate(&self, mut s: f64) -> (usize, f64) {
        for j in 0..self.pts.len() - 1 {
            let len = self.len(j);
            if s <= len || j == self.pts.len() - 2 {
                return (j, s.min(len));
            }
            s -= len;
        }
        unreachable!()
    }
}

/// Outward unit normal of direction `t` at point `p` (pointing away from the crag centre).
fn outward(t: DVec2, p: DVec2) -> DVec2 {
    let n = t.perp();
    if n.dot(p) >= 0.0 { n } else { -n }
}

/// The open polyline `pts` (around the crag centre) offset outward by `d`, mitred at its corners.
fn offset(pts: &[DVec2], d: f64) -> Vec<DVec2> {
    let m = pts.len();
    let normal = |j: usize| {
        let t = (pts[j + 1] - pts[j]).normalize();
        outward(t, pts[j])
    };
    (0..m)
        .map(|i| {
            let n = match i {
                0 => normal(0),
                _ if i == m - 1 => normal(m - 2),
                _ => {
                    let (a, b) = (normal(i - 1), normal(i));
                    (a + b) / (1.0 + a.dot(b))
                }
            };
            pts[i] + n * d
        })
        .collect()
}

/// Convex hull (counter-clockwise) of `pts`.
fn hull(mut pts: Vec<DVec2>) -> Vec<DVec2> {
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a.distance(*b) < 1e-9);
    if pts.len() < 3 {
        return pts;
    }
    let mut h: Vec<DVec2> = Vec::new();
    for pass in 0..2 {
        let start = h.len();
        let it: Box<dyn Iterator<Item = &DVec2>> = if pass == 0 { Box::new(pts.iter()) } else { Box::new(pts.iter().rev()) };
        for &p in it {
            while h.len() >= start + 2 && (h[h.len() - 1] - h[h.len() - 2]).perp_dot(p - h[h.len() - 2]) <= 1e-12 {
                h.pop();
            }
            h.push(p);
        }
        h.pop();
    }
    h
}

fn rect(c: DVec2, t: DVec2, n: DVec2, t0: f64, t1: f64, n0: f64, n1: f64) -> Vec<DVec2> {
    vec![c + t * t0 + n * n0, c + t * t1 + n * n0, c + t * t1 + n * n1, c + t * t0 + n * n1]
}

/// Plan a climb of `risers` risers over the `bands` (each a polyline over the climb's columns in
/// increasing angle; band 0 innermost), `legs` legs, first leg travelling `dir` from arc length
/// `s0`. Returns the ops and the top landing (centre, along-direction, outward normal), or None if
/// it does not fit.
fn plan(bands: &[Vec<DVec2>], legs: usize, dir: i32, s0: f64, risers: usize, tread: f64) -> Option<Planned> {
    let mut ops = Vec::new();
    let mut left = risers;
    let polys: Vec<Vec<DVec2>> = (0..legs)
        .map(|l| {
            let b = &bands[legs - 1 - l];
            let d = if l % 2 == 0 { dir } else { -dir };
            if d > 0 { b.clone() } else { b.iter().rev().copied().collect() }
        })
        .collect();
    let first = Run { pts: &polys[0] };
    let (mut j, mut s) = first.locate(s0);
    let foot = first.at(j, s);
    for l in 0..legs {
        ops.push(Op::Band(legs - 1 - l));
        let run = Run { pts: &polys[l] };
        let nseg = run.pts.len() - 1;
        loop {
            let len = run.len(j);
            let last = j == nseg - 1;
            // Finish here: the rest in one flight, then a top landing a stair width long.
            if left <= MAX_RISERS && left as f64 * tread <= len - s - STAIR_W {
                let to = run.at(j, s + left as f64 * tread);
                ops.push(Op::Flight { to, risers: left });
                let t = run.dir(j);
                let c = to + t * (STAIR_W / 2.0);
                let d = if l % 2 == 0 { dir } else { -dir };
                return Some(Planned { ops, foot, top: [c, t, outward(t, c)], last_dir: d, legs: l + 1 });
            }
            let margin = if last { STAIR_W } else { STAIR_W / 2.0 };
            let room = ((len - s - margin) / tread).floor().max(0.0) as usize;
            // Leave at least one riser: the last flight is placed by the finish case, with its top landing.
            let k = (left - 1).min(MAX_RISERS).min(room);
            if k >= MIN_RISERS {
                s += k as f64 * tread;
                left -= k;
                ops.push(Op::Flight { to: run.at(j, s), risers: k });
                if len - s - margin >= LANDING + MIN_RISERS as f64 * tread {
                    s += LANDING;
                    ops.push(Op::Landing(run.at(j, s)));
                    continue;
                }
            }
            if last {
                // Switch back onto the next band in.
                if l + 1 == legs {
                    return None;
                }
                let next = Run { pts: &polys[l + 1] };
                let e = (len - s).max(STAIR_W).min(next.len(0));
                let mut pts = Vec::new();
                pts.extend(run.cross(j, s));
                pts.extend(run.cross(j, len));
                pts.extend(next.cross(0, 0.0));
                pts.extend(next.cross(0, e));
                ops.push(Op::Block(hull(pts)));
                ops.push(Op::Level(next.at(0, e)));
                (j, s) = (0, e);
                break;
            }
            // Corner landing onto the next segment.
            let a = (STAIR_W / 2.0).min(run.len(j + 1));
            let mut pts = Vec::new();
            pts.extend(run.cross(j, s));
            pts.extend(run.cross(j, len));
            pts.extend(run.cross(j + 1, 0.0));
            pts.extend(run.cross(j + 1, a));
            ops.push(Op::Block(hull(pts)));
            ops.push(Op::Level(run.pts[j + 1]));
            j += 1;
            s = a;
            ops.push(Op::Level(run.at(j, s)));
        }
    }
    None
}

struct Builder<'a> {
    l: &'a Layout,
    paths: Paths,
    pieces: Vec<Piece>,
    lines: Vec<Line>,
    fills: Vec<fill::Fill>,
    cur: usize,
}

impl Builder<'_> {
    fn node(&mut self, p: DVec2, y: f64) -> usize {
        // Summed risers land within rounding of a tier's height: snap to it.
        let tier = self.l.tiers.iter().position(|t| (t.y - y).abs() < 1e-6);
        let y = tier.map_or(y, |t| self.l.tiers[t].y);
        self.paths.nodes.push(Node { p: DVec3::new(p.x, y, p.y), tier });
        self.paths.nodes.len() - 1
    }

    /// Move from the current node to (p, y) along a new edge (nothing if already there).
    fn step(&mut self, kind: EdgeKind, p: DVec2, y: f64, width: f64, risers: usize, on_tier: Option<usize>) {
        let c = self.paths.nodes[self.cur].p;
        if DVec2::new(c.x, c.z).distance(p) < 1e-6 && (c.y - y).abs() < 1e-9 {
            return;
        }
        let b = self.node(p, y);
        self.paths.edges.push(Edge { kind, a: self.cur, b, width, risers, on_tier });
        self.cur = b;
    }

    fn here(&self) -> (DVec2, f64) {
        let p = self.paths.nodes[self.cur].p;
        (DVec2::new(p.x, p.z), p.y)
    }

    /// Walk along tier `t`'s path band (polygon `poly`) from the current node to `to`, the short
    /// way round through the town flank (unwrapped angles `u` relative to `town_dir`).
    fn walk_band(&mut self, poly: &[DVec2], to: DVec2, unwrap: &dyn Fn(f64) -> f64) {
        let (from, y) = self.here();
        let (u0, u1) = (unwrap(from.y.atan2(from.x)), unwrap(to.y.atan2(to.x)));
        let mut corners: Vec<(f64, DVec2)> = poly.iter().map(|p| (unwrap(p.y.atan2(p.x)), *p)).filter(|(u, _)| (u0.min(u1) < *u) && (*u < u0.max(u1))).collect();
        corners.sort_by(|a, b| a.0.total_cmp(&b.0));
        if u1 < u0 {
            corners.reverse();
        }
        for (_, p) in corners {
            self.step(EdgeKind::Walk, p, y, PATH_W, 0, None);
        }
        self.step(EdgeKind::Walk, to, y, PATH_W, 0, None);
    }

    fn emit_climb(&mut self, c: &Climb, lo: usize, depth: f64) {
        let base = self.l.tiers[lo].y;
        let mut band = 0;
        let bank = bank(c, self.here().0, base);
        let bank: Option<&dyn Fn(f64) -> f64> = bank.as_ref().map(|f| f as &dyn Fn(f64) -> f64);
        // Arc length along the climb.
        let mut s = 0.0;
        // The straight run being built: its start, direction, profile and tread lines (run frame).
        let mut run: Option<StraightRun> = None;
        for op in &c.ops {
            let (p, h) = self.here();
            let s_here = s;
            if let Op::Flight { to, .. } | Op::Landing(to) | Op::Level(to) = op {
                s += p.distance(*to);
            }
            match op {
                Op::Band(b) => band = *b,
                Op::Flight { to, risers } => {
                    let rise = *risers as f64 * c.riser;
                    let r = run.get_or_insert_with(|| (p, (*to - p).normalize(), vec![(0.0, h)], Vec::new(), s_here));
                    let x0 = r.2.last().unwrap().0;
                    let x1 = (*to - r.0).dot(r.1);
                    r.3.extend(prims::tread_lines(x0, h, x1, h + rise, STAIR_W, *risers));
                    r.2.push((x1, h + rise));
                    self.step(EdgeKind::Flight, *to, h + rise, STAIR_W, *risers, Some(lo));
                }
                Op::Landing(to) => {
                    if let Some(r) = &mut run {
                        r.2.push(((*to - r.0).dot(r.1), h));
                    }
                    self.step(EdgeKind::Walk, *to, h, STAIR_W, 0, None);
                }
                Op::Level(to) => {
                    self.flush(run.take(), base, band, depth, bank);
                    self.step(EdgeKind::Walk, *to, h, STAIR_W, 0, None);
                }
                Op::Block(poly) => {
                    self.flush(run.take(), base, band, depth, bank);
                    if h > base + 1e-9 {
                        self.pieces.push(Piece::new(prims::prism(poly, base, h), Mat::Stone, Kind::Stair));
                    }
                    if let (0, Some(bank)) = (band, bank) {
                        self.fills.extend(fill::behind_block(poly, base, bank(s_here), depth, hull));
                    }
                }
            }
        }
        self.flush(run.take(), base, band, depth, bank);
    }

    /// Build a finished straight run as one solid, with its tread lines.
    fn flush(&mut self, run: Option<StraightRun>, base: f64, band: usize, depth: f64, bank: Option<&dyn Fn(f64) -> f64>) {
        let Some((p, t, profile, lines, s0)) = run else { return };
        let m = frame(DVec3::new(p.x, 0.0, p.y), t);
        if let (0, Some(bank)) = (band, bank) {
            // The frame's +z is t.perp(); the face is on the side away from the outward normal.
            let side = -t.perp().dot(outward(t, p)).signum();
            let (x0, x1) = (profile[0].0, profile[profile.len() - 1].0);
            let top = [(x0, bank(s0 + x0)), (x1, bank(s0 + x1))];
            self.fills.extend(fill::behind_run(&top, base, STAIR_W, side, depth, &m));
        }
        self.pieces.push(Piece::new(placed(prims::stair_run(&profile, STAIR_W, base), &m), Mat::Stone, Kind::Stair));
        for mut pts in lines {
            transform_pts(&mut pts, &m);
            self.lines.push(Line { cat: Cat::Contour, pts });
        }
    }
}

pub fn build(l: &Layout, par: &Params, rng: &mut Rng) -> Circulation {
    let n = l.angles.len();
    let nt = l.tiers.len();
    let dir0 = par.town_dir.to_radians();
    let unwrap = move |a: f64| (a - dir0 + PI).rem_euclid(TAU) - PI;
    // Path band of each tier: just inside its parapet (the summit: where the castle gate goes).
    let band_poly: Vec<Vec<DVec2>> = l
        .tiers
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if i + 1 == nt { l.polygon(&t.outer.iter().map(|r| r - SUMMIT_IN).collect::<Vec<_>>()) } else { l.polygon(&l.inset(&t.outer, PATH_IN)) }
        })
        .collect();
    let k0 = (0..n).min_by(|&a, &b| unwrap(l.angles[a]).abs().total_cmp(&unwrap(l.angles[b]).abs())).unwrap();

    // Columns (increasing angle) where a climb from tier `lo` with `legs` legs fits.
    let columns = |lo: usize, legs: usize| -> Vec<usize> {
        let need = GAP + legs as f64 * STAIR_W + SPARE + PATH_W + WALL_T + PATH_CLEAR;
        let (wl, wu) = (l.tiers[lo].width(), l.tiers[lo + 1].width());
        let ok = |k: usize| wl[k] >= need && (lo + 2 == nt || wu[k] >= PATH_W + WALL_T + PATH_CLEAR + SPARE) && unwrap(l.angles[k]).abs() <= MAX_SPREAD;
        if !ok(k0) {
            return vec![];
        }
        let (mut a, mut b) = (k0, k0);
        let mut count = 1;
        while count < n && ok((a + n - 1) % n) {
            a = (a + n - 1) % n;
            count += 1;
        }
        while count < n && ok((b + 1) % n) {
            b = (b + 1) % n;
            count += 1;
        }
        (0..count).map(|i| (a + i) % n).collect()
    };

    let mut climbs: Vec<Option<Climb>> = Vec::new();
    let mut dir: i32 = if rng.chance(0.5) { 1 } else { -1 };
    let mut max_legs = 0;
    for lo in 0..nt - 1 {
        let rise = l.tiers[lo + 1].y - l.tiers[lo].y;
        let inner = l.tiers[lo].inner.as_ref().unwrap();
        let shuffle = rng.f64();
        let mut found = None;
        'search: for &(rmax, tread) in &STEPS {
            let risers = (rise / rmax - 1e-9).ceil() as usize;
            let riser = rise / risers as f64;
            for legs in 1..=MAX_LEGS {
                let cols = columns(lo, legs);
                if cols.len() < 2 {
                    continue;
                }
                // Bands are offset square to the face's base line, so a band's edges run parallel to it.
                let base: Vec<DVec2> = cols.iter().map(|&k| l.point(k, inner[k], 0.0)).map(|p| DVec2::new(p.x, p.z)).collect();
                let bands: Vec<Vec<DVec2>> = (0..legs).map(|b| offset(&base, GAP + (b as f64 + 0.5) * STAIR_W)).collect();
                let Some(first) = plan(&bands, legs, dir, 0.0, risers, tread) else { continue };
                // Slack along the first band: start somewhere random within it (one-leg climbs).
                let mut got = first;
                if got.legs == 1 {
                    let travel: Vec<DVec2> = if dir > 0 { bands[legs - 1].clone() } else { bands[legs - 1].iter().rev().copied().collect() };
                    let r = Run { pts: &travel };
                    let used = arc_to(&r, got.top[0]) + STAIR_W / 2.0;
                    let slack = (r.total() - used).max(0.0);
                    for f in [shuffle, shuffle / 2.0] {
                        if let Some(p) = plan(&bands, legs, dir, slack * f, risers, tread) {
                            got = p;
                            break;
                        }
                    }
                }
                let Planned { ops, foot, top: [c, top_t, nrm], last_dir, legs: used_legs } = got;
                // Alley from the lower path band to the foot; pier from the top landing to the upper band.
                let fdir = foot_dir(&ops, foot);
                let out = outward(fdir, foot);
                let Some(da) = ray_hit(foot, out, &band_poly[lo]) else { continue };
                let Some(dp) = ray_hit(c, -nrm, &band_poly[lo + 1]) else { continue };
                found = Some(Climb { ops, riser, foot, alley: foot + out * da, top: c, top_t, arrive: c - nrm * dp, last_dir, legs: used_legs });
                break 'search;
            }
        }
        if let Some(c) = &found {
            dir = -c.last_dir;
            max_legs = max_legs.max(c.legs);
        }
        climbs.push(found);
    }

    let mut b = Builder { l, paths: Paths::default(), pieces: Vec::new(), lines: Vec::new(), fills: Vec::new(), cur: 0 };
    let unrouted = climbs.iter().filter(|c| c.is_none()).count();
    let Some(Some(c0)) = climbs.first() else {
        b.paths.unrouted = unrouted;
        return Circulation { paths: b.paths, pieces: b.pieces, lines: b.lines, fills: b.fills, max_legs };
    };

    // The town gate: on the apron's rim, beside the first climb, with the approach ramp outside it.
    let rim = l.polygon(&l.tiers[0].outer);
    let ug = unwrap(c0.alley.y.atan2(c0.alley.x)) + rng.range(-0.15, 0.15);
    let g_dir = DVec2::from_angle(ug + dir0);
    let gate = g_dir * ray_hit(DVec2::ZERO, g_dir, &rim).unwrap_or(0.0);
    let seg = (0..n).find(|&k| {
        let (a, bb) = (rim[k], rim[(k + 1) % n]);
        a.perp_dot(gate) >= -1e-9 && gate.perp_dot(bb) >= -1e-9
    });
    let t_rim = seg.map(|k| (rim[(k + 1) % n] - rim[k]).normalize()).unwrap_or(g_dir.perp());
    let n_rim = outward(t_rim, gate);
    let ramp_run = SKIRT_H / RAMP_DEG.to_radians().tan();
    let foot = gate + n_rim * ramp_run;
    b.cur = b.node(foot, -SKIRT_H);
    let ramp = prims::ramp(ramp_run, SKIRT_H, ROAD_W, 0.0);
    let ramp = placed(ramp, &frame(DVec3::new(foot.x, -SKIRT_H, foot.y), -n_rim));
    b.pieces.push(Piece::new(ramp, Mat::Stone, Kind::Stair));
    b.step(EdgeKind::Ramp, gate, 0.0, ROAD_W, 0, None);
    b.paths.gate = b.cur;
    if let Some(d) = ray_hit(gate, -n_rim, &band_poly[0]) {
        b.step(EdgeKind::Walk, gate - n_rim * d, 0.0, ROAD_W, 0, None);
    }

    for (lo, c) in climbs.iter().enumerate() {
        let Some(c) = c else { break };
        b.walk_band(&band_poly[lo], c.alley, &unwrap);
        b.step(EdgeKind::Walk, c.foot, l.tiers[lo].y, PATH_W, 0, None);
        // The fill reaches from the stair's inner side past the rock's top edge above, so its back
        // is always inside the rock (perpendicular distance is at least 0.85 of the radial).
        let up = &l.tiers[lo + 1];
        let inner = l.tiers[lo].inner.as_ref().unwrap();
        let rock_top = |k: usize| up.outer[k] - if l.walls.iter().any(|w| w.tier == lo + 1 && w.cols.contains(&k)) { WALL_T } else { 0.0 };
        let reach = (0..n).filter(|&k| l.town[k] > 0.0).map(|k| inner[k] - rock_top(k)).fold(0.0, f64::max);
        b.emit_climb(c, lo, (reach + GAP) / 0.85 + 0.5);
        // Top landing and pier.
        let (_, h) = b.here();
        let (top, t) = (c.top, c.top_t);
        let nrm = outward(t, top);
        let depth = (top - c.arrive).length();
        let poly = rect(top, t, nrm, -STAIR_W / 2.0, STAIR_W / 2.0, -depth, STAIR_W / 2.0);
        b.pieces.push(Piece::new(prims::prism(&poly, l.tiers[lo].y, h), Mat::Stone, Kind::Stair));
        b.step(EdgeKind::Walk, top, h, STAIR_W, 0, None);
        b.step(EdgeKind::Walk, c.arrive, h, STAIR_W, 0, None);
    }
    b.paths.summit = b.cur;
    b.paths.unrouted = unrouted;
    Circulation { paths: b.paths, pieces: b.pieces, lines: b.lines, fills: b.fills, max_legs }
}

/// Local frame at `origin` with +x along the plan direction `t` and +y up (a rotation, so
/// windings survive).
fn frame(origin: DVec3, t: DVec2) -> DMat4 {
    let x = DVec3::new(t.x, 0.0, t.y);
    DMat4::from_cols(x.extend(0.0), DVec3::Y.extend(0.0), x.cross(DVec3::Y).extend(0.0), origin.extend(1.0))
}

fn placed(mut tris: Vec<Tri>, m: &DMat4) -> Vec<Tri> {
    transform_tris(&mut tris, m);
    tris
}

/// Arc length along `r` to the point nearest `p`.
fn arc_to(r: &Run, p: DVec2) -> f64 {
    let mut best = (f64::INFINITY, 0.0);
    let mut acc = 0.0;
    for j in 0..r.pts.len() - 1 {
        let (a, len, t) = (r.pts[j], r.len(j), r.dir(j));
        let s = (p - a).dot(t).clamp(0.0, len);
        let d = (a + t * s).distance(p);
        if d < best.0 {
            best = (d, acc + s);
        }
        acc += len;
    }
    best.1
}

/// Direction of the first flight.
fn foot_dir(ops: &[Op], foot: DVec2) -> DVec2 {
    for op in ops {
        if let Op::Flight { to, .. } = op {
            return (*to - foot).normalize();
        }
    }
    DVec2::X
}
