//! CPU rasterizer: a depth buffer for hidden-line tests and a shadow map for shadow zones.
//! Small scenes (a few thousand triangles) at screen resolution render in milliseconds.

use glam::dcamera::rh::view::look_at_mat4;
use glam::{DMat4, DVec3};

use crate::camera::Camera;
use crate::mesh::{Tri, tri_normal};

/// Marks a pixel that no triangle covers.
pub const EMPTY: u32 = u32::MAX;

/// Per-pixel view depth and triangle index, row-major from the top-left, `w` × `h`.
pub struct Frame {
    pub w: usize,
    pub h: usize,
    /// View-space depth of the nearest surface; 0 where empty.
    pub depth: Vec<f32>,
    /// Index into the triangle list of the nearest surface; [`EMPTY`] where empty.
    pub id: Vec<u32>,
}

impl Frame {
    /// Depth at pixel (x, y), or None outside the frame. Empty pixels give 0.
    pub fn depth_at(&self, x: i64, y: i64) -> Option<f32> {
        (x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h).then(|| self.depth[y as usize * self.w + x as usize])
    }
}

/// Fill triangle `s` (x, y in pixels; z = any attribute that is linear in screen space),
/// calling `plot(pixel_index, z)` for each pixel whose centre is inside.
fn raster(w: usize, h: usize, s: [DVec3; 3], mut plot: impl FnMut(usize, f64)) {
    let edge = |a: DVec3, b: DVec3, px: f64, py: f64| (b.x - a.x) * (py - a.y) - (b.y - a.y) * (px - a.x);
    let area = edge(s[0], s[1], s[2].x, s[2].y);
    if area.abs() < 1e-12 {
        return;
    }
    let min_x = s.iter().map(|p| p.x).fold(f64::INFINITY, f64::min).floor().max(0.0) as usize;
    let max_x = s.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max).ceil().min(w as f64 - 1.0);
    let min_y = s.iter().map(|p| p.y).fold(f64::INFINITY, f64::min).floor().max(0.0) as usize;
    let max_y = s.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max).ceil().min(h as f64 - 1.0);
    if max_x < 0.0 || max_y < 0.0 {
        return;
    }
    for y in min_y..=max_y as usize {
        let py = y as f64 + 0.5;
        for x in min_x..=max_x as usize {
            let px = x as f64 + 0.5;
            let b0 = edge(s[1], s[2], px, py) / area;
            let b1 = edge(s[2], s[0], px, py) / area;
            let b2 = 1.0 - b0 - b1;
            if b0 >= 0.0 && b1 >= 0.0 && b2 >= 0.0 {
                plot(y * w + x, b0 * s[0].z + b1 * s[1].z + b2 * s[2].z);
            }
        }
    }
}

/// Depth pass. Both faces of every triangle are drawn.
pub fn render_depth(cam: &Camera, tris: &[Tri]) -> Frame {
    let (w, h) = (cam.w, cam.h);
    let mut f = Frame { w, h, depth: vec![0.0; w * h], id: vec![EMPTY; w * h] };
    let project = cam.projector();
    for (i, t) in tris.iter().enumerate() {
        let p = t.map(&project);
        if p.iter().any(|q| q.z <= 1e-6) {
            continue; // behind the eye; the framing keeps everything in front
        }
        // 1/depth is linear in screen space, so interpolate that (perspective-correct).
        let s = p.map(|q| DVec3::new(q.x, q.y, 1.0 / q.z));
        raster(w, h, s, |k, inv| {
            let vz = (1.0 / inv) as f32;
            if f.depth[k] == 0.0 || vz < f.depth[k] {
                f.depth[k] = vz;
                f.id[k] = i as u32;
            }
        });
    }
    f
}

/// Orthographic depth map seen from the sun.
pub struct ShadowMap {
    /// World → light space: x, y in texels, z = distance from the light plane.
    m: DMat4,
    size: usize,
    depth: Vec<f32>,
    texel: f64,
}

impl ShadowMap {
    pub fn new(tris: &[Tri], sun_dir: DVec3, center: DVec3, radius: f64, size: usize) -> Self {
        let up = if sun_dir.y.abs() > 0.99 { DVec3::Z } else { DVec3::Y };
        let view = look_at_mat4(center + sun_dir * radius * 3.0, center, up);
        let extent = radius * 1.15;
        let texel = 2.0 * extent / size as f64;
        // view space (x right, y up, looking down -z) → texel coordinates, depth = -z.
        let to_tex = DMat4::from_cols_array(&[
            1.0 / texel, 0.0, 0.0, 0.0,
            0.0, -1.0 / texel, 0.0, 0.0,
            0.0, 0.0, -1.0, 0.0,
            size as f64 / 2.0, size as f64 / 2.0, 0.0, 1.0,
        ]);
        let m = to_tex * view;
        let mut depth = vec![f32::INFINITY; size * size];
        for t in tris {
            let s = t.map(|p| m.transform_point3(p));
            raster(size, size, s, |k, z| depth[k] = depth[k].min(z as f32));
        }
        ShadowMap { m, size, depth, texel }
    }

