# Ramshackle towers

Procedurally grow whimsical stacked fantasy towers in 3D, then export the chosen view as a **drawing template**: construction lines in non-photo blue for pencilling and inking over by hand.

The generator does structure, proportion and perspective. You do the line quality, the texture and the whimsy.

![Template line layers for seed 77](docs/template-example.png)
![Sunlight and cast shadows for seed 77](docs/sunlight-example.png)

### Castle on a crag

A second generator (`mode=crag`) builds a medieval town on a terraced rock crag, crowned by a castle. It has arcaded retaining walls, stair climbs between the terraces, rows of houses and a town gate, all at metre scale (see `docs/castle-on-craig-plan.md`). The template is meant to be finished by hand or by an image model:

![Crag template for seed 4217](docs/crag-template-example.png)
![The same crag finished by an image model](docs/crag-finished-example.jpg)

*Top: the template, from `debug-png --what template mode=crag seed=4217 tiers=7 crag_height=140 town_dir=35 town_width=210 lean=0.8 castle_size=29`. Bottom: a finished drawing made from this crag's template by an image model (Gemini, AI-generated), which added the cliff, the vegetation and the landscape.*

## Run

Everything is one Rust binary. No npm: the page loads three.js from a CDN only to display the model.

```sh
cargo run --release -- serve                    # http://localhost:8080 (run from the repo root)
cargo run --release -- stats --n 100            # headless grammar check: modules placed / rejections per seed
cargo run --release -- stats --n 100 overhang=1.2 towers=0.4
cargo run --release -- svg --out t.svg seed=77 --fov 40 --az -20
cargo run --release -- debug-png --what template --out t.png seed=77   # also: depth, light
cargo test
```

`web/` is served from disk, so edits to the page need only a browser reload. Changes to Rust need the server restarted.

## Layout

| File | What it does |
|---|---|
| `src/params.rs` | `Params`: the knobs (seed, count, overhang, towers, wobble, stilt), shared by server, CLI and page |
| `src/rng.rs` | Seeded RNG. All randomness comes from here |
| `src/mesh.rs` | Triangle soup types (`Tri`, `Piece`, `Line`, `Scene`), `orient`/`quad`, JSON wire format |
| `src/prims.rs` | Primitive solids: cuboid, cylinder, cone, gable/hip roof, beam |
| `src/collide.rs` | Oriented boxes (separating axis test) and front-face ray queries |
| `src/grammar.rs` | `build(&Params)`, the stacking grammar: rock, root house, placement modes, supports, decorations |
| `src/edges.rs` | Crease and smooth (silhouette-candidate) edge extraction |
| `src/camera.rs` | Camera from three.js matrices, framing, projection, sun direction |
| `src/raster.rs` | CPU depth buffer, shadow map, sunlight buffer, PNG output |
| `src/template.rs` | Visible/hidden line splitting, shadow-zone tracing (marching squares + RDP), horizon and VPs |
| `src/svg.rs` | Layered SVG output |
| `src/server.rs` | axum routes: `GET /api/model`, `POST /api/template`, `GET /api/thumb`, `POST /api/debug/{depth,light,template}` |
| `src/main.rs` | CLI: `serve`, `stats`, `svg`, `debug-png` |
| `web/` | The page: orbit view, sliders, template overlay, layer toggles, SVG export, thumbnails |
| `docs/design.md` | Design notes, ideas and roadmap |

## How it works

**Grammar.** A jagged rock gets a stone root house on top. Then, until the module count is reached, the generator picks a host (weighted toward higher, less crowded houses) and proposes a child house or tower in one of five modes:
- `Terrace`: sits on the host; the host's roof is removed.
- `Top`: sits on a host that is already roofless.
- `Stilts`: perches above the host's ridge.
- `Side`: hangs off an outward-facing wall at some height.
- `Through` (towers only): goes through the host's roof, which stays.

A proposal is rejected if its oriented box hits any module other than its host. Each bottom corner of a house then looks for support:
1. Something within 0.15 below: it rests there.
2. Otherwise a vertical ray, up to the max stilt length: a stilt.
3. Otherwise a ~50° diagonal ray back toward the host: a brace.
4. Otherwise the module is rejected.

That rule (always visibly supported, never adequately) is the source of the whimsy.

Towers never stand on stilts, and the underside of a tower never shows. Its cylinder runs down until its whole bottom circle is buried in a roof, a house or rock below. If that would mean a long drop to rock (over 1.5 units), or there is nothing below within 4 units, a jagged rock pillar rises from the rock or the ground to carry it, provided no other house or stilt is in the way. Where a tower runs into a roof, a house or rock, the crossing is drawn as a line.

**Template.** The page sends its camera matrices; the server renders a CPU depth buffer at the page's size. Edges are crease edges (dihedral angle > 25°, view-independent) or smooth edges, which are drawn only where they are silhouettes for the current eye. Each line is sampled every ~2.5 px and split into visible and hidden runs, comparing against the deepest depth in a 3×3 neighbourhood plus a small tolerance. Shadow zones come from a shadow map plus Lambert facing, traced with marching squares on a 2 px grid and simplified with RDP. Windows, rails, floor lines and rock contours are 3D polylines run through the same visibility test.

## Known limitations

- **No CSG.** Intersecting pieces (roof into wall, chimney through roof) keep their own lines, which are hidden where buried but not trimmed at the intersection.
- **Visibility tolerance.** It's tuned for this scene scale (~10–20 units). Very small or very large scenes need `EPS_ABS`/`EPS_REL` in `template.rs` retuned.
- **Shadow-zone resolution.** Traced on a 2 px grid, so very thin slivers are dropped by an area filter.
- **Collision.** It only checks module bodies, not stilts or balconies, so a stilt can pass through a neighbour.
- **Near plane.** The rasterizer skips triangles behind the eye rather than clipping them; framing keeps the whole model in front, but zooming inside it will drop pieces.
