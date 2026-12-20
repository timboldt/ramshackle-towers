//! M5: the town. Plots along each terrace strip, houses on some of them, lanes to their doors, and
//! the town gate on the apron's rim.
//!
//! Plots are cut along a strip's outer edge (the path side), one after another. Each faces the
//! path: its front is square to the guide axis nearest the path's outward normal there (plan,
//! decision 7; `axis_jitter` turns it toward the path itself), and it is pushed back from the path
//! until its roof, eaves included, lies inside the strip. So a house's back is to the rock, it
//! stands on the flat terrace, and it is clear of every corridor and stair by construction (the
//! strip is). Plots stagger where the band curves, as street fronts do. Some plots stay yards: the
//! share built on falls off downhill and toward the cliff flank.
//!
//! The walks only run between climbs, so lanes are added along each path band to reach the doors
//! beyond them.
//!
//! The town gate is an arched wall across the approach ramp, just outside the apron's rim and
//! standing on the skirt's foot, between two round towers.

use std::f64::consts::{PI, TAU};

use glam::{DMat4, DVec2, DVec3};
use serde::Serialize;

use super::castle::{CRENELS, EAVE as TOWER_EAVE, SIDES, frame, placed};
use super::layout::{Block, Edge, EdgeKind, House, Layout, Node, Plot, Round, TownGate, ray_hit};
use super::sites::{crosses, cumulative, dist_to, point_in};
use super::terrain::{PATH_IN, PATH_W, SKIRT_H};
use crate::collide;
use crate::mesh::{Cat, Kind, Line, Mat, Piece, Tri};
use crate::params::Params;
use crate::prims::{self, Opening};
use crate::rng::Rng;

/// A house's front width and depth (front to back), in metres.
const WIDTH: (f64, f64) = (4.0, 7.0);
const DEPTH: (f64, f64) = (5.5, 8.0);
const MIN_DEPTH: f64 = 4.5;
/// Storeys and their height.
const STOREYS: (usize, usize) = (2, 4);
const STOREY_H: (f64, f64) = (2.8, 3.2);
/// Roof overhang past the walls.
pub const EAVE: f64 = 0.3;
/// The ground storey of a jettied house is set back this far.
const JETTY: (f64, f64) = (0.4, 0.6);
/// Gap between neighbouring plots along the strip; sometimes a wider one (a passage or garden).
const GAP: (f64, f64) = (0.3, 1.0);
const WIDE_GAP: (f64, f64) = (2.0, 4.0);
/// A plot's roof keeps this far inside its strip.
const STRIP_MARGIN: f64 = 0.05;
/// How far a plot may be pushed back from the path to fit, in steps of `PUSH_STEP`.
const MAX_PUSH: f64 = 3.0;
const PUSH_STEP: f64 = 0.1;
/// Lines drawn on a face stand this far off it.
const LIFT: f64 = 0.03;
/// Door: width, height to the springing of its round head.
const DOOR: (f64, f64) = (1.1, 1.9);
/// Windows: width, height, and the sill above each storey's floor.
const WINDOW: (f64, f64, f64) = (0.7, 1.1, 0.9);
/// A door is at most this far from a walk's corridor (a forecourt where a house stands at an angle
/// to its street).
pub const DOOR_REACH: f64 = 2.5;
/// Lanes run this far past the last door they serve.
const LANE_PAST: f64 = 1.5;
/// Town gate: the passage, the masonry each side of it, the wall's thickness, and its top and
/// its towers' above the apron.
const GATE_OPENING: f64 = 3.8;
const GATE_JAMB: f64 = 0.8;
const GATE_T: f64 = 1.5;
const GATE_TOP: f64 = 5.0;
const GATE_TOWER_R: (f64, f64) = (2.2, 2.6);
const GATE_TOWER_TOP: (f64, f64) = (8.0, 10.0);
/// A gate tower may stand this far into the apron.
const GATE_EMBED: f64 = 0.3;

