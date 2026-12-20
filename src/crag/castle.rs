//! M4: the castle on the summit.
//!
//! The summit ring is simplified (no edge under `MIN_EDGE`; only convex corners are cut, so it
//! stays inside the summit) and inset to the curtain wall's centre line, far enough in that the
//! towers on it stand on the summit. The path arrives over the pier at the top of the last climb;
//! the curtain line's point nearest the pier's end is the gate: a gatehouse block square to the
//! wall there, with an arched passage through it, flanked by two towers on the line (it is set
//! back, then narrowed, where a corner of the summit would leave its front corners off the rock).
//! The curtain runs the long way round from one gate tower to the other, built straight in
//! elevation (its body, then a crenellated parapet along its outer edge) and bent onto the line.
//! Towers stand on its convex corners and along long runs. The keep, a tall box with one or two
//! round towers at its corners, stands off-centre away from the gate, square to the gate's axes,
//! which become the scene's guide axes (plan, decision 7).
//!
//! Solids here run into each other (the curtain into its towers, the keep's towers into the keep)
//! and the template only draws mesh edges, so the lines where they meet are added
//! ([`crate::collide::meet`]).

use glam::{DMat4, DVec2, DVec3};

use super::layout::{Block, Castle, Edge, EdgeKind, Layout, Node, Round, ray_hit};
use super::sites::{bend, cumulative, dist_to, point_in};
use super::terrain::{PATH_W, STAIR_W};
use crate::collide;
use crate::mesh::{Cat, Kind, Line, Mat, Piece, Tri, transform_tris};
use crate::params::Params;
use crate::prims::{self, Crenels, Opening};
use crate::rng::Rng;

/// Shortest edge of the simplified summit ring, and the turn below which a corner is dropped.
const MIN_EDGE: f64 = 8.0;
const FLAT_TURN_DEG: f64 = 8.0;
/// The curtain's centre line is this far inside the summit's edge: the widest tower stands on
/// the summit with a little to spare.
pub const LINE_IN: f64 = 3.6;
pub const CURTAIN_T: f64 = 2.4;
/// Height of the wall walk above the summit.
const WALL_H: (f64, f64) = (8.0, 11.0);
/// The parapet along the walk's outer edge: thickness, solid height, then the merlons.
const PARAPET_T: f64 = 0.7;
const PARAPET_H: f64 = 1.0;
pub const CRENELS: Crenels = Crenels { merlon: 0.9, gap: 0.7, h: 0.8, depth: 0.6 };
/// Tower radii on the curtain and at the gate.
pub const TOWER_R: (f64, f64) = (2.2, 2.9);
pub const GATE_R: (f64, f64) = (2.9, 3.2);
/// Target spacing of towers along long runs.
const SPACING: (f64, f64) = (14.0, 18.0);
/// A convex corner turning at least this much gets a tower.
const CORNER_TURN_DEG: f64 = 15.0;
/// The gatehouse's corners stay this far inside the summit's edge; it may be set back this far
/// from straddling the curtain line (the gate stays in its passage).
const GATE_EDGE: f64 = 0.3;
const MAX_SET_BACK: f64 = GATE_D / 2.0 - 0.5;
/// Curtain line points closer than this are merged.
const MIN_STEP: f64 = 1.0;
/// Clear arc length between neighbouring towers' discs.
const TOWER_GAP: f64 = 3.0;
/// Gate passage width, the masonry beside it before the flanking towers, and the gatehouse's
/// depth through the wall.
pub const OPENING: f64 = 3.2;
const JAMB: f64 = 1.0;
pub const GATE_D: f64 = CURTAIN_T + 2.2;
/// The keep keeps this far from the curtain, its towers and the gatehouse.
pub const KEEP_CLEAR: f64 = 1.5;
/// Cylinder sides (22.5° apart: under the crease angle, so towers draw as round).
pub const SIDES: usize = 16;
/// How far a conical roof overhangs its tower.
pub const EAVE: f64 = 0.35;

