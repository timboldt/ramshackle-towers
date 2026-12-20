//! The drawing template: every crease, silhouette and annotation line is sampled in screen space
//! against the depth buffer and split into visible and hidden runs. Shadow zones are traced from
//! the sunlight buffer. Horizon and vanishing points are added as guides.

use std::collections::HashMap;

use glam::{DQuat, DVec3};

use crate::camera::Camera;
use crate::edges::edges;
use crate::mesh::{Cat, Scene};
use crate::raster::{self, Frame};

/// Visibility tolerance: a sample is visible if it is no deeper than the surface in front of it
/// plus an absolute margin, plus a depth-proportional share. The absolute margin is EPS_ABS, or
/// the scene radius times EPS_ABS_PER_RADIUS if larger, so it grows with metre-scale scenes while
/// tower scenes (radius 9–31) keep exactly 0.05.
const EPS_ABS: f64 = 0.05;
const EPS_ABS_PER_RADIUS: f64 = EPS_ABS / 40.0;
const EPS_REL: f64 = 2e-4;
/// Sample spacing along each line, in pixels.
const STEP_PX: f64 = 2.5;
/// Shadow zones are traced on a grid this many pixels apart.
const SHADOW_CELL: usize = 2;
/// Shadow zones smaller than this many square pixels are dropped.
const SHADOW_MIN_AREA: f64 = 60.0;

pub type P2 = [f64; 2];

#[derive(Default)]
pub struct Template {
    pub w: usize,
    pub h: usize,
    /// Visible crease and silhouette edges.
    pub visible: Vec<[P2; 2]>,
    /// Hidden crease and silhouette edges ("draw through").
    pub hidden: Vec<[P2; 2]>,
    /// Visible cross-contours.
    pub contour: Vec<[P2; 2]>,
    /// Visible windows, doors, rails.
    pub detail: Vec<[P2; 2]>,
    /// Closed shadow-zone outlines.
    pub shadow: Vec<Vec<P2>>,
    pub guides: Vec<Guide>,
}