#[derive(Clone, Debug, Default, Serialize)]
pub struct TownStats {
    pub plots: usize,
    pub houses: usize,
    /// Plot positions where nothing fitted.
    pub no_fit: usize,
    /// Plots left as yards because a door would be too far from the path.
    pub far: usize,
    /// Lanes added to reach doors beyond the walks, and their total length.
    pub lanes: usize,
    pub lane_len: f64,
}

pub struct Built {
    /// The houses.
    pub pieces: Vec<Piece>,
    /// The town gate (its junctions with the rock and the ramp are left to the caller).
    pub gate: Vec<Piece>,
    pub lines: Vec<Line>,
    pub stats: TownStats,
}

/// Angle `a` unwrapped to (-π, π] about `dir`.
fn unwrap(a: f64, dir: f64) -> f64 {
    (a - dir + PI).rem_euclid(TAU) - PI
}

fn angle(p: DVec2) -> f64 {
    p.y.atan2(p.x)
}

/// The point of the closed polygon `poly` nearest `q`.
fn foot_on(poly: &[DVec2], q: DVec2) -> DVec2 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let t = ((q - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            a + (b - a) * t
        })
        .min_by(|a, b| a.distance(q).total_cmp(&b.distance(q)))
        .unwrap()
}

/// Is the rectangle `r` inside the simple polygon `poly`: corners inside, no edge crossing it?
pub fn rect_in(poly: &[DVec2], r: &[DVec2; 4]) -> bool {
    let n = poly.len();
    r.iter().all(|&q| point_in(poly, q)) && (0..4).all(|i| (0..n).all(|j| !crosses(r[i], r[(i + 1) % 4], poly[j], poly[(j + 1) % n])))
}

/// The front direction for a plot whose path side has outward normal `nrm`: the guide axis
/// nearest it, turned toward it by `jitter`.
fn front_dir(g: DVec2, nrm: DVec2, jitter: f64) -> DVec2 {
    let axis = [g, g.perp(), -g, -g.perp()].into_iter().max_by(|a, b| a.dot(nrm).total_cmp(&b.dot(nrm))).unwrap();
    axis.lerp(nrm, jitter.clamp(0.0, 1.0)).normalize()
}

