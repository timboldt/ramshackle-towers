# Castle on a crag: plan

Goal: a generator for a medieval town climbing a terraced rock crag, crowned by a castle, exported through the existing template pipeline (hidden lines, contours, shadow zones, guides), plus image-model conditioning exports.

## Reference

Issue #2 ("Ideas") has two images that set the target:

- **The underdrawing** (blue, non-photo-blue linework): what the template should look like. Massing only: boxes with gable-prism roofs, cylinders with cone or flat tops, thick walls with round-arch openings through them, stairs drawn as slanted slabs with a few parallel stringer lines. The crag is two or three polygonal plateaus with **a few large planar facets** and vertical fracture lines, not noisy rock. Buildings mostly share **two plan axes**, so the vanishing-point rays fit most of the scene. The page also shows faint construction lines: a horizon, rays converging on the VPs, and cylinder axes.
- **The finished drawing** (pen and ink with a grey wash): what an artist or image model makes from that underdrawing. A tall, sheer crag in portrait format. The town climbs **one flank** on built terraces held up by arcaded retaining walls, and the far side is bare cliff. A lower town spreads over flat ground at the foot, with a town gate. Long diagonal stair flights cross the walls, and switchbacks link the lower terraces. The castle has a curtain wall with many round towers (crenellated or conical tops) and a keep cluster. The houses are tall, narrow and jettied, many with their backs to the rock. Later features also appear: timber galleries on braces hanging off the cliff, and arched viaducts to a neighbouring crag.

The pipeline is: generator → template (the underdrawing) → artist or image model (the finished drawing). Every decision below should serve the underdrawing first.

## Target look

Massing-level boxes, cylinders, wedge roofs, stairs and arched walls on a stepped crag. The castle stands on the summit. Houses stand on terraces held up by retaining walls, and stairs join the levels. Correct by construction: every terrace reachable, every stair within its grade, nothing floating.

## Keep / replace

**Keep as they are:** `rng`, `mesh` (`Scene`, `Piece`, `Line`, `orient`/`quad`), `prims`, `edges`, `camera`, `raster`, `svg`, the CLI structure, and the determinism rules in CLAUDE.md.

**Generalise (M0):** `template`, `server` and `main` currently depend on the tower generator. `template::template` takes `&Tower` and calls `root_yaw()` for the guides, and the server and CLI call `grammar::build` directly (6 call sites). `grammar::Stats` is specific to the tower mode.

**Retire, don't delete:** the stacking grammar stays buildable as `mode=tower` so nothing regresses, but gets no new work.

**New:** a `crag` module tree producing the same `Scene`.

```
src/model.rs         Model { scene, guide_yaw, stats }, build(&Params) dispatching on mode
src/crag/mod.rs      build(&Params) -> Crag { layout, scene, stats }
src/crag/layout.rs   abstract data: tiers, path graph, terraces, plots, walls
src/crag/terrain.rs  tiers, rock faces, tier-top surfaces
src/crag/paths.rs    circulation graph: landings, flights, walks
src/crag/sites.rs    terraces, retaining walls, plots
src/crag/castle.rs   curtain wall, towers, gatehouse, keep
src/crag/town.rs     houses on plots
src/prims.rs         + stair, ramp, arched wall, arcade, crenellated parapet
src/support.rs       stilt/brace support search pulled out of grammar's Builder
```

Keep the **layout** (abstract data) separate from the **geometry** (triangles). Invariant tests run on the layout. Geometry is derived from it, and prims tests check that the geometry is closed.

## Design decisions

These are fixed up front because later milestones depend on them.

