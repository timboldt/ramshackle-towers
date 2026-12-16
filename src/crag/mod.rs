//! Crag mode: a medieval town climbing a terraced rock crag, crowned by a castle.
//! See `docs/castle-on-craig-plan.md`. Units are metres.
//!
//! The *layout* (tiers, path graph, terraces, plots, walls) is abstract data that the invariant
//! tests check; the geometry in `scene` is derived from it.

pub mod layout;
pub mod terrain;

use serde::Serialize;

use crate::mesh::Scene;
use crate::params::Params;
use crate::rng::Rng;
use layout::Layout;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub tiers: usize,
    /// Summit height above the apron.
    pub height: f64,
    /// Largest apron radius from the crag centre.
    pub radius: f64,
    /// Narrowest terrace on the town flank (must be at least `terrain::TOWN_RING`).
    pub min_town_ring: f64,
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
    let stats = stats(&t.layout);
    let scene = Scene { pieces: vec![t.piece], lines: t.lines };
    Crag { layout: t.layout, scene, guide_yaw: 0.0, stats }
}

/// Terraces are the tiers strictly between the apron and the summit.
fn terraces(l: &Layout) -> &[layout::Tier] {
    &l.tiers[1..l.tiers.len() - 1]
}

/// Columns fully on the town flank.
fn town_columns(l: &Layout) -> impl Iterator<Item = usize> + '_ {
    (0..l.angles.len()).filter(|&k| l.town[k] > 0.999)
}

fn stats(l: &Layout) -> Stats {
    let min_town_ring = terraces(l).iter().flat_map(|t| {
        let w = t.width();
        town_columns(l).map(move |k| w[k])
    });
    Stats {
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