pub fn build(l: &mut Layout, par: &Params, guide_yaw: f64, rng: &mut Rng) -> Built {
    let mut stats = TownStats::default();
    let mut pieces = Vec::new();
    let mut lines = Vec::new();
    let g = DVec2::new(guide_yaw.cos(), -guide_yaw.sin());
    let dir = par.town_dir.to_radians();
    let nt = l.tiers.len();

    // Plots, strip by strip, along the outer (path) edge from a0 to a1.
    let mut plots: Vec<Plot> = Vec::new();
    for (si, s) in l.strips.iter().enumerate() {
        let poly = s.poly.clone();
        let m = poly.len() / 2;
        let front: Vec<DVec2> = poly[m..].iter().rev().copied().collect();
        let cum = cumulative(&front);
        let len = *cum.last().unwrap();
        let first = plots.len();
        let mut at = rng.range(0.0, 1.5);
        loop {
            let (w, want_d) = (rng.range(WIDTH.0, WIDTH.1), rng.range(DEPTH.0, DEPTH.1));
            if at + w > len {
                break;
            }
            match fit(&poly, &front, &cum, at + w / 2.0, w, want_d, g, par.axis_jitter, &plots[first..]) {
                Some(roof) => {
                    plots.push(Plot { tier: s.tier, strip: si, roof, house: None });
                    at += w + if rng.chance(0.15) { rng.range(WIDE_GAP.0, WIDE_GAP.1) } else { rng.range(GAP.0, GAP.1) };
                }
                None => {
                    stats.no_fit += 1;
                    at += 1.0;
                }
            }
        }
    }

    // Houses on some plots: denser uphill (toward the castle) and toward the town's middle.
    let mut houses = Vec::new();
    for p in &mut plots {
        let up = p.tier as f64 / (nt - 2).max(1) as f64;
        let mid = unwrap(angle(p.roof.c), dir).cos().max(0.0);
        if !rng.chance(par.houses * (0.7 + 0.3 * up) * (0.8 + 0.2 * mid)) {
            continue;
        }
        let body = Block { half: p.roof.half - DVec2::splat(EAVE), ..p.roof };
        let storeys = STOREYS.0 + rng.below(STOREYS.1 - STOREYS.0 + 1);
        let storey_h = rng.range(STOREY_H.0, STOREY_H.1);
        let jetty = if rng.chance(0.45) { rng.range(JETTY.0, JETTY.1) } else { 0.0 };
        let (fwd, side) = (-body.u.perp(), body.u);
        // The door: on the ground storey's front, as near the path as its jambs allow.
        let face = body.c + fwd * (body.half.y - jetty);
        let span = body.half.x - DOOR.0 / 2.0 - 0.3;
        let band = l.polygon(&l.inset(&l.tiers[p.tier].outer, PATH_IN));
        let doors = (0..=6).map(|i| face + side * span * (i as f64 / 3.0 - 1.0));
        let door = doors.min_by(|a, b| dist_to(&band, *a).total_cmp(&dist_to(&band, *b))).unwrap();
        // Pushed too far back from the path to fit, or reached from the band beyond the strip's
        // end (where lanes stop): a yard.
        let s = &l.strips[p.strip];
        let along = unwrap(angle(foot_on(&band, door)), (s.a0 + s.a1) / 2.0);
        let half = (s.a1 - s.a0) / 2.0;
        if dist_to(&band, door) - PATH_W / 2.0 > DOOR_REACH - 0.1 || along.abs() > half {
            stats.far += 1;
            continue;
        }
        let h = storeys as f64 * storey_h;
        p.house = Some(houses.len());
        houses.push(House { tier: p.tier, body: Block { h, ..body }, storeys, storey_h, jetty, door, pitch: rng.range(0.9, 1.3), hip: rng.chance(0.2) });
    }
    stats.plots = plots.len();
    stats.houses = houses.len();

    for h in &houses {
        house_pieces(l, h, rng, &mut pieces, &mut lines);
    }

    lanes(l, &houses, dir, &mut stats);
    l.plots = plots;
    l.houses = houses;

    let gate = town_gate(l, rng).unwrap_or_default();
    Built { pieces, gate, lines, stats }
}

/// The roof footprint of a plot `w` wide whose front's middle is nearest arc length `s` along the
/// strip's front edge, or None if it does not fit (at most `want_d` deep, at least `MIN_DEPTH`).
#[allow(clippy::too_many_arguments)]
fn fit(poly: &[DVec2], front: &[DVec2], cum: &[f64], s: f64, w: f64, want_d: f64, g: DVec2, jitter: f64, placed: &[Plot]) -> Option<Block> {
    let at = |s: f64| {
        let s = s.clamp(0.0, *cum.last().unwrap());
        let j = (0..front.len() - 1).find(|&j| s <= cum[j + 1]).unwrap_or(front.len() - 2);
        front[j].lerp(front[j + 1], (s - cum[j]) / (cum[j + 1] - cum[j]))
    };
    let q = at(s);
    // Square to the chord across the whole frontage, so a corner of the band under the plot
    // counts for what it is.
    let t = (at(s + w / 2.0) - at(s - w / 2.0)).normalize();
    let nrm = DVec2::new(t.y, -t.x);
    let f = front_dir(g, nrm, jitter);
    let u = f.perp();
    let mut d = want_d;
    while d >= MIN_DEPTH - 1e-9 {
        let half = DVec2::new(w / 2.0 + EAVE, d / 2.0 + EAVE);
        let mut e = 0.0;
        while e <= MAX_PUSH + 1e-9 {
            let roof = Block { c: q - f * (e + half.y), u, half, h: 0.0 };
            if rect_in(poly, &roof.grown(STRIP_MARGIN).corners()) {
                return (!placed.iter().any(|p| p.roof.grown(0.1).overlaps(&roof))).then_some(roof);
            }
            e += PUSH_STEP;
        }
        d -= 0.5;
    }
    None
}