1. **Size everything from what it has to hold.** Don't draw random shrink factors. Work inside out: the summit radius comes from `castle_size`. Each ring's width on the town side comes from its contents: house depth (6–8 m), path (1.5 m), wall (~1 m), the face run of the tier above (rise / tan(face angle)), and the footprint of any stair standing on it. Lean and jitter only use the slack left over. This is what makes "every terrace buildable" hold by construction.
2. **A town flank and a cliff flank.** Choose a town sector, an angular range about 150–220° wide centred on `town_dir`. Rings are wide inside it and narrow to almost nothing outside it, so the far side reads as one sheer cliff. This is what "lean" means here: the summit shifts away from the town flank.
3. **One polar frame.** Every tier outline is r_i(θ) about a single crag centre, sampled at the same angles θ_k. Nesting is then a per-angle comparison, every face is quads between consecutive rings, and the mesh is closed by construction (the current `rock()` already works this way). Lean comes from the flanks, not from a moved centre: `lean` shrinks the cliff-flank rings (as (1 − lean)²), and rings narrower than `MIN_LEDGE` (0.6 m) collapse to zero, so the faces merge into one sheer cliff and the summit sits over it. Each ring also gets a low-frequency bulge (two harmonics, up to +50%), so the tiers aren't concentric.
4. **Coarse facets.** Use 14 columns, so faces are large planar facets as in the underdrawing. Draw fracture lines as `Line`s, not as mesh noise: with jittered geometry the 25° crease threshold would mark lines everywhere. No horizontal strata contours: on near-vertical faces they stack into cake layers (tried in M1).
5. **Stairs are built against the face, standing on the lower terrace.** No boolean cuts into the rock. A stair's footprint uses lower-terrace width (counted in decision 1), and it is supported because it stands on that terrace.
6. **Retaining walls are the top of the face.** Under a terrace on the town flank, the rock face stops at some height and a vertical masonry wall carries on up to the terrace edge, then a parapet. Long walls get arcades. "Walls sit on rock" then holds by construction.
7. **Two plan axes.** Buildings snap their yaw to the keep's axes (0°/90°) by default, with an `axis_jitter` knob to loosen this. The guide VPs come from the keep's yaw. This trades a little realism for a template the artist can rule lines from, which is what the reference shows.
8. **Metre scale, sized to the page.** A crag about 100 m tall on a 600×700 page is about 6 px per metre. A 0.18 m riser is about 1 px, and `trace` drops runs under 0.4 px. So stairs are a slanted slab plus 2–4 stringer or tread lines, never every step. Merlons (~0.5 m) are about 3 px and are fine as boxes.

## Milestones

Do one milestone per session. Each ends with `cargo test`, `cargo clippy --all-targets -- -D warnings`, `stats` output, and `debug-png --what template` images for seeds 1, 2 and 77, so the look can be reviewed before moving on.

### M0: Mode dispatch (done)
- `Params.mode` (`tower` | `crag`, default stays `tower` until M1 looks right), in `Params::set` and the page.
- `model::build(&Params) -> Model { scene, guide_yaw, stats }`. `template()` takes `&Scene` plus `guide_yaw`. The server, `debug-png`, `template` and `stats` all go through `model::build`. `stats` prints per-mode fields (serde `Value` or an enum).
- Update CLAUDE.md: the Rng is created in the mode's `build`; tower mode keeps its tolerances.
- Make `EPS_ABS` (and the 0.3/0.4 px `trace` cut-offs, if needed) scale with the scene radius, so the tower output stays the same and metre-scale scenes work.
- Tests: tower output is unchanged (the existing template test passes); `mode=crag` builds a placeholder scene.

### M1: Terraced crag terrain (done)
- 4–7 **tiers**, rises of `crag_height / (tiers − 1)` each, ±20%, with flat tops at `y_i`. Ring widths follow decisions 1–3: wide on the town flank, near zero on the cliff flank. The summit is the highest tier and fits the castle.
- **Rock faces** join each ring at `y_{i+1}` to its base polygon at `y_i`, inset by the face run (70–85°). One optional mid-ring with lateral jitter breaks the face into facets. Tier tops stay exactly flat.
- **Base:** tier 0 is a wide, nearly flat apron (the lower-town ground) with a short talus skirt at its rim.
- Lines: 5–9 fracture lines down each face (Contour layer).
- The layout records the tiers, ring polygons and buildable annuli (tier top minus the base of the face above it).
- Tests: the mesh is closed and outward (`assert_closed`, positive volume); tier tops are flat; the summit is highest; nesting holds (each ring plus its face run and minimum terrace width sits inside the ring below, per angle); on the town flank, each ring is at least the width decision 1 requires.
- Widths are checked radially. Perpendicular width can be less where an outline edge runs oblique to the radius, so M3 must check strips by true distance when it cuts them.

