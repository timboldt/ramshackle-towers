//! Local web server: the static page in `web/` plus a small JSON/SVG API.

use axum::{Json, Router, extract::Query, routing::get};
use glam::{DMat4, DVec3};
use serde::Deserialize;
use tower_http::services::ServeDir;

use crate::mesh::{Cat, Kind, Line, Mat, Piece, Scene, SceneJson, transform_pts, transform_tris};
use crate::prims;

pub fn router() -> Router {
    Router::new()
        .route("/api/model", get(model))
        .fallback_service(ServeDir::new("web"))
}

pub async fn serve(port: u16) -> std::io::Result<()> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("serving on http://{addr}");
    axum::serve(listener, router()).await
}

#[derive(Deserialize, Default)]
struct ModelQuery {
    demo: Option<String>,
}

async fn model(Query(q): Query<ModelQuery>) -> Json<SceneJson> {
    let scene = match q.demo.as_deref() {
        _ => kit_scene(),
    };
    Json((&scene).into())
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