/// A house's solids and the lines on its front: door, windows, and the jetty's floor line.
fn house_pieces(l: &Layout, h: &House, rng: &mut Rng, pieces: &mut Vec<Piece>, lines: &mut Vec<Line>) {
    let y = l.tiers[h.tier].y;
    let b = &h.body;
    let m = frame(b.c, y, b.u);
    let (hx, hz) = (b.half.x, b.half.y);
    // Local frame: x along the front, z = u.perp() (the front is at z = -hz).
    if h.jetty > 0.0 {
        let ground = DMat4::from_translation(DVec3::new(0.0, 0.0, h.jetty / 2.0));
        pieces.push(Piece::new(placed(placed(prims::cuboid(hx, h.storey_h, hz - h.jetty / 2.0), &ground), &m), Mat::Stone, Kind::Body));
        let mut upper = prims::cuboid(hx, b.h - h.storey_h, hz);
        upper.iter_mut().flatten().for_each(|p| p.y += h.storey_h);
        pieces.push(Piece::new(placed(upper, &m), Mat::Plank, Kind::Body));
    } else {
        pieces.push(Piece::new(placed(prims::cuboid(hx, b.h, hz), &m), Mat::Stone, Kind::Body));
    }
    let (roof, _) = prims::roof(2.0 * hx, 2.0 * hz, b.h, h.pitch, h.hip, EAVE);
    pieces.push(Piece::new(placed(roof, &m), Mat::Roof, Kind::Roof));

    let mut local: Vec<Vec<DVec3>> = Vec::new();
    // The door, round-headed, on the ground storey's front.
    let face0 = -hz + h.jetty - LIFT;
    let dx = (h.door - b.c).dot(b.u);
    let (dw, dh) = DOOR;
    let mut door = vec![DVec3::new(dx - dw / 2.0, 0.0, face0), DVec3::new(dx - dw / 2.0, dh, face0)];
    door.extend((1..8).map(|i| {
        let a = PI - PI * i as f64 / 8.0;
        DVec3::new(dx + dw / 2.0 * a.cos(), dh + dw / 2.0 * a.sin(), face0)
    }));
    door.extend([DVec3::new(dx + dw / 2.0, dh, face0), DVec3::new(dx + dw / 2.0, 0.0, face0)]);
    local.push(door);
    // Windows on the upper storeys' front, a few left out.
    let (ww, wh, sill) = WINDOW;
    let n = ((2.0 * hx / 1.8).floor() as usize).clamp(1, 3);
    for k in 1..h.storeys {
        let y0 = k as f64 * h.storey_h + sill;
        for i in 0..n {
            if rng.chance(0.2) {
                continue;
            }
            let cx = -hx + (i as f64 + 0.5) * 2.0 * hx / n as f64;
            let z = -hz - LIFT;
            let p = |x: f64, y: f64| DVec3::new(x, y, z);
            local.push(vec![p(cx - ww / 2.0, y0), p(cx + ww / 2.0, y0), p(cx + ww / 2.0, y0 + wh), p(cx - ww / 2.0, y0 + wh), p(cx - ww / 2.0, y0)]);
        }
    }
    for pts in local {
        lines.push(Line { cat: Cat::Detail, pts: pts.into_iter().map(|p| m.transform_point3(p)).collect() });
    }
}