### M2: Circulation (done)
As built (`src/crag/paths.rs`):
- Each climb stands on the lower terrace in bands square to the face's base line, innermost first. Flights run along the base line (risers ≤ 0.18 on 0.28 treads, 32.7°; a 0.20/0.25 stair at 38.7° only when the gentle one cannot fit), with 1.5 m landings on straight runs and a landing block at every column corner. A climb too long for its columns switches back onto the next band out, up to `MAX_LEGS` = 4 legs; the top leg is always on the innermost band, and a pier at its top crosses the face's run to the upper terrace's path band.
- A climb uses the columns around `town_dir` whose lower ring holds its bands plus path, parapet and 0.5 m spare (and whose upper ring holds a path). Successive climbs alternate direction, starting at a random point along their columns, so walks along the terraces vary in length.
- Walks run along each tier's path band (inside the parapet line); an alley crosses the house band to each climb's foot. The town gate is on the apron's rim beside the first climb, with an 11° approach ramp down the skirt outside it.
- Each straight run of flights and landings is one solid (`prims::stair_run`), so a stair draws as one slab with a few tread lines; corner, turn and pier blocks are `prims::prism`. The rock's mid rows stay inside the face's base line so nothing pierces a stair.
- At the extremes (4 tiers, `crag_height` 140, `town_width` 90) about 2% of seeds leave a climb unrouted; the rest of the slider range routes every seed.

Original spec:
- **Path graph.** Nodes are landings, with a position and the tier they belong to. Edges are:
  - `Flight`: a stair, at most 40°, at most ~16 risers (~3 m) between landings;
  - `Ramp`: at most 12°, used only on the apron approach and for short rises;
  - `Walk`: level, along a terrace, joining where a climb arrives to where the next climb leaves.
- Route from the **town gate** on the apron's rim to the summit. A tier climb (10–20 m) is a stack of flights with landings, zig-zagging against the face, or one long diagonal flight across a retaining wall as in the reference. Successive climbs leave from different points on the town flank, so the walks run along the terraces and the path snakes up the town side.
- Each edge has a corridor (a path polygon about 1.5 m wide) in the layout. M3 and M5 use these.
- Geometry: `stair` prim (a slanted slab or wedge, stringer lines plus a few tread lines) and `ramp` prim. Both added to the prims tests.
- Tests: graph connected; every tier reachable from the gate; every flight and ramp within its grade; landing heights equal their tier tops or intermediate landing heights; flight footprints lie inside their lower tier's annulus.