pub struct Built {
    pub pieces: Vec<Piece>,
    pub lines: Vec<Line>,
    /// Yaw of the keep's axes (the guide axes).
    pub yaw: f64,
    /// Angle between the path and the curtain's normal at the gate, in degrees.
    pub gate_skew: f64,
}

fn flat(p: DVec3) -> DVec2 {
    DVec2::new(p.x, p.z)
}

/// Sine of the turn at vertex `i` of a counter-clockwise polygon (positive: a convex corner).
fn turn(p: &[DVec2], i: usize) -> f64 {
    let n = p.len();
    let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
    (b - a).normalize().perp_dot((c - b).normalize())
}

/// Drop convex corners beside short edges, and nearly straight ones, smallest turn first.
/// Cutting a convex corner keeps the polygon inside the original.
fn simplify(poly: &[DVec2]) -> Vec<DVec2> {
    let mut p = poly.to_vec();
    let flat_turn = FLAT_TURN_DEG.to_radians().sin();
    while p.len() > 5 {
        let n = p.len();
        let best = (0..n)
            .filter_map(|i| {
                let t = turn(&p, i);
                let short = p[i].distance(p[(i + n - 1) % n]).min(p[i].distance(p[(i + 1) % n])) < MIN_EDGE;
                (t > 0.0 && (short || t < flat_turn)).then_some((i, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((i, _)) => {
                p.remove(i);
            }
            None => break,
        }
    }
    p
}

/// The counter-clockwise polygon `poly` with every edge moved `d` to its left (inward for d > 0),
/// corners mitred.
pub fn offset(poly: &[DVec2], d: f64) -> Vec<DVec2> {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b, c) = (poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]);
            let (n1, n2) = ((b - a).normalize().perp(), (c - b).normalize().perp());
            b + (n1 + n2) * (d / (1.0 + n1.dot(n2)))
        })
        .collect()
}

/// A closed polygon's cumulative arc lengths (n + 1 entries, the last its perimeter).
fn closed_cum(poly: &[DVec2]) -> Vec<f64> {
    let mut pts = poly.to_vec();
    pts.push(poly[0]);
    cumulative(&pts)
}

/// Edge and fraction along it at arc length `s` (taken modulo the perimeter).
fn locate(cum: &[f64], s: f64) -> (usize, f64) {
    let n = cum.len() - 1;
    let s = s.rem_euclid(cum[n]);
    let j = (0..n).find(|&j| s <= cum[j + 1]).unwrap_or(n - 1);
    (j, (s - cum[j]) / (cum[j + 1] - cum[j]))
}

fn at(poly: &[DVec2], cum: &[f64], s: f64) -> DVec2 {
    let (j, f) = locate(cum, s);
    poly[j].lerp(poly[(j + 1) % poly.len()], f)
}

/// Arc length of the point on the closed polygon nearest `p`.
pub fn arc_of(poly: &[DVec2], p: DVec2) -> f64 {
    let mut pts = poly.to_vec();
    pts.push(poly[0]);
    super::sites::project(&pts, &cumulative(&pts), p).0
}

/// Segment and fraction along it at arc length `s` of an open polyline with cumulative lengths `cum`.
fn locate_open(cum: &[f64], s: f64) -> (usize, f64) {
    let j = (0..cum.len() - 1).find(|&j| s <= cum[j + 1]).unwrap_or(cum.len() - 2);
    (j, ((s - cum[j]) / (cum[j + 1] - cum[j])).clamp(0.0, 1.0))
}

/// The open polyline `pts` moved `d` to its left, corners mitred and the ends square.
pub fn offset_open(pts: &[DVec2], d: f64) -> Vec<DVec2> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let n1 = (pts[i.max(1)] - pts[i.max(1) - 1]).normalize().perp();
            let n2 = (pts[(i + 1).min(n - 1)] - pts[(i + 1).min(n - 1) - 1]).normalize().perp();
            pts[i] + (n1 + n2) * (d / (1.0 + n1.dot(n2)))
        })
        .collect()
}

