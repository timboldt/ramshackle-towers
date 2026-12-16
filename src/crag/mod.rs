//! Crag mode: a medieval town climbing a terraced rock crag, crowned by a castle.
//! See `docs/castle-on-craig-plan.md`. Units are metres.
//!
//! The *layout* (tiers, path graph, terraces, plots, walls) is abstract data that the invariant
//! tests check; the geometry in `scene` is derived from it.

pub mod layout;
pub mod paths;
pub mod terrain;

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
}

pub struct Crag {
    pub layout: Layout,
    pub scene: Scene,
    /// Yaw of the plan axes buildings snap to (the keep's, from M4).
    pub guide_yaw: f64,
    pub stats: Stats,
}

/// Build a crag from `par`. Deterministic for a given `par`.
pub fn build(par: &Params) -> Crag {
    let mut rng = Rng::new(par.seed);
    let t = terrain::build(par, &mut rng);
    let mut layout = t.layout;
    let circ = paths::build(&layout, par, &mut rng);
    layout.paths = circ.paths;
    let mut stats = stats(&layout);
    stats.max_legs = circ.max_legs;
    let mut pieces = vec![t.piece];
    pieces.extend(circ.pieces);
    let mut lines = t.lines;
    lines.extend(circ.lines);
    Crag { layout, scene: Scene { pieces, lines }, guide_yaw: 0.0, stats }
}

/// Terraces are the tiers strictly between the apron and the summit.
fn terraces(l: &Layout) -> &[layout::Tier] {
    &l.tiers[1..l.tiers.len() - 1]
}

/// Columns fully on the town flank.
fn town_columns(l: &Layout) -> impl Iterator<Item = usize> + '_ {
    (0..l.angles.len()).filter(|&k| l.town[k] > 0.999)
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
        let tag = format!("seed {} tiers {} lean {} town_width {}", par.seed, par.tiers, par.lean, par.town_width);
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