### M3: Terraces, retaining walls, arches (done)
**As built:**
- **Walls are placed by the terrain** (`terrain::cut_faces`), before the paths. On each face under a town terrace, the contiguous town columns (weight > 0.5) get a wall whose foot is 40–80% of the rise below the terrace. The outer face is on the face's natural slope at that height, at least 0.6 m inside the face's base line so stairs pass in front. The rock is cut back to receive it: a vertical notch `WALL_T` deep and a ledge at the foot, so the wall stands on rock and the rock behind it is hidden. The terrace's outer edge moves out to the wall's face. Each face now has two extra rows (notch and foot); fracture lines on walled chords start at the foot.
- **Wall solids** (`sites.rs`, after the paths): the body (foot to terrace, with arcades) and the parapet (1 m) are separate solids, so terrace level shows as a coping line along the wall. Each is built straight in elevation and bent onto the face line, one band boundary per column.
- **Parapet gaps** wherever a level path corridor at the terrace's height overlaps the wall's plan (the piers, including one landing just past a wall's end).
- **Arcades:** 75% of walls at least 15 m long and tall enough. Openings are 3.5–5.5 m wide, 2–3.5 m apart, at most 1.8 times as tall as wide, round (70%) or pointed, with 1.2 m of masonry above the crowns. They are open to the ledge, so the rock notch shows as the back of each bay. About 30% of straight stretches stay blank, and openings keep 1 m from gaps (a pier stands under each) and 0.8 m from bends.
- **New prims:** `elevation` (any wall in elevation with openings: one closed solid, no T-junctions), `Opening`, `arcade_wall`, `arched_wall` and `arcade`.
- **Path clearance:** outlines are inset radially, so on an oblique chord the square distance is shorter than the radial one. `Layout::inset` moves each column in by `d / cos α` (α the steepest chord beside it). It's used for the path band (0.2 m clear of the parapet) and the house band's outer edge (0.2 m clear of the path).
- **Strips:** the house band (face base line to the path, inset as above) over the town's contiguous columns where the band is wide radially and at least `HOUSE_DEPTH` deep by true distance. Any stair, landing, alley or band walk whose corridor overlaps the band (exact polygon test) cuts out its angular range, plus 0.3 m each side. Strips shorter than 4 m are dropped. The apron gets strips too (the lower town).
- **Soil behind the stairs** (`fill.rs`, added after M3): each innermost stair leg and its landing blocks hold back a fill reaching from the stair's inner side past the rock's top edge above, with its top one smooth slope per leg (foot to top), lowered until it is at least 0.4 m below every tread and landing, so the stair stands above the bank as its retaining edge. The fill runs into the rock and the walls, and the template only draws mesh edges, so the lines where its top meets them are computed and drawn as visible edges (new `Cat::Edge`).
- **Tests (200 seeds):** the prims are closed and their volumes exact; both foot corners of every wall at every column lie on the rock mesh; walls stay inside the face's base line, and the terrace edge is the wall's face; arches are inside the wall, below the terrace and clear of gaps. No path corridor (trimmed by half its width at the ends, where the next edge covers the corner) passes through a wall's solid except over the top in a gap. Strips are clear of corridors at their height, at least a house deep by true distance, and do not overlap.
- **Stats** (100 seeds, defaults): 3 walls, about 37 arches, 7 strips, about 500 m of strip; every seed routes. At `tiers=4 crag_height=140 town_width=90`, 36 of 200 seeds have no strip (the town flank has at most one wide column), but every climb routes.

- **Terraces:** each annulus on the town flank minus the path corridors gives terrace strips.
- **Retaining walls** (decision 6): on the town flank, the top part of each face (40–80% of the rise) becomes a masonry wall with a parapet. Long walls get arcade openings.
- New prims: `arched_wall` (a thick wall slab with one round or pointed arch opening through it, closed mesh) and `arcade` (n openings). These also serve gates now and bridges later.
- Tests: no wall crosses a path corridor except where the path passes through an arch; walls stand on rock; prims are closed.

### M4: Castle on the summit (done)
As built (`src/crag/castle.rs`):
- **Curtain line:** the summit ring with convex corners beside edges under 8 m (or turning under 8°) dropped, so it stays inside the summit, then inset 3.6 m (the widest tower stands on the rock). The curtain is 2.4 m thick and 8–11 m to the wall walk, with a crenellated parapet (one solid in elevation, `prims::crenellated`) along its outer edge; body and parapet are separate solids, so the walk shows as a line. It runs the long way round from one gate tower to the other, bent onto the line like the retaining walls.
- **Gate:** at the curtain line's point nearest the pier's end, square to the wall there (the pier comes in square to the face below it, so the path may turn up to ~65° at the gate; mean 13°). A gatehouse block with a 3.2 m round or pointed arched passage (`arched_wall`), crenellated, 2–3 m above the walk, flanked by two r 2.9–3.2 towers on the line. It is set back from straddling the line, then narrowed, where a corner of the summit would put its front corners within 0.3 m of the edge. The path goes from the pier's end onto the gate's axis, through the passage and on to the keep's door.
- **Towers:** at convex corners turning 15° or more, then along runs at 14–18 m spacing, at least 3 m apart (along the wall and across it). r 2.2–2.9, 2.5–5.5 m above the walk; conical roofs (55%) or merlon boxes on the rim (`prims::merlon_ring`).
- **Keep:** a 10–13 × 8–11 m box, 16–22 m tall, with a hip or gable roof or crenellations, and a tall spired tower at a back corner (plus a smaller one at the opposite front corner half the time). On the gate's axes, which are the guide axes. Placed by sampling (beyond the court's centre from the gate first), 1.5 m clear of the curtain, its towers, the gatehouse and the walk to its door, which must approach from in front; shrunk if nothing fits.
- **Junction lines:** the template draws only mesh edges, so where castle solids interpenetrate (curtain into towers, keep into its towers, roofs into towers) the triangle–triangle crossings are added as `Cat::Edge` lines (`collide::meet`).
- **New prims:** `crenellated`, `merlon_ring`, `merlon_rect` (with `Crenels` sizes).
- **Tests (200 seeds):** the curtain's outer face, every tower and the gatehouse stand on the summit; tower centres lie on the wall line and towers stand apart; there are at least 4 towers; the keep and its towers are inside the court and clear of the curtain towers and gatehouse (`Obb`); the guide yaw is the keep's; the path stays on the gate's axis through the passage and reaches the keep's door, and no castle corridor passes through a tower or beside the passage in the gatehouse.
- **Stats** (100 seeds, defaults): about 10 towers, a 144 m curtain line, keep 19 m; every seed fits a keep.
- **Debugging:** `debug-png` and `svg` take `--zoom` and `--at x,y,z` to frame a detail (the summit: `--zoom 4 --at 0,98,0`; `town_dir=58` turns the town flank toward the default camera).