/// Distance from `p` to the segment ab.
pub fn seg_dist(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let f = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * f).distance(p)
}

/// Local frame at `c` (height `y`) with +x along `u` and +z along `u.perp()`: a rotation, so
/// windings survive.
pub fn frame(c: DVec2, y: f64, u: DVec2) -> DMat4 {
    let x = DVec3::new(u.x, 0.0, u.y);
    DMat4::from_cols(x.extend(0.0), DVec3::Y.extend(0.0), x.cross(DVec3::Y).extend(0.0), DVec3::new(c.x, y, c.y).extend(1.0))
}

pub fn placed(mut tris: Vec<Tri>, m: &DMat4) -> Vec<Tri> {
    transform_tris(&mut tris, m);
    tris
}

/// A tower `h.0..h.1` high, with a spire (overhang ratio `spire.1..spire.2`) with probability
/// `spire.0`.
fn round(rng: &mut Rng, c: DVec2, r: f64, h: (f64, f64), spire: (f64, f64, f64)) -> Round {
    let h = rng.range(h.0, h.1);
    let (p, lo, hi) = spire;
    let spire = if rng.chance(p) { (r + EAVE) * rng.range(lo, hi) } else { 0.0 };
    Round { c, r, h, spire }
}

/// Lay out the castle, add its path from the gate to the keep's door, and build its solids.
pub fn build(l: &mut Layout, par: &Params, rng: &mut Rng) -> Built {
    let nt = l.tiers.len();
    let base = l.summit().y;
    let line = offset(&simplify(&l.polygon(&l.summit().outer)), LINE_IN);
    let cum = closed_cum(&line);
    let per = cum[line.len()];

    // Where the path arrives: the end of the pier at the top of the last climb (without a
    // route, the curtain line's point toward the town).
    let p = &l.paths;
    let routed = p.nodes.get(p.summit).is_some_and(|n| n.tier == Some(nt - 1));
    let (arrive, d) = match p.edges.iter().find(|e| e.b == p.summit).filter(|_| routed) {
        Some(e) => {
            let (a, b) = (flat(p.nodes[e.a].p), flat(p.nodes[e.b].p));
            (b, (b - a).normalize())
        }
        None => {
            let t = DVec2::from_angle(par.town_dir.to_radians());
            (t * ray_hit(DVec2::ZERO, t, &line).unwrap_or(0.0), -t)
        }
    };
    // The gate: the curtain line's point nearest the pier's end, square to the wall there, so
    // the path goes straight in. Its axes: x along the wall, z (`n`) in.
    let sg = arc_of(&line, arrive);
    let g = at(&line, &cum, sg);
    let (j, _) = locate(&cum, sg);
    let u = (line[(j + 1) % line.len()] - line[j]).normalize();
    let n = u.perp();
    // The path's turn at the gate (the pier comes in square to the face below, not to the wall).
    let gate_skew = n.dot(d).clamp(-1.0, 1.0).acos().to_degrees();

    // Gate towers on the curtain line either side, clear of the passage and its jambs.
    let height = rng.range(WALL_H.0, WALL_H.1);
    let rg = rng.range(GATE_R.0, GATE_R.1);
    let need = OPENING / 2.0 + JAMB + rg;
    let side = |sign: f64| -> f64 {
        let mut s = need;
        while (at(&line, &cum, sg + sign * s) - g).dot(u) * sign < need - 1e-9 && s < 4.0 * need {
            s += 0.25;
        }
        s
    };
    let (s_fwd, s_back) = (side(1.0), side(-1.0));
    let (qa, qb) = (at(&line, &cum, sg + s_fwd), at(&line, &cum, sg - s_back));
    let hx = (qa - g).dot(u).min(-(qb - g).dot(u));
    // Its front stands out from the curtain, less where the summit's edge falls away beside it.
    let summit = l.polygon(&l.summit().outer);
    // Set back first, then narrowed (its ends then stop short of the towers' centres).
    let fits = |shift: f64, hx: f64| Block { c: g + n * shift, u, half: DVec2::new(hx, GATE_D / 2.0), h: 0.0 }.corners().iter().all(|&q| point_in(&summit, q) && dist_to(&summit, q) >= GATE_EDGE);
    let (mut shift, mut hx) = (0.0, hx);
    while shift < MAX_SET_BACK && !fits(shift, hx) {
        shift += 0.1;
    }
    while hx > OPENING / 2.0 + JAMB / 2.0 && !fits(shift, hx) {
        hx -= 0.1;
    }
    let gate_at = |shift: f64| Block { c: g + n * shift, u, half: DVec2::new(hx, GATE_D / 2.0), h: 0.0 };
    let gate = Block { h: height + rng.range(2.0, 3.0), ..gate_at(shift) };
    // The curtain's centre line, from the forward gate tower the long way round to the other.
    let wall = {
        let (a0, a1) = (sg + s_fwd, sg - s_back + per);
        let mut ss = vec![a0];
        for k in 0..3 {
            ss.extend(cum[..line.len()].iter().map(|c| c + per * (k as f64 - 1.0)).filter(|&s| s > a0 + MIN_STEP && s < a1 - MIN_STEP));
        }
        ss.push(a1);
        ss.sort_by(f64::total_cmp);
        ss.iter().map(|&s| at(&line, &cum, s)).collect::<Vec<_>>()
    };

    // Towers: the gate pair, convex corners with room, then more along long runs.
    let wcum = cumulative(&wall);
    let len = *wcum.last().unwrap();
    let corner = CORNER_TURN_DEG.to_radians().sin();
    let point = |s: f64| {
        let (j, f) = locate_open(&wcum, s);
        wall[j].lerp(wall[j + 1], f)
    };
    // Room for a tower of radius `r` at arc `s`, given those placed: along the wall and across it.
    let room = |placed: &[(f64, f64)], s: f64, r: f64| {
        placed.iter().all(|&(s2, r2)| (s - s2).abs() >= r + r2 + TOWER_GAP && point(s).distance(point(s2)) >= r + r2 + TOWER_GAP)
    };
    let mut kept: Vec<(f64, f64)> = vec![(0.0, rg), (len, rg)];
    for i in 1..wall.len() - 1 {
        let turn = (wall[i] - wall[i - 1]).normalize().perp_dot((wall[i + 1] - wall[i]).normalize());
        let r = rng.range(TOWER_R.0, TOWER_R.1);
        if turn >= corner && room(&kept, wcum[i], r) {
            kept.push((wcum[i], r));
        }
    }
    kept.sort_by(|a, b| a.0.total_cmp(&b.0));
    let spacing = rng.range(SPACING.0, SPACING.1);
    let mut stations = kept.clone();
    for k in kept.windows(2) {
        let gap = k[1].0 - k[0].0;
        let n = (gap / spacing).round().max(1.0) as usize;
        for i in 1..n {
            let (s, r) = (k[0].0 + gap * i as f64 / n as f64, rng.range(TOWER_R.0, TOWER_R.1));
            if room(&stations, s, r) {
                stations.push((s, r));
            }
        }
    }
    stations.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Gate towers first.
    let gate_h = gate.h;
    let mut towers = vec![round(rng, qa, rg, (gate_h + 3.0, gate_h + 5.0), (0.5, 1.6, 2.4)), round(rng, qb, rg, (gate_h + 3.0, gate_h + 5.0), (0.5, 1.6, 2.4))];
    let n_st = stations.len();
    for &(s, r) in &stations[1..n_st - 1] {
        towers.push(round(rng, point(s), r, (height + 2.5, height + 5.5), (0.55, 1.6, 2.4)));
    }

    // The keep: off-centre, away from the gate, square to its axes.
    let court = offset(&wall, CURTAIN_T / 2.0);
    let cen = court.iter().copied().sum::<DVec2>() / court.len() as f64;
    let reach = dist_to(&court, cen);
    let gate_in = gate.c + n * (GATE_D / 2.0 + 1.0);
    let gate_obb = |b: &Block, pad: f64| collide::Obb::new(&frame(b.c, 0.0, b.u), DVec3::ZERO, DVec3::new(b.half.x + pad, 1.0, b.half.y + pad));
    let mut keep: Option<(Block, Vec<Round>)> = None;
    let mut scale = 1.0;
    'fit: for _ in 0..8 {
        let half = DVec2::new(rng.range(5.0, 6.5), rng.range(4.0, 5.5)) * scale;
        let h = rng.range(16.0, 22.0);
        let (r1, r2) = (rng.range(2.6, 3.4) * scale.max(0.8), rng.range(2.0, 2.6) * scale.max(0.8));
        let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let second = rng.chance(0.5);
        let t1 = round(rng, DVec2::ZERO, r1, (h + 5.0, h + 9.0), (1.0, 2.5, 3.5));
        let t2 = round(rng, DVec2::ZERO, r2, (h + 2.0, h + 5.0), (0.6, 2.0, 3.0));
        for tries in 0..50 {
            // Off-centre: the first tries lie beyond the centre from the gate, later ones anywhere.
            let lo = if tries < 25 { 0.0 } else { -0.6 };
            let c = cen + n * (rng.range(lo, 0.7) * reach) + u * (rng.range(-0.6, 0.6) * reach);
            let blk = Block { c, u, half, h };
            let mut kt = vec![Round { c: c + u * (side * half.x) + n * half.y, ..t1 }];
            if second {
                kt.push(Round { c: c - u * (side * half.x) - n * half.y, ..t2 });
            }
            let door = c - n * half.y;
            let blk_ok = blk.corners().iter().all(|&q| point_in(&court, q) && dist_to(&court, q) >= KEEP_CLEAR)
                && court.iter().all(|&q| blk.dist(q) >= KEEP_CLEAR)
                && towers.iter().all(|t| blk.dist(t.c) >= t.r + KEEP_CLEAR)
                && !gate_obb(&blk, KEEP_CLEAR).intersects(&gate_obb(&gate, 0.0))
                && (c - gate_in).dot(n) >= half.y + 2.0;
            let towers_ok = kt.iter().all(|k| {
                point_in(&court, k.c)
                    && dist_to(&court, k.c) >= k.r + KEEP_CLEAR
                    && towers.iter().all(|t| t.c.distance(k.c) >= t.r + k.r + KEEP_CLEAR)
                    && gate.dist(k.c) >= k.r + KEEP_CLEAR
            });
            let walk_ok = towers.iter().chain(&kt).all(|t| seg_dist(t.c, gate_in, door) >= t.r + PATH_W / 2.0 + 0.3);
            if blk_ok && towers_ok && walk_ok {
                keep = Some((blk, kt));
                break 'fit;
            }
        }
        scale *= 0.88;
    }

    // The path through the gate to the keep's door.
    if routed {
        let summit = l.paths.summit;
        let mut walk = |from: usize, to: DVec2, width: f64| -> usize {
            let p = &mut l.paths;
            p.nodes.push(Node { p: DVec3::new(to.x, base, to.y), tier: Some(nt - 1) });
            let i = p.nodes.len() - 1;
            p.edges.push(Edge { kind: EdgeKind::Walk, a: from, b: i, width, risers: 0, on_tier: None });
            i
        };
        // Onto the gate's axis first, if the pier ends beside it (at a corner of the line).
        let on_axis = gate.c + n * (arrive - gate.c).dot(n);
        let mut at = summit;
        if on_axis.distance(arrive) > 0.01 {
            at = walk(at, on_axis, STAIR_W);
        }
        let inside = walk(at, gate_in, STAIR_W);
        if let Some((k, _)) = &keep {
            walk(inside, k.c - n * k.half.y, PATH_W);
        }
    }

    let (keep, keep_towers) = keep.map(|(b, t)| (vec![b], t)).unwrap_or_default();
    let castle = Castle { wall, thick: CURTAIN_T, height, towers, gate, opening: OPENING, keep, keep_towers };
    let pieces = pieces(&castle, base, rng);
    let mut lines = Vec::new();
    for (i, a) in pieces.iter().enumerate() {
        for b in &pieces[i + 1..] {
            lines.extend(collide::meet(&a.tris, &b.tris).into_iter().map(|s| Line { cat: Cat::Edge, pts: s.to_vec() }));
        }
    }
    l.castle = Some(castle);
    Built { pieces, lines, yaw: (-u.y).atan2(u.x), gate_skew }
}

