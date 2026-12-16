//! Local web server: the static page in `web/` plus a small JSON/SVG API.

use std::time::Instant;

use axum::{
    Json, Router,
    extract::{Path, Query},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use tower_http::services::ServeDir;

use crate::mesh::{Cat, Kind, Line, Mat, Piece, Scene, SceneJson, transform_pts, transform_tris};
use crate::camera::Camera;
use crate::model::{self, Stats};
use crate::params::Params;
use crate::prims;
use crate::raster;
use crate::svg;
use crate::template;

pub fn router() -> Router {
    Router::new()
        .route("/api/model", get(model))
        .route("/api/template", post(template_svg))
        .route("/api/thumb", get(thumb))
        .route("/api/debug/{what}", post(debug_png))
        .fallback_service(ServeDir::new("web"))
}

pub async fn serve(port: u16) -> std::io::Result<()> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("serving on http://{addr}");
    axum::serve(listener, router()).await
}

#[derive(Deserialize, Default)]
struct DemoQuery {
    /// `kit` shows the primitive gallery instead of a tower.
    demo: Option<String>,
}

#[derive(Serialize)]
struct ModelJson {
    #[serde(flatten)]
    scene: SceneJson,
    /// One-line summary for the status bar.
    summary: String,
    stats: Option<Stats>,
    ms: f64,
}

/// `GET /api/model?mode=..&seed=..`: the scene's meshes and lines. Unknown query keys are ignored.
async fn model(Query(par): Query<Params>, Query(demo): Query<DemoQuery>) -> Json<ModelJson> {
    let t0 = Instant::now();
    let (scene, summary, stats) = if demo.demo.as_deref() == Some("kit") {
        (kit_scene(), "primitive kit".to_string(), None)
    } else {
        let m = model::build(&par);
        (m.scene, m.stats.summary(), Some(m.stats))
    };
    let ms = t0.elapsed().as_secs_f64() * 1e3;
    Json(ModelJson { scene: (&scene).into(), summary, stats, ms })
}

/// What the page sends for anything view-dependent.
#[derive(Deserialize)]
pub struct ViewRequest {
    #[serde(default)]
    pub params: Params,
    pub camera: Camera,
    /// Light direction, degrees around the vertical relative to the camera.
    #[serde(default = "default_az")]
    pub az: f64,
    /// Line colour, `#rrggbb`.
    #[serde(default = "default_ink")]
    pub ink: String,
}

fn default_ink() -> String {
    svg::NON_PHOTO_BLUE.into()
}

/// `POST /api/template`: the drawing template for this view, as SVG.
async fn template_svg(Json(req): Json<ViewRequest>) -> impl IntoResponse {
    let svg = template_document(&req.params, &req.camera, req.az, &req.ink, false);
    ([(header::CONTENT_TYPE, "image/svg+xml")], svg)
}

/// Build the scene for `par` and draw its template as seen by `cam`.
pub fn template_document(par: &Params, cam: &Camera, az: f64, ink: &str, background: bool) -> String {
    let m = model::build(par);
    svg::render(&template::template(&m.scene, m.guide_yaw, cam, az), ink, background)
}

fn default_az() -> f64 {
    -40.0
}

/// `POST /api/debug/{depth|light|template}`: the rasterizer's buffers as greyscale PNG.
async fn debug_png(Path(what): Path<String>, Json(req): Json<ViewRequest>) -> Result<impl IntoResponse, (StatusCode, String)> {
    let png = debug_image(&what, &req.params, &req.camera, req.az).ok_or((StatusCode::NOT_FOUND, format!("unknown debug image {what:?}")))?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png))
}

/// Depth or sunlight buffer of the scene for `par` seen by `cam`, as PNG bytes.
pub fn debug_image(what: &str, par: &Params, cam: &Camera, az: f64) -> Option<Vec<u8>> {
    let m = model::build(par);
    let scene = &m.scene;
    let tris = scene.tris();
    let frame = raster::render_depth(cam, &tris);
    let px = match what {
        "depth" => raster::depth_image(&frame),
        "light" => {
            let (c, r) = scene.sphere();
            raster::light_image(&raster::sunlight(cam, &frame, &tris, cam.sun_dir(az), c, r))
        }
        "template" => template_preview(&template::template(scene, m.guide_yaw, cam, az)),
        _ => return None,
    };
    Some(raster::png_gray(cam.w, cam.h, &px))
}

