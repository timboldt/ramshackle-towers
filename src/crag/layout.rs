//! The crag's abstract layout: what the invariant tests check and the geometry is built from.
//!
//! Everything is in one polar frame about the crag centre (the origin): an outline is one radius
//! per column angle, and every outline shares the same angles. So nesting is a per-column
//! comparison (between two rays, chords whose endpoints are ordered on both rays cannot cross),
//! and the rock is quads between consecutive outlines.

use glam::{DVec2, DVec3};

pub struct Layout {
    /// Column angles in radians, increasing, one per outline vertex. Angle θ is the direction (cos θ, sin θ) in (x, z).
    pub angles: Vec<f64>,
    /// Town-flank weight per column: 1 on the town flank, 0 on the cliff flank.
    pub town: Vec<f64>,
    /// Bottom (the apron, ground level) to top (the summit).
    pub tiers: Vec<Tier>,
}

pub struct Tier {
    /// Height of the flat top.
    pub y: f64,
    /// Outer edge of the flat top, where the face down to the tier below starts.
    pub outer: Vec<f64>,
    /// Base of the face rising to the tier above: the inner edge of the buildable annulus. None for the summit.
    pub inner: Option<Vec<f64>>,
    /// Horizontal run of the face from this tier's top edge down to the tier below (0 for the apron, whose face is the skirt).
    pub run: Vec<f64>,
}

impl Tier {
    /// Buildable width per column: outer minus inner radius (the summit's full radius).
    pub fn width(&self) -> Vec<f64> {
        match &self.inner {
            Some(inner) => self.outer.iter().zip(inner).map(|(o, i)| o - i).collect(),
            None => self.outer.clone(),
        }
    }
}

impl Layout {
    pub fn summit(&self) -> &Tier {
        self.tiers.last().expect("a crag has tiers")
    }

    /// Column `k` at radius `r` and height `y`, in world space.
    pub fn point(&self, k: usize, r: f64, y: f64) -> DVec3 {
        let a = self.angles[k];
        DVec3::new(a.cos() * r, y, a.sin() * r)
    }

    /// Outline with these radii as a plan-view polygon (x, z).
    pub fn polygon(&self, radii: &[f64]) -> Vec<DVec2> {
        self.angles.iter().zip(radii).map(|(a, r)| DVec2::new(a.cos(), a.sin()) * *r).collect()
    }
}