Original spec:
- Simplify the summit ring (minimum edge length about 8 m), then inset it to get the **curtain wall** line, with a crenellated parapet (merlons as boxes).
- **Towers** at convex corners and on long runs (spacing about 15–25 m): cylinders with conical or crenellated tops, and some taller than the wall.
- **Gatehouse** where the path reaches the summit: an `arched_wall` flanked by two towers.
- **Keep:** a cluster inside, off-centre: a tall box plus a taller tower or two, with spires. Its yaw is the scene's guide yaw.
- Tests: gatehouse on the path; tower centres on the wall line; keep inside the wall polygon; nothing collides (`Obb`).

### M5: Town (done)
As built (`src/crag/town.rs`, after the castle, since it needs the guide axes):
- **Plots:** cut one after another along each strip's outer (path) edge: 4–7 m wide, 5.5–8 m deep (at least 4.5), 0.3–1 m apart, and 15% of the time a 2–4 m passage or garden. Each front is square to the guide axis nearest the normal of the chord across its frontage (`axis_jitter` turns it toward that normal). It is pushed back from the path in 0.1 m steps, up to 3 m, until its roof, eaves included, is inside the strip (corners inside, no edge crossing). So it stands on the flat terrace with its back to the rock, clear of corridors, stairs and fill, because the strip is. Where the band curves, the plots stagger.
- **Houses** on some plots, with probability `houses` × (0.7 + 0.3 uphill) × (0.8 + 0.2 toward `town_dir`): 2–4 storeys of 2.8–3.2 m, gable (80%) or hip roofs at pitch 0.9–1.3 with a 0.3 m eave. 45% are jettied: the ground storey (stone) is set back 0.4–0.6 m under the upper storeys (plank), so the jetty shows as a line. A round-headed door goes on the ground storey's front where it is nearest the path, and windows on the upper storeys' fronts (`Cat::Detail`). A plot stays a yard if its door would be more than 2.5 m from the path band's corridor (`DOOR_REACH`: a forecourt where a house stands at an angle to its street), or if the door's nearest point on the band is past its strip's end.
- **Lanes:** walks only run between climbs, so each tier gets level walks along its path band from the walked range out to its last doors (plus 1.5 m), clamped to its strips' angular range. Beyond that range the band can turn sharply inward, and its inset no longer keeps the path out of the house band.
- **Town gate:** an arched wall (3.8 m passage, round or pointed) across the approach ramp, just outside the apron's rim, with a crenellated top, between two r 2.2–2.6 round towers (crenellated or conical) that stand at most 0.3 m into the apron. Everything stands on the skirt's foot. Its junctions with the skirt and the ramp are `Cat::Edge` lines.
- **Not done:** houses overhanging retaining walls on braces (houses stand on the band behind the path, not at the wall), so `support.rs` was not needed.
- **Tests (200 seeds, also varying `houses` and `axis_jitter`):** plots lie inside their strips and don't overlap; each house faces within 53° of the normal to the path band across its front; no corridor overlaps a house's roof footprint at any height it stands over; the ground storey's corners lie on the rock; every door is on its house and within `DOOR_REACH` of a walk at its level; no house solid crosses any other solid, rock included (`collide::meet`); gate towers stand outside the apron, and the ramp's corridor stays clear of the towers and goes through the gate's masonry only in the passage.
- **Stats** (100 seeds, defaults): 62 plots, 39 houses, 0.2 yards for door distance, 5.5 lanes (518 m); every seed routes. At `tiers=4 crag_height=140 town_width=90` there are hardly any strips, so about 1 plot per seed.