    /// True if `p` (on a surface with unit normal `n`) is reached by the sun.
    pub fn lit(&self, p: DVec3, n: DVec3) -> bool {
        // Normal offset plus a constant bias keep surfaces from shadowing themselves.
        let q = self.m.transform_point3(p + n * self.texel * 1.5);
        let (x, y) = (q.x.floor(), q.y.floor());
        if x < 0.0 || y < 0.0 || x >= self.size as f64 || y >= self.size as f64 {
            return true;
        }
        q.z <= self.depth[y as usize * self.size + x as usize] as f64 + self.texel * 1.5
    }
}

/// Shading of the visible surface at each pixel: None for empty, otherwise the sun's
/// Lambert factor (0 when facing away from the sun or in cast shadow).
pub fn sunlight(cam: &Camera, frame: &Frame, tris: &[Tri], sun_dir: DVec3, center: DVec3, radius: f64) -> Vec<Option<f64>> {
    let sm = ShadowMap::new(tris, sun_dir, center, radius, 2048);
    let normals: Vec<DVec3> = tris.iter().map(|t| tri_normal(t).normalize_or_zero()).collect();
    (0..frame.w * frame.h)
        .map(|k| {
            let id = frame.id[k];
            if id == EMPTY {
                return None;
            }
            let n = normals[id as usize];
            let facing = n.dot(sun_dir);
            if facing <= 0.0 {
                return Some(0.0);
            }
            let p = cam.unproject((k % frame.w) as f64 + 0.5, (k / frame.w) as f64 + 0.5, frame.depth[k] as f64);
            Some(if sm.lit(p, n) { facing } else { 0.0 })
        })
        .collect()
}

/// Encode an 8-bit greyscale image as PNG.
pub fn png_gray(w: usize, h: usize, px: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(px)).expect("in-memory PNG encoding cannot fail");
    out
}

/// Debug view of the depth buffer: near is light, far is dark, empty is white.
pub fn depth_image(f: &Frame) -> Vec<u8> {
    let filled = f.depth.iter().copied().filter(|&d| d > 0.0);
    let (lo, hi) = filled.fold((f32::INFINITY, 0.0f32), |(lo, hi), d| (lo.min(d), hi.max(d)));
    f.depth
        .iter()
        .map(|&d| if d == 0.0 { 255 } else { (220.0 - 180.0 * (d - lo) / (hi - lo).max(1e-6)) as u8 })
        .collect()
}

/// Debug view of the sunlight: empty is white, shadow is dark grey, lit faces by Lambert factor.
pub fn light_image(light: &[Option<f64>]) -> Vec<u8> {
    light.iter().map(|l| match l { None => 255, Some(0.0) => 60, Some(f) => (120.0 + 120.0 * f) as u8 }).collect()
}

/// Draw a line into a greyscale image, keeping the darker value where lines cross.
pub fn draw_line(img: &mut [u8], w: usize, h: usize, a: [f64; 2], b: [f64; 2], grey: u8) {
    let n = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil().max(1.0) as usize;
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let (x, y) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
        if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h {
            let k = y as usize * w + x as usize;
            img[k] = img[k].min(grey);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::transform_tris;
    use crate::prims::cuboid;

    #[test]
    fn cube_depth_and_shadow() {
        // A 2×2×2 cube on a big floor slab, viewed from the front and a little above.
        let mut tris = cuboid(1.0, 2.0, 1.0);
        let mut floor = cuboid(6.0, 0.1, 6.0);
        transform_tris(&mut floor, &DMat4::from_translation(DVec3::new(0.0, -0.1, 0.0)));
        let n_cube = tris.len() as u32;
        tris.extend(floor);
        let cam = Camera::framing(DVec3::new(0.0, 1.0, 0.0), 3.0, DVec3::new(0.0, 0.3, 1.0), 30.0, 200, 200);
        let f = render_depth(&cam, &tris);
        let mid = 100 * 200 + 100;
        assert!(f.id[mid] < n_cube, "the cube covers the centre");
        // The centre ray (toward the eye, from the target) meets the front face z = 1 here:
        let dir = DVec3::new(0.0, 0.3, 1.0).normalize();
        let expect = cam.project(DVec3::new(0.0, 1.0, 0.0) + dir / dir.z).z;
        assert!((f.depth[mid] as f64 - expect).abs() < 0.05, "{} vs {expect}", f.depth[mid]);
        assert_eq!(f.id[0], EMPTY, "the top-left corner is empty");

        // Sun straight from behind the cube (−z) and above: the cube's front face is dark,
        // and the floor just in front of it is in the cube's shadow.
        let sun = DVec3::new(0.0, 1.0, -1.0).normalize();
        let light = sunlight(&cam, &f, &tris, sun, DVec3::new(0.0, 1.0, 0.0), 8.0);
        assert_eq!(light[mid], Some(0.0));
        let in_front = cam.project(DVec3::new(0.0, 0.0, 1.5));
        let k = in_front.y as usize * 200 + in_front.x as usize;
        assert!(f.id[k] >= n_cube, "pixel in front of the cube shows the floor");
        assert_eq!(light[k], Some(0.0), "floor in front of the cube is shadowed");
        let far_side = cam.project(DVec3::new(4.5, 0.0, 1.5));
        let k = far_side.y as usize * 200 + far_side.x as usize;
        assert!(light[k].unwrap() > 0.5, "open floor is lit");
    }
}