pub enum Guide {
    /// Horizon line across the page, from (0, y0) to (w, y1).
    Horizon { y0: f64, y1: f64 },
    /// The horizon is off the page: true if above.
    HorizonOffPage { above: bool },
    /// Vanishing point on the page.
    Vp { name: &'static str, at: P2 },
    /// Vanishing point off the page: arrow at the edge pointing toward it.
    VpOffPage { name: &'static str, edge: P2, angle: f64, pages_away: f64 },
}

/// Draw `scene` as seen by `cam`. `guide_yaw` orients the vanishing-point guides (the yaw of the
/// building whose axes the artist should rule from). `az` is the light direction.
pub fn template(scene: &Scene, guide_yaw: f64, cam: &Camera, az: f64) -> Template {
    let (c, r) = scene.sphere();
    let eps = EPS_ABS.max(r * EPS_ABS_PER_RADIUS);
    let tris = scene.tris();
    let frame = raster::render_depth(cam, &tris);
    let mut t = Template { w: cam.w, h: cam.h, ..Default::default() };
    let eye = cam.eye();
    for pc in &scene.pieces {
        let e = edges(&pc.tris);
        for [a, b] in e.crease {
            trace(cam, &frame, eps, a, b, &mut t.visible, Some(&mut t.hidden));
        }
        for s in e.smooth.iter().filter(|s| s.is_silhouette(eye)) {
            trace(cam, &frame, eps, s.a, s.b, &mut t.visible, Some(&mut t.hidden));
        }
    }
    for l in &scene.lines {
        let out = match l.cat {
            Cat::Contour => &mut t.contour,
            Cat::Detail => &mut t.detail,
            Cat::Edge => &mut t.visible,
        };
        for w in l.pts.windows(2) {
            trace(cam, &frame, eps, w[0], w[1], out, None);
        }
    }
    let light = raster::sunlight(cam, &frame, &tris, cam.sun_dir(az), c, r);
    t.shadow = shadow_zones(&light, cam.w, cam.h);
    t.guides = guides(cam, guide_yaw);
    t
}

/// Is a point at pixel (x, y) and view depth `vz` in front of what the depth buffer holds?
/// Uses the deepest of the 3×3 neighbourhood so lines on silhouettes and creases count as visible.
fn visible(f: &Frame, eps: f64, x: f64, y: f64, vz: f64) -> bool {
    let (ix, iy) = (x.floor() as i64, y.floor() as i64);
    if ix < 0 || iy < 0 || ix >= f.w as i64 || iy >= f.h as i64 {
        return true;
    }
    let mut deepest = 0.0f64;
    for dy in -1..=1 {
        for dx in -1..=1 {
            match f.depth_at(ix + dx, iy + dy) {
                Some(d) if d > 0.0 => deepest = deepest.max(d as f64),
                _ => return true, // next to empty space or the page edge: on the outline
            }
        }
    }
    vz <= deepest + eps + vz * EPS_REL
}

/// Sample segment a–b in screen space and push its visible runs to `vis` and hidden runs to `hid`.
fn trace(cam: &Camera, f: &Frame, eps: f64, a: DVec3, b: DVec3, vis: &mut Vec<[P2; 2]>, mut hid: Option<&mut Vec<[P2; 2]>>) {
    let (pa, pb) = (cam.project(a), cam.project(b));
    if pa.z <= 0.0 || pb.z <= 0.0 {
        return;
    }
    let len = (pb.truncate() - pa.truncate()).length();
    if len < 0.3 {
        return;
    }
    let n = (len / STEP_PX).ceil().max(1.0) as usize;
    let mut emit = |s: P2, e: P2, v: bool| {
        if (e[0] - s[0]).hypot(e[1] - s[1]) > 0.4 {
            if v {
                vis.push([s, e]);
            } else if let Some(h) = hid.as_deref_mut() {
                h.push([s, e]);
            }
        }
    };
    let mut prev = pa;
    let mut prev_vis = visible(f, eps, pa.x, pa.y, pa.z);
    let mut start = [pa.x, pa.y];
    for k in 1..=n {
        // Sample along the 3D segment, so depth along it is perspective-correct.
        let q = if k == n { pb } else { cam.project(a.lerp(b, k as f64 / n as f64)) };
        let qv = visible(f, eps, q.x, q.y, q.z);
        if qv != prev_vis {
            let mid = [(prev.x + q.x) / 2.0, (prev.y + q.y) / 2.0];
            emit(start, mid, prev_vis);
            start = mid;
            prev_vis = qv;
        }
        prev = q;
    }
    emit(start, [pb.x, pb.y], prev_vis);
}

/// Outlines of the unlit areas, traced on a coarse grid and simplified.
fn shadow_zones(light: &[Option<f64>], w: usize, h: usize) -> Vec<Vec<P2>> {
    let c = SHADOW_CELL;
    let (gw, gh) = (w / c, h / c);
    let dark = |x: usize, y: usize| light[(y * c) * w + x * c] == Some(0.0);
    let mask: Vec<bool> = (0..gh).flat_map(|y| (0..gw).map(move |x| (x, y))).map(|(x, y)| dark(x, y)).collect();
    marching_squares(&mask, gw, gh)
        .into_iter()
        .map(|l| rdp(&l, 0.9))
        .filter(|l| polygon_area(l).abs() * (c * c) as f64 > SHADOW_MIN_AREA)
        .map(|l| l.iter().map(|p| [p[0] * c as f64, p[1] * c as f64]).collect())
        .collect()
}

/// Closed outlines of the `true` regions of a `w` × `h` mask, in cell units (cell centres at integers).
pub fn marching_squares(mask: &[bool], w: usize, h: usize) -> Vec<Vec<P2>> {
    // Treat everything outside the mask as false, so every outline closes.
    let at = |x: i64, y: i64| x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && mask[y as usize * w + x as usize];
    // Points are cell-edge midpoints; key them by doubled coordinates so they are integers.
    type K = (i64, i64);
    let mut adj: HashMap<K, Vec<K>> = HashMap::new();
    let mut link = |a: K, b: K| {
        adj.entry(a).or_default().push(b);
        adj.entry(b).or_default().push(a);
    };
    for y in -1..h as i64 {
        for x in -1..w as i64 {
            let idx = (at(x, y) as u8) << 3 | (at(x + 1, y) as u8) << 2 | (at(x + 1, y + 1) as u8) << 1 | at(x, y + 1) as u8;
            let (top, right, bottom, left) = ((2 * x + 1, 2 * y), (2 * x + 2, 2 * y + 1), (2 * x + 1, 2 * y + 2), (2 * x, 2 * y + 1));
            match idx {
                1 | 14 => link(left, bottom),
                2 | 13 => link(bottom, right),
                3 | 12 => link(left, right),
                4 | 11 => link(top, right),
                5 => {
                    link(left, top);
                    link(bottom, right);
                }
                6 | 9 => link(top, bottom),
                7 | 8 => link(left, top),
                10 => {
                    link(top, right);
                    link(left, bottom);
                }
                _ => {}
            }
        }
    }
    // Every point has exactly two neighbours, so walking always closes a loop.
    let mut keys: Vec<K> = adj.keys().copied().collect();
    keys.sort(); // deterministic output
    let mut used = std::collections::HashSet::new();
    let mut loops = Vec::new();
    for k0 in keys {
        if used.contains(&k0) {
            continue;
        }
        let mut lp = Vec::new();
        let mut cur = Some(k0);
        while let Some(k) = cur {
            used.insert(k);
            lp.push([k.0 as f64 / 2.0, k.1 as f64 / 2.0]);
            cur = adj[&k].iter().copied().find(|n| !used.contains(n));
        }
        if lp.len() > 3 {
            loops.push(lp);
        }
    }
    loops
}

/// Ramer–Douglas–Peucker simplification (endpoints kept).
pub fn rdp(pts: &[P2], eps: f64) -> Vec<P2> {
    if pts.len() < 4 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0, pts.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        let ([ax, ay], [bx, by]) = (pts[i], pts[j]);
        let (dx, dy) = (bx - ax, by - ay);
        let len = dx.hypot(dy).max(1e-9);
        let (mut best, mut best_d) = (None, eps);
        for (k, p) in pts.iter().enumerate().take(j).skip(i + 1) {
            let d = ((p[0] - ax) * dy - (p[1] - ay) * dx).abs() / len;
            if d > best_d {
                best_d = d;
                best = Some(k);
            }
        }
        if let Some(k) = best {
            keep[k] = true;
            stack.push((i, k));
            stack.push((k, j));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Signed area (shoelace).
pub fn polygon_area(l: &[P2]) -> f64 {
    (0..l.len()).map(|i| {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        a[0] * b[1] - b[0] * a[1]
    }).sum::<f64>() / 2.0
}

fn guides(cam: &Camera, root_yaw: f64) -> Vec<Guide> {
    let mut g = Vec::new();
    let (w, h) = (cam.w as f64, cam.h as f64);
    let (eye, f) = (cam.eye(), cam.forward());
    // Horizon: the line through the vanishing points of all horizontal directions.
    let fh = DVec3::new(f.x, 0.0, f.z);
    if fh.length_squared() > 1e-6 {
        let fh = fh.normalize();
        let p1 = cam.project(eye + DQuat::from_rotation_y(0.3) * fh * 1e5);
        let p2 = cam.project(eye + DQuat::from_rotation_y(-0.3) * fh * 1e5);
        let slope = (p2.y - p1.y) / if (p2.x - p1.x).abs() < 1e-9 { 1e-9 } else { p2.x - p1.x };
        let (y0, y1) = (p1.y - slope * p1.x, p1.y + slope * (w - p1.x));
        if (0.0..=h).contains(&y0) || (0.0..=h).contains(&y1) {
            g.push(Guide::Horizon { y0, y1 });
        } else {
            g.push(Guide::HorizonOffPage { above: y0 < 0.0 });
        }
    }
    // Vanishing points of the root house's axes.
    let q = DQuat::from_rotation_y(root_yaw);
    for (name, ax) in [("x", q * DVec3::X), ("z", q * DVec3::Z), ("vertical", DVec3::Y)] {
        let d = ax.dot(f);
        if d.abs() < 0.02 {
            continue; // parallel to the picture plane: no vanishing point
        }
        let p = cam.project(eye + ax * d.signum() * 1e6);
        if (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y) {
            g.push(Guide::Vp { name, at: [p.x, p.y] });
            continue;
        }
        let (cx, cy) = (w / 2.0, h / 2.0);
        let (dx, dy) = (p.x - cx, p.y - cy);
        let pages_away = dx.hypot(dy) / w.max(h);
        if pages_away > 40.0 {
            continue;
        }
        let s = ((w / 2.0 - 18.0) / dx.abs().max(1e-9)).min((h / 2.0 - 18.0) / dy.abs().max(1e-9));
        g.push(Guide::VpOffPage { name, edge: [cx + dx * s, cy + dy * s], angle: dy.atan2(dx), pages_away });
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marching_squares_square() {
        // A 3×3 block inside a 5×5 mask gives one loop around it.
        let mask: Vec<bool> = (0..25).map(|i| (1..4).contains(&(i % 5)) && (1..4).contains(&(i / 5))).collect();
        let loops = marching_squares(&mask, 5, 5);
        assert_eq!(loops.len(), 1);
        // Corners are cut, so the area is the 3×3 block shrunk to its cell centres, plus half-cells: 3*3 - 4*0.125.
        assert!((polygon_area(&loops[0]).abs() - 8.5).abs() < 1e-9);
        // Simplification keeps it closed-ish and no larger.
        assert!(rdp(&loops[0], 0.9).len() <= loops[0].len());
    }

    #[test]
    fn template_has_every_layer() {
        let tower = crate::grammar::build(&crate::params::Params::default());
        let (c, r) = tower.scene.sphere();
        let cam = Camera::framing(c, r, DVec3::new(0.62, 0.34, 1.0), 30.0, 600, 700);
        let t = template(&tower.scene, tower.root_yaw(), &cam, -40.0);
        for (name, n) in [("visible", t.visible.len()), ("hidden", t.hidden.len()), ("contour", t.contour.len()), ("detail", t.detail.len()), ("shadow", t.shadow.len()), ("guides", t.guides.len())] {
            assert!(n > 0, "empty layer {name}");
        }
        assert!(t.visible.len() > t.hidden.len() / 4, "most edges should not be hidden");
    }
}