#[derive(Deserialize)]
struct ThumbQuery {
    /// View direction (from the model toward the eye).
    dx: f64,
    dy: f64,
    dz: f64,
    #[serde(default = "default_fov")]
    fov: f64,
}

fn default_fov() -> f64 {
    30.0
}

/// `GET /api/thumb?seed=..&dx=..&dy=..&dz=..`: a small silhouette PNG for picking a composition.
async fn thumb(Query(par): Query<Params>, Query(q): Query<ThumbQuery>) -> impl IntoResponse {
    let scene = model::build(&par).scene;
    let (c, r) = scene.sphere();
    let dir = DVec3::new(q.dx, q.dy, q.dz).try_normalize().unwrap_or(DVec3::Z);
    let cam = Camera::framing(c, r, dir, q.fov.clamp(3.0, 75.0), 180, 220);
    let frame = raster::render_depth(&cam, &scene.tris());
    let px: Vec<u8> = frame.id.iter().map(|&id| if id == raster::EMPTY { 255 } else { 52 }).collect();
    ([(header::CONTENT_TYPE, "image/png")], raster::png_gray(cam.w, cam.h, &px))
}

/// Line layers of a template drawn in greys (darker = more important), for viewing without a browser.
fn template_preview(t: &template::Template) -> Vec<u8> {
    let mut img = vec![255u8; t.w * t.h];
    let mut draw = |segs: &[[template::P2; 2]], grey| {
        for [a, b] in segs {
            raster::draw_line(&mut img, t.w, t.h, *a, *b, grey);
        }
    };
    draw(&t.hidden, 175);
    draw(&t.contour, 140);
    draw(&t.detail, 90);
    draw(&t.visible, 0);
    for lp in &t.shadow {
        for i in 0..lp.len() {
            raster::draw_line(&mut img, t.w, t.h, lp[i], lp[(i + 1) % lp.len()], 210);
        }
    }
    img
}

/// Gallery of every primitive in a row, for eyeballing the kit.
fn kit_scene() -> Scene {
    let at = |x: f64| DMat4::from_translation(DVec3::new(x, 0.0, 0.0));
    let place = |mut tris: Vec<_>, m: &DMat4| {
        transform_tris(&mut tris, m);
        tris
    };
    let mut pieces = vec![
        Piece::new(place(prims::cuboid(1.0, 2.0, 0.8), &at(0.0)), Mat::Stone, Kind::Body),
        Piece::new(place(prims::roof(2.0, 1.6, 2.0, 1.0, false, 0.28).0, &at(0.0)), Mat::Roof, Kind::Roof),
        Piece::new(place(prims::cuboid(0.8, 1.5, 1.2), &at(4.0)), Mat::Plank, Kind::Body),
        Piece::new(place(prims::roof(1.6, 2.4, 1.5, 1.0, true, 0.28).0, &at(4.0)), Mat::Roof, Kind::Roof),
        Piece::new(place(prims::cylinder(0.8, 3.0, 24), &at(8.0)), Mat::Stone, Kind::Body),
        Piece::new(place(prims::cone(1.04, 3.0, 1.76, 24), &at(8.0)), Mat::Roof, Kind::Roof),
        Piece::new(prims::beam(DVec3::new(11.0, 0.0, 0.0), DVec3::new(12.0, 2.5, 0.5), 0.13), Mat::Timber, Kind::Stilt),
    ];
    pieces.push(Piece::new(place(prims::cuboid(7.0, 0.1, 2.0), &DMat4::from_translation(DVec3::new(6.0, -0.1, 0.0))), Mat::Rock, Kind::Rock));
    let mut lines = vec![Line { cat: Cat::Contour, pts: prims::rect_xz(1.012, 0.812, 1.0) }];
    lines.push(Line { cat: Cat::Contour, pts: place_pts(prims::ring_pts(0.812, 1.5, 32), &at(8.0)) });
    Scene { pieces, lines }
}

fn place_pts(mut pts: Vec<DVec3>, m: &DMat4) -> Vec<DVec3> {
    transform_pts(&mut pts, m);
    pts
}
