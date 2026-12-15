# Ramshackle towers

Procedurally grow whimsical stacked fantasy towers in 3D, then export the chosen view as a **drawing template**: construction lines in non-photo blue for pencilling and inking over by hand.

The generator does structure, proportion and perspective. You do the line quality, the texture and the whimsy.

![Shaded models for three seeds](docs/shaded-examples.png)
![Template layers for seed 77](docs/template-example.png)

## Run

```sh
npm install
npm run dev          # http://localhost:5173
npm run stats        # headless grammar check: modules placed / rejection counts per seed
npm run stats -- 100 20 overhang=1.2 towers=0.4
npm run build        # static site in dist/ (relative paths, GitHub Pages friendly)
npm run single       # dist/tower.html, one self-contained file with three.js inlined
```

## Layout

| File | What it does |
|---|---|
| `src/geometry.js` | RNG, triangle-soup helpers, roof/box/tower module builders, OBBs, crease and smooth edge extraction |
| `src/grammar.js` | `build(params)`, the stacking grammar: rock, root house, placement loop, supports, decorations |
| `src/template.js` | `renderTemplate(ctx)`: depth and shadow passes, hidden-line classification, shadow-zone tracing, horizon/VP guides, SVG layer output |
| `src/main.js` | Renderer, orbit camera with dolly-zoom lens slider, UI, thumbnails, SVG export |
| `scripts/stats.mjs` | Runs the grammar in Node with no GPU |
| `docs/design.md` | Design notes, ideas and roadmap |

## How it works

**Grammar.** A jagged rock gets a stone root house on top. Then, until the module count is reached, the generator picks a host (weighted toward higher, less crowded modules) and proposes a child box or tower in one of four modes:
- `terrace`: sits on the host; the host's roof is removed.
- `top`: sits on a host that is already roofless.
- `stilts`: perches above the host's ridge.
- `side`: hangs off an outward-facing wall at some height.

A proposal is rejected if its oriented box hits any module other than its host. Each bottom corner then looks for support:
1. Something within 0.15 below: it rests there.
2. Otherwise a vertical ray, up to the max stilt length: a stilt.
3. Otherwise a 50°-ish diagonal ray back toward the host: a brace.
4. Otherwise the module is rejected.

That rule (always visibly supported, never adequately) is the source of the whimsy.

**Template.** Every mesh is kept as world-space triangles. Edges are crease edges (dihedral angle > 25°, view-independent) or smooth edges, which are emitted only when they are silhouettes for the current camera. Each line is sampled every ~2.5 px in screen space against a float depth pass and split into visible and hidden runs, with a 3×3 max-depth neighbourhood and a small epsilon. Shadow zones come from a shadow-mapped Lambert pass, thresholded, traced with marching squares and simplified with RDP. Windows, rails, floor lines and rock contours are 3D polylines run through the same visibility test.

## Known limitations

- **No CSG.** Intersecting pieces (roof into wall, chimney through roof) keep their own lines, which are hidden where buried but not trimmed at the intersection.
- **Visibility tolerance.** It's tuned for this scene scale (~10–20 units). Very small or very large scenes need `eps` in `template.js` retuned.
- **Shadow-zone resolution.** Traced on a 2 px grid, so very thin slivers are dropped by an area filter.
- **Collision.** It only checks module bodies, not stilts or balconies, so a stilt can pass through a neighbour.
- **`side` mode crowding.** It wastes tries. Typical runs need 50–200 tries for 16 modules (see `npm run stats`).