fn round_pieces(t: &Round, base: f64, out: &mut Vec<Piece>) {
    let m = DMat4::from_translation(DVec3::new(t.c.x, base, t.c.y));
    out.push(Piece::new(placed(prims::cylinder(t.r, t.h, SIDES), &m), Mat::Stone, Kind::Wall));
    if t.spire > 0.0 {
        out.push(Piece::new(placed(prims::cone(t.r + EAVE, t.h, t.spire, SIDES), &m), Mat::Roof, Kind::Roof));
    } else {
        out.push(Piece::new(placed(prims::merlon_ring(t.r, t.h, CRENELS), &m), Mat::Stone, Kind::Wall));
    }
}

fn pieces(c: &Castle, base: f64, rng: &mut Rng) -> Vec<Piece> {
    let mut out = Vec::new();
    // The curtain: body, then the crenellated parapet on its outer edge.
    let t = c.thick;
    let (pts, outer, inner) = (&c.wall, offset_open(&c.wall, -t / 2.0), offset_open(&c.wall, t / 2.0));
    let cum = cumulative(pts);
    let len = *cum.last().unwrap();
    let breaks = &cum[1..cum.len() - 1];
    let body = prims::arcade_wall(len, c.height, t, &[], breaks);
    out.push(Piece::new(bend(body, &outer, &inner, &cum, base, t), Mat::Stone, Kind::Wall));
    let parapet = prims::crenellated(len, PARAPET_H, PARAPET_T, CRENELS, breaks);
    out.push(Piece::new(bend(parapet, &outer, &inner, &cum, base + c.height, t), Mat::Stone, Kind::Wall));
    for tw in &c.towers {
        round_pieces(tw, base, &mut out);
    }
    // The gatehouse: a block with an arched passage, crenellated.
    let g = &c.gate;
    let o = Opening { x0: 0.0, w: c.opening, sill: 0.0, spring: rng.range(2.6, 3.2), pointed: rng.chance(0.5) };
    let corner = g.c - g.u * g.half.x - g.u.perp() * g.half.y;
    out.push(Piece::new(placed(prims::arched_wall(2.0 * g.half.x, g.h, 2.0 * g.half.y, o), &frame(corner, base, g.u)), Mat::Stone, Kind::Wall));
    let m = frame(g.c, base, g.u);
    out.push(Piece::new(placed(prims::merlon_rect(g.half.x, g.half.y, g.h, CRENELS), &m), Mat::Stone, Kind::Wall));
    // The keep: a tall box with a roof or crenellations, and its towers.
    for k in &c.keep {
        let m = frame(k.c, base, k.u);
        out.push(Piece::new(placed(prims::cuboid(k.half.x, k.h, k.half.y), &m), Mat::Stone, Kind::Body));
        if rng.chance(0.55) {
            let (roof, _) = prims::roof(2.0 * k.half.x, 2.0 * k.half.y, k.h, rng.range(0.8, 1.1), rng.chance(0.4), EAVE);
            out.push(Piece::new(placed(roof, &m), Mat::Roof, Kind::Roof));
        } else {
            out.push(Piece::new(placed(prims::merlon_rect(k.half.x, k.half.y, k.h, CRENELS), &m), Mat::Stone, Kind::Wall));
        }
    }
    for tw in &c.keep_towers {
        round_pieces(tw, base, &mut out);
    }
    out
}
