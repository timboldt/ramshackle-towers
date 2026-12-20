//! The crag's abstract layout: what the invariant tests check and the geometry is built from.
//!
//! Everything is in one polar frame about the crag centre (the origin): an outline is one radius
//! per column angle, and every outline shares the same angles. So nesting is a per-column
//! comparison (between two rays, chords whose endpoints are ordered on both rays cannot cross),
//! and the rock is quads between consecutive outlines.

use glam::{DVec2, DVec3};
use serde::Serialize;

pub struct Layout {
    /// Column angles in radians, increasing, one per outline vertex. Angle θ is the direction (cos θ, sin θ) in (x, z).
    pub angles: Vec<f64>,
    /// Town-flank weight per column: 1 on the town flank, 0 on the cliff flank.
    pub town: Vec<f64>,
    /// Bottom (the apron, ground level) to top (the summit).
    pub tiers: Vec<Tier>,
    /// Circulation from the town gate to the summit (M2).
    pub paths: Paths,
    /// Retaining walls under the town-flank terraces (M3).
    pub walls: Vec<Wall>,
    /// Buildable terrace strips: the house band of each town terrace minus the path corridors (M3).
    pub strips: Vec<Strip>,
}

/// A retaining wall: the top of the face under a town-flank terrace, from a ledge cut in the rock
/// up to the terrace, then a parapet (plan, decision 6). Its outer face runs through one point
/// per spanned column, so it follows the crag's polar frame; its inner face is `WALL_T` further
/// in along each column's ray, where the rock is cut back to meet it.
#[derive(Clone, Debug)]
pub struct Wall {
    /// The tier it holds up: the wall's top is this tier's height.
    pub tier: usize,
    /// Spanned columns, contiguous, in increasing angle.
    pub cols: Vec<usize>,
    /// Height of the rock ledge it stands on.
    pub foot: f64,
    /// Outer face radius per spanned column (the tier's outer edge there).
    pub outer: Vec<f64>,
    /// Parapet gaps where a path crosses the wall's top, as arc-length ranges along the outer face.
    pub gaps: Vec<(f64, f64)>,
    /// Arched openings through the wall, in its elevation (x: arc length along the outer face,
    /// y: height above the foot).
    pub openings: Vec<crate::prims::Opening>,
}

impl Wall {
    /// Outer and inner face lines (plan view), one point per spanned column.
    pub fn lines(&self, l: &Layout, thick: f64) -> (Vec<DVec2>, Vec<DVec2>) {
        let at = |k: usize, r: f64| DVec2::new(l.angles[k].cos(), l.angles[k].sin()) * r;
        let o = self.cols.iter().zip(&self.outer).map(|(&k, &r)| at(k, r)).collect();
        let i = self.cols.iter().zip(&self.outer).map(|(&k, &r)| at(k, r - thick)).collect();
        (o, i)
    }
}

/// A buildable strip of a town terrace: the band between the face's base line and the path, over
/// an angular range free of stairs and alleys.
#[derive(Clone, Debug)]
pub struct Strip {
    pub tier: usize,
    /// Angular range (radians, increasing; may exceed π).
    pub a0: f64,
    pub a1: f64,
    /// Plan polygon: inner edge from a0 to a1, then the outer edge back.
    pub poly: Vec<DVec2>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    /// A stair flight: at most `paths::MAX_RISERS` risers, at most `paths::MAX_FLIGHT_DEG`.
    Flight,
    /// A sloped road: at most `paths::MAX_RAMP_DEG`.
    Ramp,
    /// Level: along a terrace, across a landing, over a pier.
    Walk,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub p: DVec3,
    /// The tier whose height this node is at, if any (None: an intermediate stair landing or the
    /// ramp's foot).
    pub tier: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub kind: EdgeKind,
    pub a: usize,
    pub b: usize,
    /// Corridor width.
    pub width: f64,
    /// Risers, for flights (0 otherwise).
    pub risers: usize,
    /// For flights: the tier the flight stands on.
    pub on_tier: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Paths {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// The town gate on the apron's rim.
    pub gate: usize,
    /// Where the path arrives on the summit (the castle gate, M4).
    pub summit: usize,
    /// Climbs that could not be laid out (0 when every tier is reachable).
    pub unrouted: usize,
}

impl Paths {
    /// Plan-view corridor of edge `e`: a rectangle `width` wide around its centreline.
    pub fn corridor(&self, e: &Edge) -> [DVec2; 4] {
        let (a, b) = (self.nodes[e.a].p, self.nodes[e.b].p);
        let (a, b) = (DVec2::new(a.x, a.z), DVec2::new(b.x, b.z));
        let n = (b - a).normalize_or_zero().perp() * (e.width / 2.0);
        [a - n, b - n, b + n, a + n]
    }

    /// Horizontal length and rise of edge `e`.
    pub fn run_rise(&self, e: &Edge) -> (f64, f64) {
        let (a, b) = (self.nodes[e.a].p, self.nodes[e.b].p);
        (DVec2::new(b.x - a.x, b.z - a.z).length(), b.y - a.y)
    }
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

    /// Radius of the outline `radii` in direction `phi` (on the chord between the two columns
    /// either side of it).
    pub fn radius_at(&self, radii: &[f64], phi: f64) -> f64 {
        let poly = self.polygon(radii);
        let d = DVec2::new(phi.cos(), phi.sin());
        ray_hit(DVec2::ZERO, d, &poly).unwrap_or(0.0)
    }

    /// The outline `radii` moved in by at least `d` square to each of its edges: each column
    /// moves along its ray by `d / cos α`, α being the larger angle between the ray and the
    /// normals of the two edges beside it.
    pub fn inset(&self, radii: &[f64], d: f64) -> Vec<f64> {
        let poly = self.polygon(radii);
        let n = poly.len();
        (0..n)
            .map(|k| {
                let ray = poly[k].normalize_or_zero();
                let cos = [(poly[(k + n - 1) % n], poly[k]), (poly[k], poly[(k + 1) % n])]
                    .iter()
                    .map(|(a, b)| (*b - *a).perp().normalize_or_zero().dot(ray).abs())
                    .fold(1.0, f64::min);
                radii[k] - d / cos.max(0.5)
            })
            .collect()
    }

    /// Outline with these radii as a plan-view polygon (x, z).
    pub fn polygon(&self, radii: &[f64]) -> Vec<DVec2> {
        self.angles.iter().zip(radii).map(|(a, r)| DVec2::new(a.cos(), a.sin()) * *r).collect()
    }
}

/// Distance along the ray `o + t d` (t > 0, `d` a unit vector) to its first crossing of the closed
/// polygon `poly`, if any.
pub fn ray_hit(o: DVec2, d: DVec2, poly: &[DVec2]) -> Option<f64> {
    let n = poly.len();
    let mut best: Option<f64> = None;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let e = b - a;
        let den = d.perp_dot(e);
        if den.abs() < 1e-12 {
            continue;
        }
        let t = (a - o).perp_dot(e) / den;
        let u = (a - o).perp_dot(d) / den;
        if t > 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u) && best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    }
    best
}
