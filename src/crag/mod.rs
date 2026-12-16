//! Crag mode: a medieval town climbing a terraced rock crag, crowned by a castle.
//! See `docs/castle-on-craig-plan.md`. Units are metres.
//!
//! The *layout* (tiers, path graph, terraces, plots, walls) is abstract data that the invariant
//! tests check; the geometry in `scene` is derived from it.
//!
//! M0 placeholder: a single rock prism, so the mode can be selected end to end.

use serde::Serialize;

use crate::mesh::{Piece, Kind, Mat, Scene};
use crate::params::Params;
use crate::prims;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub tiers: usize,
}

pub struct Crag {
    pub scene: Scene,
    /// Yaw of the plan axes buildings snap to (the keep's, from M4).
    pub guide_yaw: f64,
    pub stats: Stats,
}

/// Build a crag from `par`. Deterministic for a given `par`.
pub fn build(_par: &Params) -> Crag {
    let rock = prims::cylinder(40.0, 60.0, 12);
    let scene = Scene { pieces: vec![Piece::new(rock, Mat::Rock, Kind::Rock)], lines: Vec::new() };
    Crag { scene, guide_yaw: 0.0, stats: Stats { tiers: 1 } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prims::tests::{assert_closed, signed_volume};

    #[test]
    fn placeholder_is_closed() {
        let c = build(&Params { mode: crate::params::Mode::Crag, ..Default::default() });
        for p in &c.scene.pieces {
            assert_closed(&p.tris);
            assert!(signed_volume(&p.tris) > 0.0);
        }
    }
}