Original spec:
- Split terrace strips into **plots** along the walks, so house fronts face the path and their backs face the rock or the drop. Yaw snaps to the guide axes (decision 7).
- **Lower town** on the apron: plots along the approach to the town gate, plus a crenellated gate tower on the apron's rim.
- Houses use the existing house and roof prims: tall and narrow (2–4 storeys of about 3 m), with varied width and roof type. Some are jettied or overhang the retaining wall on braces (via `support.rs`).
- Density falls off downhill and toward the cliff flank. The castle side stays densest.
- Tests: no house intersects a path corridor or another house (`Obb`); every house door is next to a corridor; every house is supported.

### M6: Template and exports
- **Construction layer:** VP rays (a few converging lines from each VP on the page, or toward one off the page), the horizon, and cylinder axes. Drawn faint, as in the underdrawing.
- Optional line-weight falloff by depth (heavier near, lighter far) for dense scenes.
- **Default framing:** portrait, slightly from above, with the horizon around the castle's base, as in the reference.
- **Image-model exports** (CLI and server): visible-lines-only PNG on white; normalized depth PNG; flat material mask PNG (rock, stone, plank, roof, timber); a suggested prompt ("pen and ink with grey wash, medieval town on a crag…") with the light direction filled in from `az`.

### Later (do not start yet)
These are in the reference image but come after the core, in this order: timber cliff galleries on braces (the cliff flank), tower houses against the face, a stream with arched bridges on the apron, viaducts to a second crag, flags and spires on the keep. Also a less regular crag (M1 is fine for now, but still reads as stacked rings: try uneven tier counts per flank, spurs, split summits). Further out: SDF terrain with overhangs, districts and epochs, agents.

## Stats and invariants
Extend `stats` for crag mode: tiers, path edges by kind, max grade used, terraces, plots filled, houses, rejects by reason, ms. Add one property test that runs `crag::build` over 200 seeds and checks every invariant listed in the milestones. That test is the definition of "functionally correct".

## Conventions (in addition to CLAUDE.md)
- Units: 1 = 1 metre. A storey is about 3; a stair step has a 0.18 riser and a 0.28 tread; a path is about 1.5 wide. Real-world scale makes the proportions read right and the grade checks meaningful. Tower mode used arbitrary units; crag mode does not.
- Visibility tolerances scale with the scene radius (M0), not by hand.
- New knobs go in `Params` with page sliders, as before: `mode`, `tiers`, `crag_height`, `town_dir`, `town_width` (sector angle), `lean`, `castle_size` (all in from M1), then `houses`, `axis_jitter`.
