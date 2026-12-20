//! Crag mode: a medieval town climbing a terraced rock crag, crowned by a castle.
//! See `docs/castle-on-craig-plan.md`. Units are metres.
//!
//! The *layout* (tiers, path graph, terraces, plots, walls) is abstract data that the invariant
//! tests check; the geometry in `scene` is derived from it.

pub mod castle;
pub mod fill;
pub mod layout;
pub mod paths;
pub mod sites;
pub mod terrain;
pub mod town;

use serde::Serialize;

use crate::mesh::Scene;
use crate::params::Params;
use crate::rng::Rng;
use layout::{EdgeKind, Layout};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub tiers: usize,
    /// Summit height above the apron.
    pub height: f64,
    /// Largest apron radius from the crag centre.
    pub radius: f64,
    /// Narrowest terrace on the town flank (must be at least `terrain::TOWN_RING`).
    pub min_town_ring: f64,
    pub flights: usize,
    pub ramps: usize,
    pub walks: usize,
    /// Steepest flight, in degrees.
    pub max_grade: f64,
    /// Most switchback legs in one climb.
    pub max_legs: usize,
    /// Climbs that could not be laid out.
    pub unrouted: usize,
    pub walls: usize,
    /// Arched openings in the retaining walls.
    pub arches: usize,
    pub strips: usize,
    /// Total strip length along the house bands, in metres.
    pub strip_len: f64,
    /// Towers on the curtain wall, counting the two at the gate.
    pub towers: usize,
    /// Length of the curtain wall's centre line, gate included.
    pub curtain_len: f64,
    /// Height of the keep's main block (0: no keep fitted).
    pub keep_h: f64,
    /// Angle between the arriving path and the curtain's normal at the gate, in degrees.
    pub gate_skew: f64,
    #[serde(flatten)]
    pub town: town::TownStats,
}

pub struct Crag {
    pub layout: Layout,
    pub scene: Scene,
    /// Yaw of the plan axes buildings snap to: the keep's.
    pub guide_yaw: f64,
    /// Which of the scene's pieces are the houses.
    pub houses: std::ops::Range<usize>,
    pub stats: Stats,
}

/// Build a crag from `par`. Deterministic for a given `par`.
pub fn build(par: &Params) -> Crag {
    let mut rng = Rng::new(par.seed);
    let t = terrain::build(par, &mut rng);
    let mut layout = t.layout;
    let circ = paths::build(&layout, par, &mut rng);
    layout.paths = circ.paths;
    let sites = sites::build(&mut layout, par, &mut rng);
    let castle = castle::build(&mut layout, par, &mut rng);
    let town = town::build(&mut layout, par, castle.yaw, &mut rng);
    let mut stats = stats(&layout);
    stats.max_legs = circ.max_legs;
    stats.gate_skew = castle.gate_skew;
    stats.town = town.stats;
    // The town gate stands in the skirt, over the ramp: draw where they meet.
    let gate_lines = {
        let mut others: Vec<&[crate::mesh::Tri]> = vec![t.piece.tris.as_slice()];
        others.extend(circ.pieces.iter().filter(|p| p.kind == crate::mesh::Kind::Stair).map(|p| p.tris.as_slice()));
        town::gate_lines(&town.gate, &others)
    };
    let mut pieces = vec![t.piece];
    pieces.extend(circ.pieces);
    pieces.extend(sites.pieces);
    pieces.extend(castle.pieces);
    let houses = pieces.len()..pieces.len() + town.pieces.len();
    pieces.extend(town.pieces);
    pieces.extend(town.gate);
    // Soil behind the stairs, and the lines where it meets everything else.
    let others: Vec<&[crate::mesh::Tri]> = pieces.iter().map(|p| p.tris.as_slice()).collect();
    let fill_lines = fill::edges(&circ.fills, &others);
    pieces.extend(circ.fills.into_iter().map(|f| crate::mesh::Piece::new(f.tris, crate::mesh::Mat::Earth, crate::mesh::Kind::Fill)));
    let mut lines = t.lines;
    lines.extend(circ.lines);
    lines.extend(fill_lines);
    lines.extend(castle.lines);
    lines.extend(town.lines);
    lines.extend(gate_lines);
    Crag { layout, scene: Scene { pieces, lines }, guide_yaw: castle.yaw, houses, stats }
}

