//! Camera as the page sends it (three.js matrices), plus framing and sun placement.

use glam::dcamera::rh::{proj::opengl::perspective, view::look_at_mat4};
use glam::{DMat4, DQuat, DVec3, DVec4};
use serde::Deserialize;

/// A perspective camera. `view` and `proj` are column-major, exactly three.js's
/// `camera.matrixWorldInverse.elements` and `camera.projectionMatrix.elements`.
/// `w` × `h` is the output size in CSS pixels (SVG user units).
#[derive(Clone, Debug, Deserialize)]
pub struct Camera {
    pub view: [f64; 16],
    pub proj: [f64; 16],
    pub w: usize,
    pub h: usize,
}

/// Sun elevation above the horizon.
const SUN_ELEVATION_DEG: f64 = 50.0;

impl Camera {
    /// Camera looking at a bounding sphere from direction `dir` (from the centre toward the eye),
    /// close enough that the sphere fills the frame. Mirrors `frame()` in `web/app.js`.
    pub fn framing(center: DVec3, radius: f64, dir: DVec3, fov_deg: f64, w: usize, h: usize) -> Self {
        let aspect = w as f64 / h as f64;
        let vf = fov_deg.to_radians();
        let hf = 2.0 * ((vf / 2.0).tan() * aspect).atan();
        let dist = radius * 1.06 / (vf.min(hf) / 2.0).sin();
        let eye = center + dir.normalize() * dist;
        let near = (dist - radius * 3.0).max(0.1);
        let view = look_at_mat4(eye, center, DVec3::Y);
        let proj = perspective(vf, aspect, near, dist + radius * 4.0);
        Camera { view: view.to_cols_array(), proj: proj.to_cols_array(), w, h }
    }

    pub fn view_m(&self) -> DMat4 {
        DMat4::from_cols_array(&self.view)
    }

    pub fn proj_m(&self) -> DMat4 {
        DMat4::from_cols_array(&self.proj)
    }

    pub fn eye(&self) -> DVec3 {
        self.view_m().inverse().w_axis.truncate()
    }

    /// Unit view direction.
    pub fn forward(&self) -> DVec3 {
        -self.view_m().inverse().z_axis.truncate().normalize()
    }

    /// World point → (pixel x, pixel y, view depth). Depth is distance in front of the eye along
    /// the view axis; it is <= 0 for points behind the camera.
    pub fn project(&self, p: DVec3) -> DVec3 {
        let vp = self.view_m().transform_point3(p);
        let clip = self.proj_m() * DVec4::new(vp.x, vp.y, vp.z, 1.0);
        let (nx, ny) = (clip.x / clip.w, clip.y / clip.w);
        DVec3::new((nx + 1.0) / 2.0 * self.w as f64, (1.0 - ny) / 2.0 * self.h as f64, -vp.z)
    }

    /// Projector for many points: precomputes the combined matrices.
    pub fn projector(&self) -> impl Fn(DVec3) -> DVec3 + '_ {
        let (view, proj) = (self.view_m(), self.proj_m());
        let (w, h) = (self.w as f64, self.h as f64);
        move |p| {
            let vp = view.transform_point3(p);
            let clip = proj * DVec4::new(vp.x, vp.y, vp.z, 1.0);
            DVec3::new((clip.x / clip.w + 1.0) / 2.0 * w, (1.0 - clip.y / clip.w) / 2.0 * h, -vp.z)
        }
    }

    /// World point on the eye ray through pixel (x, y) at view depth `vz`.
    pub fn unproject(&self, x: f64, y: f64, vz: f64) -> DVec3 {
        let ndc = DVec3::new(x / self.w as f64 * 2.0 - 1.0, 1.0 - y / self.h as f64 * 2.0, 1.0);
        let ray = self.proj_m().inverse().project_point3(ndc); // view space, some depth
        let vp = ray * (vz / -ray.z);
        self.view_m().inverse().transform_point3(vp)
    }

    /// Unit direction toward the sun: the camera's horizontal direction rotated by `az_deg`
    /// about the vertical, raised 50°. So the light stays "over your shoulder" as you orbit.
    pub fn sun_dir(&self, az_deg: f64) -> DVec3 {
        let mut back = -self.forward();
        back.y = 0.0;
        let back = if back.length_squared() < 1e-12 { DVec3::Z } else { back.normalize() };
        let hz = DQuat::from_rotation_y(az_deg.to_radians()) * back;
        let el = SUN_ELEVATION_DEG.to_radians();
        hz * el.cos() + DVec3::Y * el.sin()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing_projects_centre_to_middle_and_round_trips() {
        let c = DVec3::new(1.0, 5.0, -2.0);
        let cam = Camera::framing(c, 8.0, DVec3::new(0.62, 0.34, 1.0), 30.0, 800, 600);
        let p = cam.project(c);
        assert!((p.x - 400.0).abs() < 1e-6 && (p.y - 300.0).abs() < 1e-6);
        assert!((p.z - (cam.eye() - c).length()).abs() < 1e-6);
        let q = DVec3::new(3.0, 7.0, 0.5);
        let pq = cam.project(q);
        assert!(cam.unproject(pq.x, pq.y, pq.z).distance(q) < 1e-9);
        // Above-centre points are higher on screen (smaller y).
        assert!(cam.project(c + DVec3::Y).y < 300.0);
    }

    #[test]
    fn sun_is_above_and_behind_the_viewer() {
        let cam = Camera::framing(DVec3::ZERO, 5.0, DVec3::new(0.0, 0.3, 1.0), 30.0, 100, 100);
        let s = cam.sun_dir(0.0);
        assert!((s.length() - 1.0).abs() < 1e-12);
        assert!(s.y > 0.7 && s.z > 0.5 && s.x.abs() < 1e-9);
    }
}