/// Lanes along each path band out to the doors beyond its walks, from the band's last walk node.
fn lanes(l: &mut Layout, houses: &[House], dir: f64, stats: &mut TownStats) {
    let nt = l.tiers.len();
    for i in 0..nt - 1 {
        let doors: Vec<DVec2> = houses.iter().filter(|h| h.tier == i).map(|h| h.door).collect();
        if doors.is_empty() {
            continue;
        }
        let band = l.polygon(&l.inset(&l.tiers[i].outer, PATH_IN));
        let y = l.tiers[i].y;
        let p = &l.paths;
        let on_band: Vec<usize> = (0..p.nodes.len()).filter(|&k| p.nodes[k].tier == Some(i) && dist_to(&band, DVec2::new(p.nodes[k].p.x, p.nodes[k].p.z)) < 1e-6).collect();
        if on_band.is_empty() {
            continue;
        }
        // Angles unwrapped about the town's direction, as the paths and strips are.
        let flat = |k: usize| DVec2::new(l.paths.nodes[k].p.x, l.paths.nodes[k].p.z);
        let mid = dir;
        let u = |q: DVec2| unwrap(angle(q), mid);
        let lo = *on_band.iter().min_by(|&&a, &&b| u(flat(a)).total_cmp(&u(flat(b)))).unwrap();
        let hi = *on_band.iter().max_by(|&&a, &&b| u(flat(a)).total_cmp(&u(flat(b)))).unwrap();
        let r = l.radius_at(&l.tiers[i].outer, mid).max(1.0);
        let past = LANE_PAST / r;
        // Each door's nearest point on the band (not its own angle: the band may run oblique).
        let du: Vec<f64> = doors.iter().map(|&d| u(foot_on(&band, d))).collect();
        // Past the last doors, but not past the strips: beyond them the band may turn sharply in.
        let (smin, smax) = l.strips.iter().filter(|s| s.tier == i).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), s| {
            let (a, b) = (unwrap(s.a0, mid), unwrap(s.a1, mid));
            (lo.min(a.min(b)), hi.max(a.max(b)))
        });
        let dmin = (du.iter().copied().fold(f64::INFINITY, f64::min) - past).max(smin);
        let dmax = (du.iter().copied().fold(f64::NEG_INFINITY, f64::max) + past).min(smax);
        let ends = [(lo, u(flat(lo)), dmin, -1.0), (hi, u(flat(hi)), dmax, 1.0)];
        for (from, u0, to, sign) in ends {
            if (to - u0) * sign <= 0.0 {
                continue;
            }
            // Along the band from the node to angle `to`: its corners between, then the end.
            let mut corners: Vec<(f64, DVec2)> = band.iter().map(|&q| (u(q), q)).filter(|(a, _)| u0.min(to) < *a && *a < u0.max(to)).collect();
            corners.sort_by(|a, b| a.0.total_cmp(&b.0));
            if to < u0 {
                corners.reverse();
            }
            let d = DVec2::from_angle(to + mid);
            let Some(t) = ray_hit(DVec2::ZERO, d, &band) else { continue };
            let mut pts: Vec<DVec2> = corners.into_iter().map(|c| c.1).collect();
            pts.push(d * t);
            let mut cur = from;
            for q in pts {
                let p = &mut l.paths;
                let c = DVec2::new(p.nodes[cur].p.x, p.nodes[cur].p.z);
                if c.distance(q) < 1e-6 {
                    continue;
                }
                stats.lane_len += c.distance(q);
                p.nodes.push(Node { p: DVec3::new(q.x, y, q.y), tier: Some(i) });
                let b = p.nodes.len() - 1;
                p.edges.push(Edge { kind: EdgeKind::Walk, a: cur, b, width: PATH_W, risers: 0, on_tier: None });
                cur = b;
            }
            stats.lanes += 1;
        }
    }
}