/// Terraces are the tiers strictly between the apron and the summit.
fn terraces(l: &Layout) -> &[layout::Tier] {
    &l.tiers[1..l.tiers.len() - 1]
}

/// Columns fully on the town flank.
fn town_columns(l: &Layout) -> impl Iterator<Item = usize> + '_ {
    (0..l.angles.len()).filter(|&k| l.town[k] > 0.999)
}

/// Length of a strip along the middle of its house band.
fn strip_len(l: &Layout, s: &layout::Strip) -> f64 {
    let (inner, outer) = sites::house_band(l, s.tier);
    let m = (s.a0 + s.a1) / 2.0;
    (s.a1 - s.a0) * (l.radius_at(&inner, m) + l.radius_at(&outer, m)) / 2.0
}

/// Grade of a sloped edge, in degrees.
fn grade(p: &layout::Paths, e: &layout::Edge) -> f64 {
    let (run, rise) = p.run_rise(e);
    rise.atan2(run).to_degrees()
}

fn stats(l: &Layout) -> Stats {
    let min_town_ring = terraces(l).iter().flat_map(|t| {
        let w = t.width();
        town_columns(l).map(move |k| w[k])
    });
    let p = &l.paths;
    let count = |k: EdgeKind| p.edges.iter().filter(|e| e.kind == k).count();
    let max_grade = p.edges.iter().filter(|e| e.kind == EdgeKind::Flight).map(|e| grade(p, e)).fold(0.0, f64::max);
    Stats {
        flights: count(EdgeKind::Flight),
        ramps: count(EdgeKind::Ramp),
        walks: count(EdgeKind::Walk),
        max_grade,
        max_legs: 0,
        unrouted: p.unrouted,
        walls: l.walls.len(),
        arches: l.walls.iter().map(|w| w.openings.len()).sum(),
        strips: l.strips.len(),
        strip_len: l.strips.iter().map(|s| strip_len(l, s)).sum(),
        towers: l.castle.as_ref().map_or(0, |c| c.towers.len()),
        curtain_len: l.castle.as_ref().map_or(0.0, |c| {
            let mut pts = c.wall.clone();
            pts.push(c.wall[0]);
            *sites::cumulative(&pts).last().unwrap()
        }),
        keep_h: l.castle.as_ref().and_then(|c| c.keep.first()).map_or(0.0, |k| k.h),
        gate_skew: 0.0,
        town: Default::default(),
        tiers: l.tiers.len(),
        height: l.summit().y,
        radius: l.tiers[0].outer.iter().copied().fold(0.0, f64::max),
        min_town_ring: min_town_ring.fold(f64::INFINITY, f64::min),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::Mode;
    use crate::prims::tests::{assert_closed, signed_volume};

    /// Every layout invariant from the plan's milestones so far. Grows with each milestone.
    fn check(par: &Params) {
        let c = build(par);
        let l = &c.layout;
        let tag = format!("seed {} tiers {} lean {} town_width {} houses {} axis_jitter {}", par.seed, par.tiers, par.lean, par.town_width, par.houses, par.axis_jitter);
        let n = l.angles.len();
        // Mesh closed and outward.
        for p in &c.scene.pieces {
            assert_closed(&p.tris);
            assert!(signed_volume(&p.tris) > 0.0, "{tag}: inward mesh");
        }
        // Summit is the highest tier; tiers rise strictly.
        assert!(l.tiers.windows(2).all(|w| w[1].y > w[0].y), "{tag}: tiers do not rise");
        assert!((l.summit().y - par.crag_height).abs() < 1e-9, "{tag}: summit height");
        // Nesting, per column: the face above has positive run; a ring is a real ledge or nothing.
        for (i, t) in l.tiers.iter().enumerate().take(l.tiers.len() - 1) {
            let above = &l.tiers[i + 1];
            let inner = t.inner.as_ref().unwrap();
            for k in 0..n {
                assert!(inner[k] > above.outer[k] + 0.5, "{tag}: tier {i} column {k}: face above has no run");
                let w = t.outer[k] - inner[k];
                assert!(w == 0.0 || w >= terrain::MIN_LEDGE, "{tag}: tier {i} column {k}: {w} m sliver ledge");
            }
        }
        // Town-flank terraces hold a house, path, wall and stair.
        for t in terraces(l) {
            let w = t.width();
            for k in town_columns(l) {
                assert!(w[k] >= terrain::TOWN_RING, "{tag}: town terrace {} wide at column {k}", w[k]);
            }
        }
        assert!(town_columns(l).count() > 0 || par.town_width < 120.0, "{tag}: no full town column");
        // The summit fits the castle: every summit edge is at least 0.9 castle_size from the centre.
        let poly = l.polygon(&l.summit().outer);
        for k in 0..n {
            let (a, b) = (poly[k], poly[(k + 1) % n]);
            let d = (b - a).perp().normalize().dot(a).abs();
            assert!(d >= 0.9 * par.castle_size, "{tag}: summit edge {k} only {d} from centre");
        }
        check_paths(&c, &tag);
        check_walls(&c, &tag);
        check_strips(&c, &tag);
        check_castle(&c, &tag);
        check_town(&c, &tag);
    }

    /// M5: plots, houses and the town gate.
    fn check_town(c: &Crag, tag: &str) {
        use glam::DVec2;
        use layout::Block;
        let l = &c.layout;
        let p = &l.paths;
        // Plots lie inside their strips (roofs included) and do not overlap.
        for (i, a) in l.plots.iter().enumerate() {
            let inside = l.strips.iter().filter(|s| s.tier == a.tier).any(|s| town::rect_in(&s.poly, &a.roof.corners()));
            assert!(inside, "{tag}: plot outside every strip on tier {}", a.tier);
            for b in &l.plots[i + 1..] {
                assert!(a.tier != b.tier || !a.roof.overlaps(&b.roof), "{tag}: plots overlap on tier {}", a.tier);
            }
        }
        let rock = &c.scene.pieces[0].tris;
        for h in &l.houses {
            let y = l.tiers[h.tier].y;
            let b = &h.body;
            let fwd = -b.u.perp();
            let roof = b.grown(town::EAVE);
            // Faces the path: its front is within 45° of the outward direction.
            // Faces the path: within 45° of the normal to the chord of the path band across its front.
            let band = l.polygon(&l.inset(&l.tiers[h.tier].outer, terrain::PATH_IN));
            let mut closed = band.clone();
            closed.push(band[0]);
            let cum = sites::cumulative(&closed);
            let near = |q: DVec2| {
                let s = sites::project(&closed, &cum, q).0;
                let j = (0..closed.len() - 1).find(|&j| s <= cum[j + 1]).unwrap();
                closed[j].lerp(closed[j + 1], (s - cum[j]) / (cum[j + 1] - cum[j]))
            };
            let (fl, fr) = (b.c + fwd * b.half.y - b.u * b.half.x, b.c + fwd * b.half.y + b.u * b.half.x);
            let t = (near(fr) - near(fl)).normalize();
            let cos = fwd.dot(DVec2::new(t.y, -t.x));
            assert!(cos > 0.6, "{tag}: house faces {:.0}° from the path's normal", cos.acos().to_degrees());
            // No corridor passes through it, at any height it stands over.
            let top = y + b.h + 2.0 * roof.half.max_element();
            for e in &p.edges {
                let (ya, yb) = (p.nodes[e.a].p.y, p.nodes[e.b].p.y);
                if ya.max(yb) < y - 1e-9 || ya.min(yb) > top {
                    continue;
                }
                for q in sites::samples(&p.corridor(e), 0.0, 0.0) {
                    assert!(roof.dist(q) > 0.0, "{tag}: {:?} corridor through a house on tier {}", e.kind, h.tier);
                }
                assert!(!sites::overlap(&p.corridor(e), &roof.corners()), "{tag}: {:?} corridor overlaps a house on tier {}", e.kind, h.tier);
            }
            // Supported: the ground storey's corners lie on the terrace's rock.
            let ground = Block { c: b.c - fwd * (h.jetty / 2.0), half: b.half - DVec2::new(0.0, h.jetty / 2.0), ..*b };
            for q in ground.corners() {
                let q = glam::DVec3::new(q.x, y, q.y);
                let d = rock.iter().map(|t| tri_dist(q, t)).fold(f64::INFINITY, f64::min);
                assert!(d < 1e-6, "{tag}: house corner {d} m off the rock on tier {}", h.tier);
            }
            // The door opens onto a walk at the house's level.
            assert!(ground.dist(h.door) < 1e-6, "{tag}: door off the house");
            let near = p.edges.iter().filter(|e| e.kind == EdgeKind::Walk && p.nodes[e.a].p.y == y && p.nodes[e.b].p.y == y).map(|e| {
                let corr = p.corridor(e);
                if sites::point_in(&corr, h.door) { 0.0 } else { sites::dist_to(&corr, h.door) }
            });
            let d = near.fold(f64::INFINITY, f64::min);
            assert!(d <= town::DOOR_REACH, "{tag}: door {d:.2} m from the nearest walk on tier {}", h.tier);
        }
        // Houses run into nothing: no solid crosses a house's (the rock included).
        let houses = &c.scene.pieces[c.houses.clone()];
        assert_eq!(houses.len(), 2 * l.houses.len() + l.houses.iter().filter(|h| h.jetty > 0.0).count(), "{tag}: house pieces");
        for h in houses {
            for o in c.scene.pieces[..c.houses.start].iter().chain(&c.scene.pieces[c.houses.end..]) {
                assert!(crate::collide::meet(&h.tris, &o.tris).is_empty(), "{tag}: a house runs into a {:?}", o.kind);
            }
        }
        // The town gate: across the ramp, outside the apron, the road through its passage.
        let Some(g) = &l.town_gate else {
            assert!(p.unrouted > 0, "{tag}: no town gate");
            return;
        };
        let rim = l.polygon(&l.tiers[0].outer);
        for t in &g.towers {
            assert!(!sites::point_in(&rim, t.c) && sites::dist_to(&rim, t.c) >= t.r - 0.3 - 1e-6, "{tag}: gate tower in the apron");
        }
        for e in p.edges.iter().filter(|e| e.kind == EdgeKind::Ramp) {
            for q in sites::samples(&p.corridor(e), 0.0, 0.0) {
                if g.wall.dist(q) == 0.0 {
                    assert!((q - g.wall.c).dot(g.wall.u).abs() < g.opening / 2.0, "{tag}: ramp through the gate's masonry");
                }
                for t in &g.towers {
                    assert!(t.c.distance(q) > t.r, "{tag}: ramp through a gate tower");
                }
            }
        }
    }

    /// M4: the castle.
    fn check_castle(c: &Crag, tag: &str) {
        use glam::{DVec2, DVec3};
        let l = &c.layout;
        let p = &l.paths;
        let k = l.castle.as_ref().expect("a castle");
        let summit = l.polygon(&l.summit().outer);
        let on_summit = |q: DVec2, margin: f64| sites::point_in(&summit, q) && sites::dist_to(&summit, q) >= margin;
        // Stands on the summit: the curtain's outer face, every tower and the gatehouse.
        for q in castle::offset_open(&k.wall, -k.thick / 2.0) {
            assert!(on_summit(q, 0.5), "{tag}: curtain off the summit at {q:?}");
        }
        for t in &k.towers {
            assert!(on_summit(t.c, t.r + 0.1), "{tag}: tower at {:?} off the summit", t.c);
            // Tower centres on the wall line.
            assert!(sites::dist_to(&k.wall, t.c) < 1e-6, "{tag}: tower off the wall line");
        }
        for q in k.gate.corners() {
            assert!(on_summit(q, 0.1), "{tag}: gatehouse off the summit at {q:?}");
        }
        // Towers stand apart.
        for (i, a) in k.towers.iter().enumerate() {
            for b in &k.towers[i + 1..] {
                assert!(a.c.distance(b.c) >= a.r + b.r + 0.5, "{tag}: towers touch");
            }
        }
        assert!(k.towers.len() >= 4, "{tag}: only {} towers", k.towers.len());
        // Keep inside the wall, clear of the towers and gatehouse; its axes are the guide axes.
        let court = castle::offset(&k.wall, k.thick / 2.0);
        let keep = k.keep.first().unwrap_or_else(|| panic!("{tag}: no keep"));
        let clear = castle::KEEP_CLEAR - 1e-9;
        for q in keep.corners() {
            assert!(sites::point_in(&court, q) && sites::dist_to(&court, q) >= clear, "{tag}: keep corner outside the court");
        }
        for t in &k.keep_towers {
            assert!(sites::point_in(&court, t.c) && sites::dist_to(&court, t.c) >= t.r + clear, "{tag}: keep tower outside the court");
            assert!(k.towers.iter().all(|w| w.c.distance(t.c) >= w.r + t.r + clear), "{tag}: keep tower hits a curtain tower");
        }
        assert!(k.towers.iter().all(|w| keep.dist(w.c) >= w.r + clear), "{tag}: keep hits a curtain tower");
        let obb = |b: &layout::Block| {
            let m = glam::DMat4::from_rotation_translation(glam::DQuat::from_rotation_y((-b.u.y).atan2(b.u.x)), DVec3::new(b.c.x, 0.0, b.c.y));
            crate::collide::Obb::new(&m, DVec3::ZERO, DVec3::new(b.half.x, 1.0, b.half.y))
        };
        assert!(!obb(keep).intersects(&obb(&k.gate)), "{tag}: keep hits the gatehouse");
        assert!((c.guide_yaw - (-keep.u.y).atan2(keep.u.x)).abs() < 1e-12, "{tag}: guide yaw is not the keep's");
        // The path: from the pier's end to the gate on the curtain line, in along the passage,
        // then to the keep's door.
        let flat = |i: usize| DVec2::new(p.nodes[i].p.x, p.nodes[i].p.z);
        let mut chain = vec![p.summit];
        while let Some(e) = p.edges.iter().find(|e| e.a == *chain.last().unwrap()) {
            chain.push(e.b);
        }
        assert!(chain.len() == 3 || chain.len() == 4, "{tag}: path in the castle has {} nodes", chain.len());
        let (door, inside) = (chain[chain.len() - 1], chain[chain.len() - 2]);
        let g = &k.gate;
        let lat = |i: usize| (flat(i) - g.c).dot(g.u);
        assert!(lat(p.summit).abs() < k.opening / 2.0, "{tag}: the pier ends beside the gate ({:.2})", lat(p.summit));
        for &i in &chain[1..chain.len() - 1] {
            assert!(lat(i).abs() < 1e-6, "{tag}: the path leaves the gate's axis");
        }
        assert!((flat(inside) - g.c).dot(g.u.perp()) > g.half.y, "{tag}: the path does not run through the passage");
        assert!(keep.dist(flat(door)) < 1e-9, "{tag}: the walk does not reach the keep");
        for e in p.edges.iter().filter(|e| chain[..chain.len() - 1].contains(&e.a)) {
            for q in sites::samples(&p.corridor(e), e.width / 2.0, 0.05) {
                if k.gate.dist(q) == 0.0 {
                    let lat = (q - k.gate.c).dot(k.gate.u).abs();
                    assert!(lat < k.opening / 2.0, "{tag}: path through the gatehouse beside its passage ({lat:.2})");
                }
                for t in k.towers.iter().chain(&k.keep_towers) {
                    assert!(t.c.distance(q) > t.r, "{tag}: path through a tower");
                }
            }
        }
    }

    /// Distance from `p` to triangle `t`.
    fn tri_dist(p: glam::DVec3, t: &crate::mesh::Tri) -> f64 {
        let n = crate::mesh::tri_normal(t).normalize();
        let d = (p - t[0]).dot(n);
        let q = p - n * d;
        let inside = (0..3).all(|i| (t[(i + 1) % 3] - t[i]).cross(q - t[i]).dot(n) >= -1e-9);
        if inside {
            return d.abs();
        }
        (0..3)
            .map(|i| {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                let s = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                (a + (b - a) * s).distance(p)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// M3: retaining walls.
    fn check_walls(c: &Crag, tag: &str) {
        use glam::{DVec2, DVec3};
        let l = &c.layout;
        let p = &l.paths;
        let rock = &c.scene.pieces[0].tris;
        let n_town = (0..l.angles.len()).filter(|&k| l.town[k] > 0.5).count();
        assert!(!l.walls.is_empty() || n_town < 2 || l.tiers.len() < 3, "{tag}: no walls");
        for w in &l.walls {
            let top = l.tiers[w.tier].y;
            let lo = &l.tiers[w.tier - 1];
            let inner_lo = lo.inner.as_ref().unwrap();
            assert!(w.foot > lo.y && w.foot < top, "{tag}: wall foot {} outside its face", w.foot);
            let (outer, inner) = w.lines(l, terrain::WALL_T);
            // Stands on rock: both foot corners at every column lie on the rock's surface; and
            // behind the stairs, inside the face's base line.
            for (j, &k) in w.cols.iter().enumerate() {
                for q in [outer[j], inner[j]] {
                    let q = DVec3::new(q.x, w.foot, q.y);
                    let d = rock.iter().map(|t| tri_dist(q, t)).fold(f64::INFINITY, f64::min);
                    assert!(d < 1e-6, "{tag}: wall foot {d} m off the rock at column {k}");
                }
                assert!(w.outer[j] <= inner_lo[k] - 0.5, "{tag}: wall face in front of the face's base line");
                assert_eq!(w.outer[j], l.tiers[w.tier].outer[k], "{tag}: terrace edge is not the wall's face");
            }
            let cum = sites::cumulative(&outer);
            // Arches clear of the gaps and inside the wall, crowns below the terrace.
            for o in &w.openings {
                assert!(o.x0 > 0.0 && o.x1() < *cum.last().unwrap(), "{tag}: arch off the wall");
                assert!(w.foot + o.apex() < top - 1.0, "{tag}: arch crown too high");
                assert!(w.gaps.iter().all(|g| o.x1() + 0.5 < g.0 || o.x0 - 0.5 > g.1), "{tag}: arch under a parapet gap");
            }
            // No path corridor passes through the wall's solid, except over its top in a gap.
            let band: Vec<[DVec2; 4]> = (0..outer.len() - 1).map(|j| [outer[j], outer[j + 1], inner[j + 1], inner[j]]).collect();
            let in_wall = |q: DVec2| band.iter().any(|b| sites::point_in(b, q));
            for e in &p.edges {
                let (a, b) = (p.nodes[e.a].p, p.nodes[e.b].p);
                let corr = p.corridor(e);
                // Trimmed at the ends: where a path turns, the next edge's corridor covers the corner.
                for q in sites::samples(&corr, e.width / 2.0, 0.05) {
                    if !in_wall(q) {
                        continue;
                    }
                    let (ab, len2) = (DVec2::new(b.x - a.x, b.z - a.z), DVec2::new(b.x - a.x, b.z - a.z).length_squared());
                    let f = if len2 > 0.0 { ((q - DVec2::new(a.x, a.z)).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
                    let y = a.y + (b.y - a.y) * f;
                    let s = sites::project(&outer, &cum, q).0;
                    let gap = w.gaps.iter().any(|g| s > g.0 && s < g.1);
                    let solid_top = if gap { top } else { top + sites::PARAPET_H };
                    let arch = w.openings.iter().any(|o| s > o.x0 && s < o.x1() && y - w.foot < o.spring);
                    assert!(!(y > w.foot + 1e-6 && y < solid_top - 1e-6 && !arch), "{tag}: {:?} corridor at y {y:.2} passes through the wall of tier {} at s {s:.2} (q {q:?}, edge {a:?} → {b:?}, gaps {:?}, wall len {:.1}, q radius {:.2})", e.kind, w.tier, w.gaps, cum.last().unwrap(), q.length());
                }
            }
        }
    }

    /// M3: terrace strips.
    fn check_strips(c: &Crag, tag: &str) {
        let l = &c.layout;
        let p = &l.paths;
        assert!(!l.strips.is_empty(), "{tag}: no terrace strips");
        for s in &l.strips {
            let ip = l.polygon(&sites::house_band(l, s.tier).0);
            assert!(s.a1 > s.a0 && strip_len(l, s) >= sites::MIN_STRIP, "{tag}: short strip");
            // Deep enough for a house, by true distance: every outer-edge point is at least a
            // house depth from the face's base line.
            let m = s.poly.len() / 2;
            for q in &s.poly[m..] {
                let d = sites::dist_to(&ip, *q);
                assert!(d >= terrain::HOUSE_DEPTH, "{tag}: strip on tier {} only {d:.2} m deep", s.tier);
            }
            // Clear of every corridor at its height.
            let (y0, y1) = (l.tiers[s.tier].y, l.tiers[s.tier + 1].y);
            for e in &p.edges {
                let (a, b) = (p.nodes[e.a].p, p.nodes[e.b].p);
                if a.y.min(b.y) < y0 || a.y.max(b.y) > y1 {
                    continue;
                }
                for q in sites::samples(&p.corridor(e), e.width / 2.0, 0.1) {
                    assert!(!sites::point_in(&s.poly, q), "{tag}: {:?} corridor crosses a strip on tier {} at {q:?}", e.kind, s.tier);
                }
            }
        }
        // Strips do not overlap.
        for (i, a) in l.strips.iter().enumerate() {
            for b in &l.strips[i + 1..] {
                if a.tier == b.tier {
                    assert!(a.a1 <= b.a0 + 1e-9 || b.a1 <= a.a0 + 1e-9, "{tag}: strips overlap");
                }
            }
        }
    }

    /// M2: the path graph.
    fn check_paths(c: &Crag, tag: &str) {
        let l = &c.layout;
        let p = &l.paths;
        assert_eq!(p.unrouted, 0, "{tag}: unrouted climbs");
        // Connected from the gate, and the summit reached.
        let mut adj = vec![Vec::new(); p.nodes.len()];
        for e in &p.edges {
            adj[e.a].push(e.b);
            adj[e.b].push(e.a);
        }
        let mut seen = vec![false; p.nodes.len()];
        let mut stack = vec![p.gate];
        seen[p.gate] = true;
        while let Some(i) = stack.pop() {
            for &j in &adj[i] {
                if !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        assert!(seen.iter().all(|&s| s), "{tag}: path graph not connected");
        assert_eq!(p.nodes[p.summit].tier, Some(l.tiers.len() - 1), "{tag}: path does not reach the summit");
        for t in 0..l.tiers.len() {
            assert!(p.nodes.iter().any(|n| n.tier == Some(t)), "{tag}: tier {t} unreachable");
        }
        // Node heights: a tier's height, a landing between two tiers, or the ramp's foot.
        let ys: Vec<f64> = l.tiers.iter().map(|t| t.y).collect();
        for n in &p.nodes {
            match n.tier {
                Some(t) => assert_eq!(n.p.y, ys[t], "{tag}: node at tier {t} has wrong height"),
                None => assert!(n.p.y == -terrain::SKIRT_H || (n.p.y > 0.0 && n.p.y < par_height(l)), "{tag}: landing at {}", n.p.y),
            }
        }
        for e in &p.edges {
            let (run, rise) = p.run_rise(e);
            match e.kind {
                EdgeKind::Walk => assert!(rise.abs() < 1e-9, "{tag}: walk rises {rise}"),
                EdgeKind::Ramp => assert!(grade(p, e) <= paths::MAX_RAMP_DEG + 1e-9, "{tag}: ramp at {}", grade(p, e)),
                EdgeKind::Flight => {
                    assert!(rise > 0.0 && run > 0.0, "{tag}: flight does not climb");
                    assert!(e.risers >= 1 && e.risers <= paths::MAX_RISERS, "{tag}: {} risers", e.risers);
                    assert!(grade(p, e) <= paths::MAX_FLIGHT_DEG, "{tag}: flight at {}", grade(p, e));
                    // Its footprint stands on its lower tier's annulus.
                    let t = &l.tiers[e.on_tier.unwrap()];
                    let inner = t.inner.as_ref().unwrap();
                    for q in p.corridor(e) {
                        let (r, phi) = (q.length(), q.y.atan2(q.x));
                        let (ri, ro) = (l.radius_at(inner, phi), l.radius_at(&t.outer, phi));
                        assert!(r >= ri - 0.05 && r <= ro, "{tag}: flight corner at r {r:.2} outside annulus {ri:.2}..{ro:.2}");
                    }
                }
            }
        }
    }

    fn par_height(l: &Layout) -> f64 {
        l.summit().y
    }

    #[test]
    fn invariants_hold_over_200_seeds() {
        for seed in 0..200 {
            let par = Params {
                mode: Mode::Crag,
                seed,
                tiers: 4 + (seed % 4) as usize,
                lean: (seed % 5) as f64 / 4.0,
                town_width: [120.0, 180.0, 240.0][(seed % 3) as usize],
                houses: [1.0, 0.85, 0.5, 1.0][(seed % 4) as usize],
                axis_jitter: [0.0, 0.0, 0.5, 1.0, 0.2][(seed % 5) as usize],
                ..Default::default()
            };
            check(&par);
        }
    }

    #[test]
    fn deterministic() {
        let par = Params { mode: Mode::Crag, seed: 9, ..Default::default() };
        let (a, b) = (build(&par), build(&par));
        assert_eq!(a.scene.tris(), b.scene.tris());
    }
}
