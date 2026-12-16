//! Local web server: the static page in `web/` plus a small JSON/SVG API.

use axum::{Json, Router, routing::get};
use glam::DVec3;
use tower_http::services::ServeDir;

use crate::mesh::{Mat, Piece, Scene, SceneJson, Tri};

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

async fn model() -> Json<SceneJson> {
    Json((&placeholder_scene()).into())
}

/// Step-1 placeholder: a unit cube sitting on the ground.
fn placeholder_scene() -> Scene {
    let v = |x, y, z| DVec3::new(x, y, z);
    let c = [
        v(-1., 0., -1.), v(1., 0., -1.), v(1., 0., 1.), v(-1., 0., 1.),
        v(-1., 2., -1.), v(1., 2., -1.), v(1., 2., 1.), v(-1., 2., 1.),
    ];
    let quads = [[0, 1, 2, 3], [4, 7, 6, 5], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]];
    let tris: Vec<Tri> = quads
        .iter()
        .flat_map(|q| [[c[q[0]], c[q[1]], c[q[2]]], [c[q[0]], c[q[2]], c[q[3]]]])
        .collect();
    Scene { pieces: vec![Piece { tris, mat: Mat::Stone }] }
}