/// The town gate across the approach ramp: an arched, crenellated wall just outside the apron's
/// rim, between two round towers, all standing on the skirt's foot.
fn town_gate(l: &mut Layout, rng: &mut Rng) -> Option<Vec<Piece>> {
    let p = &l.paths;
    let ramp = p.edges.iter().find(|e| e.kind == EdgeKind::Ramp && e.b == p.gate)?;
    let flat = |i: usize| DVec2::new(p.nodes[i].p.x, p.nodes[i].p.z);
    let (gate, foot) = (flat(ramp.b), flat(ramp.a));
    let n = (foot - gate).normalize();
    let u = n.perp();
    let rim = l.polygon(&l.tiers[0].outer);
    let r = rng.range(GATE_TOWER_R.0, GATE_TOWER_R.1);
    let along = GATE_OPENING / 2.0 + GATE_JAMB + r;
    // Out from the rim until neither tower stands more than GATE_EMBED into the apron.
    let mut out = r - GATE_EMBED;
    let clear = |c: DVec2| !point_in(&rim, c) && dist_to(&rim, c) >= r - GATE_EMBED;
    while !(clear(gate + n * out + u * along) && clear(gate + n * out - u * along)) && out < 3.0 * r {
        out += 0.1;
    }
    let base = -SKIRT_H;
    let top = rng.range(GATE_TOWER_TOP.0, GATE_TOWER_TOP.1) - base;
    let crenellated = rng.chance(0.5);
    let tower = |c: DVec2, rng: &mut Rng| Round { c, r, h: top + rng.range(-0.5, 0.5), spire: if crenellated { 0.0 } else { (r + TOWER_EAVE) * rng.range(1.4, 2.0) } };
    let towers = [tower(gate + n * out - u * along, rng), tower(gate + n * out + u * along, rng)];
    // The passage springs well above the road (the ramp is near the apron's height here), with
    // masonry over its crown.
    let o = Opening { x0: 0.0, w: GATE_OPENING, sill: 0.0, spring: SKIRT_H + 2.4, pointed: rng.chance(0.5) };
    let wall = Block { c: gate + n * out, u, half: DVec2::new(along, GATE_T / 2.0), h: (GATE_TOP - base).max(o.apex() + 1.2) };
    let gate_rec = TownGate { wall, opening: GATE_OPENING, towers, base };

    let mut pieces = Vec::new();
    let corner = wall.c - u * wall.half.x - u.perp() * wall.half.y;
    pieces.push(Piece::new(placed(prims::arched_wall(2.0 * wall.half.x, wall.h, GATE_T, o), &frame(corner, base, u)), Mat::Stone, Kind::Wall));
    let parapet = prims::crenellated(2.0 * wall.half.x, 0.6, GATE_T, CRENELS, &[]);
    pieces.push(Piece::new(placed(parapet, &frame(corner, base + wall.h, u)), Mat::Stone, Kind::Wall));
    for t in &towers {
        let m = DMat4::from_translation(DVec3::new(t.c.x, base, t.c.y));
        pieces.push(Piece::new(placed(prims::cylinder(t.r, t.h, SIDES), &m), Mat::Stone, Kind::Wall));
        if t.spire > 0.0 {
            pieces.push(Piece::new(placed(prims::cone(t.r + TOWER_EAVE, t.h, t.spire, SIDES), &m), Mat::Roof, Kind::Roof));
        } else {
            pieces.push(Piece::new(placed(prims::merlon_ring(t.r, t.h, CRENELS), &m), Mat::Stone, Kind::Wall));
        }
    }
    l.town_gate = Some(gate_rec);
    Some(pieces)
}

/// Lines where the gate's solids meet each other and the `others` (the rock, the ramp).
pub fn gate_lines(gate: &[Piece], others: &[&[Tri]]) -> Vec<Line> {
    let mut out = Vec::new();
    for (i, a) in gate.iter().enumerate() {
        for b in gate[i + 1..].iter().map(|p| p.tris.as_slice()).chain(others.iter().copied()) {
            out.extend(collide::meet(&a.tris, b).into_iter().map(|s| Line { cat: Cat::Edge, pts: s.to_vec() }));
        }
    }
    out
}
