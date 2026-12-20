// Thin viewer. All geometry and the template come from the Rust server (src/server.rs);
// this file only displays them, orbits the camera and saves the SVG.
import * as THREE from 'three';
import {OrbitControls} from 'three/addons/controls/OrbitControls.js';

const $ = id => document.getElementById(id);
const stage = $('stage'), canvas = $('gl'), svgBox = $('tpl'), status = $('status'), msg = $('msg');

/* ---------- state ---------- */
// Model parameters: each maps 1:1 onto a field of Params in src/params.rs.
const P = {mode: 'tower', seed: 4217, count: 16, overhang: 0.6, towers: 0.2, wobble: 0.5, stilt: 3.2,
  tiers: 5, crag_height: 90, town_dir: 110, town_width: 180, lean: 0.8, castle_size: 22, houses: 0.85, axis_jitter: 0};
// View settings: not part of the model.
const V = {fov: 30, az: -40, ink: '#6fc3ea', mode: 'overlay'};
const LAYERS = [
  ['visible', 'Visible edges'], ['hidden', 'Hidden edges (draw through)'], ['contour', 'Cross-contours'],
  ['detail', 'Windows, doors, rails'], ['shadow', 'Light and shadow zones'], ['guide', 'Horizon and vanishing points'],
];
const layerOn = Object.fromEntries(LAYERS.map(([k]) => [k, true]));
let group = null, sphere = null, framed = false, W = 2, H = 2;

/* ---------- three.js scene ---------- */
const MAT_COLOR = {stone: 0xd9d1c3, plank: 0xb48a5e, roof: 0xc76b43, rock: 0x9d968b, timber: 0x6e4d31, earth: 0x8f7a5a};
const renderer = new THREE.WebGLRenderer({canvas, antialias: true});
renderer.shadowMap.enabled = true;
const scene = new THREE.Scene();
scene.background = new THREE.Color(0xf3f1ec);
scene.add(new THREE.HemisphereLight(0xffffff, 0x8d8476, 1.4));
const sun = new THREE.DirectionalLight(0xffffff, 2.2);
sun.castShadow = true; sun.shadow.mapSize.set(2048, 2048); sun.shadow.bias = -0.0004; sun.shadow.normalBias = 0.04;
scene.add(sun, sun.target);
const camera = new THREE.PerspectiveCamera(V.fov, 1, 0.1, 5000);
const controls = new OrbitControls(camera, canvas);
controls.addEventListener('change', () => { fitDepthRange(); draw(); });
controls.addEventListener('start', () => { if (V.mode !== 'shaded') { svgBox.style.visibility = 'hidden'; canvas.style.visibility = 'visible'; } });
controls.addEventListener('end', () => scheduleTemplate(10));

let drawQueued = false;
function draw() {
  if (drawQueued) return;
  drawQueued = true;
  requestAnimationFrame(() => { drawQueued = false; placeSun(); renderer.render(scene, camera); });
}

/** Same rule as Camera::sun_dir in src/camera.rs: camera's horizontal direction turned by az, 50° up. */
function placeSun() {
  if (!sphere) return;
  const c = new THREE.Vector3(...sphere[0]), r = sphere[1];
  const back = camera.position.clone().sub(controls.target); back.y = 0;
  if (back.lengthSq() < 1e-12) back.set(0, 0, 1);
  back.normalize().applyAxisAngle(new THREE.Vector3(0, 1, 0), V.az * Math.PI / 180);
  const el = 50 * Math.PI / 180, dir = back.multiplyScalar(Math.cos(el)).add(new THREE.Vector3(0, Math.sin(el), 0));
  sun.position.copy(c).addScaledVector(dir, r * 3); sun.target.position.copy(c);
  const sc = sun.shadow.camera;
  sc.left = sc.bottom = -r * 1.15; sc.right = sc.top = r * 1.15; sc.near = 0.1; sc.far = r * 6; sc.updateProjectionMatrix();
}

function fitDepthRange() {
  const d = camera.position.distanceTo(controls.target), r = sphere ? sphere[1] : 10;
  camera.near = Math.max(0.1, d - r * 3); camera.far = d + r * 4; camera.updateProjectionMatrix();
}

/** Look at the model from `dir` (default: current direction), filling the frame. Mirrors Camera::framing. */
function frame(dir = camera.position.clone().sub(controls.target).normalize()) {
  camera.fov = V.fov;
  const [c, r] = sphere, center = new THREE.Vector3(...c);
  const vf = camera.fov * Math.PI / 180, hf = 2 * Math.atan(Math.tan(vf / 2) * camera.aspect);
  const dist = r * 1.06 / Math.sin(Math.min(vf, hf) / 2);
  camera.position.copy(center).addScaledVector(dir, dist);
  camera.near = Math.max(0.1, dist - r * 3); camera.far = dist + r * 4;
  camera.updateProjectionMatrix();
  controls.target.copy(center); controls.update();
}

/* ---------- server calls ---------- */
/** What the server needs to see what we see. Matches ViewRequest in src/server.rs. */
function viewRequest() {
  camera.updateMatrixWorld();
  return {
    params: P, az: V.az, ink: V.ink,
    camera: {view: [...camera.matrixWorldInverse.elements], proj: [...camera.projectionMatrix.elements], w: W, h: H},
  };
}
const postView = path => fetch(path, {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(viewRequest())});

let modelReq = 0;
async function load() {
  const t0 = performance.now(), id = ++modelReq;
  const q = new URLSearchParams({...P, ...Object.fromEntries(new URLSearchParams(location.search))});
  const res = await fetch('/api/model?' + q);
  if (!res.ok) { status.textContent = 'Model request failed: ' + res.status; return; }
  const m = await res.json();
  if (id !== modelReq) return; // a newer request superseded this one
  if (group) { scene.remove(group); group.traverse(o => o.geometry?.dispose()); }
  group = new THREE.Group();
  for (const mesh of m.meshes) {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(mesh.positions, 3));
    g.computeVertexNormals();
    const m3 = new THREE.Mesh(g, new THREE.MeshLambertMaterial({color: MAT_COLOR[mesh.mat]}));
    m3.castShadow = m3.receiveShadow = true;
    group.add(m3);
  }
  // Preview of what the template traces: crease edges plus annotation lines.
  const preview = new THREE.Group();
  const eg = new THREE.BufferGeometry();
  eg.setAttribute('position', new THREE.Float32BufferAttribute(m.edges, 3));
  preview.add(new THREE.LineSegments(eg, new THREE.LineBasicMaterial({color: 0x1f2a33})));
  const lineMat = {contour: new THREE.LineBasicMaterial({color: 0x2a6f99}), detail: new THREE.LineBasicMaterial({color: 0xb03a2e}), edge: new THREE.LineBasicMaterial({color: 0x222222})};
  for (const l of m.lines) {
    preview.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(l.pts.map(p => new THREE.Vector3(...p))), lineMat[l.cat]));
  }
  preview.name = 'preview';
  preview.visible = $('showEdges').checked;
  group.add(preview);
  scene.add(group);
  sphere = m.sphere;
  if (!framed) { frame(new THREE.Vector3(0.62, 0.34, 1).normalize()); framed = true; }
  status.textContent = `seed ${P.seed} · ${m.summary} · ${m.ms.toFixed(0)} ms`;
  draw();
  scheduleTemplate(30);
}

let templateT = 0, templateReq = 0;
function scheduleTemplate(ms) { clearTimeout(templateT); templateT = setTimeout(makeTemplate, ms); }
async function makeTemplate() {
  if (!sphere) return;
  const id = ++templateReq;
  try {
    const res = await postView('/api/template');
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const text = await res.text();
    if (id !== templateReq) return;
    svgBox.innerHTML = text;
    applyLayers();
  } catch (e) {
    status.textContent = 'Template failed: ' + e.message;
  }
  applyMode();
}

/* ---------- controls ---------- */
// [param, label, min, max, step, generator mode it applies to]
const SLIDERS = [
  ['count', 'Modules', 3, 32, 1, 'tower'],
  ['overhang', 'Overhang (plausible to Seuss)', 0, 1.4, 0.05, 'tower'],
  ['towers', 'Towers', 0, 1, 0.05, 'tower'],
  ['wobble', 'Wobble', 0, 1.5, 0.05, 'tower'],
  ['stilt', 'Longest stilt allowed', 0.5, 7, 0.1, 'tower'],
  ['tiers', 'Tiers (apron to summit)', 4, 7, 1, 'crag'],
  ['crag_height', 'Crag height (m)', 40, 140, 5, 'crag'],
  ['town_dir', 'Town flank direction (°)', 0, 360, 5, 'crag'],
  ['town_width', 'Town flank width (°)', 90, 270, 5, 'crag'],
  ['lean', 'Lean (terraced to sheer cliff)', 0, 1, 0.05, 'crag'],
  ['castle_size', 'Summit radius for the castle (m)', 12, 40, 1, 'crag'],
  ['houses', 'Houses (share of plots built on)', 0, 1, 0.05, 'crag'],
  ['axis_jitter', 'House axes (keep\'s to own street)', 0, 1, 0.05, 'crag'],
];
const slider = (k, label, min, max, step, val, shown, mode = '') =>
  `<label class="r"${mode && ` data-for="${mode}"`}>${label}<output id="o-${k}">${shown}</output><input type="range" id="${k}" min="${min}" max="${max}" step="${step}" value="${val}"></label>`;
$('controls').innerHTML = `
  <fieldset><legend>Structure</legend>
    <div class="row"><input type="number" id="seed" aria-label="Seed" value="${P.seed}"><button id="reroll">Reroll</button><button id="thumbBtn">Thumbnails</button></div>
    <div class="row"><select id="genmode" aria-label="Generator">
      <option value="tower">Ramshackle tower</option><option value="crag">Castle on a crag</option></select></div>
    ${SLIDERS.map(([k, label, min, max, step, mode]) => slider(k, label, min, max, step, P[k], P[k], mode)).join('')}
  </fieldset>
  <fieldset><legend>View</legend>
    <div class="seg row" role="group" aria-label="View mode"><button data-mode="shaded">3D</button><button data-mode="overlay">Overlay</button><button data-mode="template">Template</button></div>
    ${slider('fov', 'Perspective (lens angle)', 3, 75, 1, V.fov, V.fov + '°')}
    ${slider('az', 'Light direction', -90, 90, 5, V.az, V.az + '°')}
    <label class="chk"><input type="checkbox" id="showEdges"><span>Show crease edges and lines in 3D</span></label>
    <p class="note">Drag to orbit, scroll to zoom. A narrow lens is close to flat elevation; a wide lens gives dramatic three-point perspective.</p>
  </fieldset>
  <fieldset><legend>Template layers</legend>
    ${LAYERS.map(([k, t]) => `<label class="chk"><input type="checkbox" id="L-${k}" checked><span>${t}</span></label>`).join('')}
    <div class="row" style="margin-top:6px"><select id="ink" aria-label="Line colour">
      <option value="#6fc3ea">Non-photo blue</option><option value="#a3a3a3">Light grey</option><option value="#1f2a33">Ink black</option></select></div>
    <div class="row"><button id="dl">Save SVG</button><button id="copy">Copy SVG</button></div>
  </fieldset>
  <details><summary>Debug</summary><div class="row">
    <button data-debug="depth">Depth buffer</button><button data-debug="light">Sun/shadow buffer</button><button data-debug="template">Template PNG</button></div></details>`;

let regenT = 0;
for (const [k] of SLIDERS) {
  $(k).addEventListener('input', e => {
    P[k] = +e.target.value; $('o-' + k).textContent = e.target.value;
    clearTimeout(regenT); regenT = setTimeout(load, 60);
  });
}
function applyGenMode() {
  document.querySelectorAll('[data-for]').forEach(el => { el.style.display = el.dataset.for === P.mode ? '' : 'none'; });
}
$('genmode').addEventListener('change', e => { P.mode = e.target.value; applyGenMode(); framed = false; load(); });
applyGenMode();
$('seed').addEventListener('change', e => { P.seed = Math.max(0, e.target.value | 0); load(); });
$('reroll').addEventListener('click', () => { P.seed = (Math.random() * 1e6) | 0; $('seed').value = P.seed; load(); });
$('fov').addEventListener('input', e => { V.fov = +e.target.value; $('o-fov').textContent = V.fov + '°'; frame(); draw(); scheduleTemplate(120); });
$('az').addEventListener('input', e => { V.az = +e.target.value; $('o-az').textContent = V.az + '°'; draw(); scheduleTemplate(120); });
$('showEdges').addEventListener('change', e => {
  const pv = group?.getObjectByName('preview');
  if (pv) { pv.visible = e.target.checked; draw(); }
});
document.querySelectorAll('[data-mode]').forEach(b => b.addEventListener('click', () => { V.mode = b.dataset.mode; applyMode(); }));
for (const [k] of LAYERS) $('L-' + k).addEventListener('change', e => { layerOn[k] = e.target.checked; applyLayers(); });
$('ink').addEventListener('change', e => { V.ink = e.target.value; scheduleTemplate(10); });
document.querySelectorAll('[data-debug]').forEach(b => b.addEventListener('click', async () => {
  const res = await postView('/api/debug/' + b.dataset.debug);
  if (!res.ok) { status.textContent = 'Debug request failed: ' + res.status; return; }
  window.open(URL.createObjectURL(await res.blob()), '_blank');
}));

function applyLayers() {
  svgBox.querySelectorAll('g[data-layer]').forEach(g => { g.style.display = layerOn[g.dataset.layer] ? '' : 'none'; });
}
function applyMode() {
  document.querySelectorAll('[data-mode]').forEach(b => b.classList.toggle('on', b.dataset.mode === V.mode));
  canvas.style.visibility = V.mode === 'template' ? 'hidden' : 'visible';
  canvas.style.opacity = V.mode === 'overlay' ? '.45' : '1';
  svgBox.style.visibility = V.mode === 'shaded' ? 'hidden' : 'visible';
}

/* ---------- thumbnails: a sheet of silhouettes to pick a composition from ---------- */
const thumbs = $('thumbs');
$('thumbBtn').addEventListener('click', () => {
  const base = (Math.random() * 1e6) | 0;
  const d = camera.position.clone().sub(controls.target).normalize();
  const seeds = Array.from({length: 12}, (_, i) => base + i * 7919);
  thumbs.innerHTML = '<div class="hd"><span>Pick a silhouette</span><button id="thClose">Close</button></div>' +
    seeds.map(sd => {
      const q = new URLSearchParams({...P, seed: sd, dx: d.x, dy: d.y, dz: d.z, fov: V.fov});
      return `<figure tabindex="0" data-seed="${sd}"><img alt="Silhouette for seed ${sd}" src="/api/thumb?${q}"><figcaption>seed ${sd}</figcaption></figure>`;
    }).join('');
  thumbs.hidden = false;
  $('thClose').onclick = () => { thumbs.hidden = true; };
  thumbs.querySelectorAll('figure').forEach(fg => {
    const go = () => { P.seed = +fg.dataset.seed; $('seed').value = P.seed; thumbs.hidden = true; load(); };
    fg.onclick = go;
    fg.onkeydown = e => { if (e.key === 'Enter') go(); };
  });
});

/* ---------- export ---------- */
/** The current template with switched-off layers removed, on a white background. */
function exportSVG() {
  const src = svgBox.querySelector('svg');
  if (!src) return null;
  const c = src.cloneNode(true);
  c.querySelectorAll('g[data-layer]').forEach(g => { if (!layerOn[g.dataset.layer]) g.remove(); else g.removeAttribute('style'); });
  c.insertAdjacentHTML('afterbegin', `<rect width="${W}" height="${H}" fill="#fff"/>`);
  return '<?xml version="1.0" encoding="UTF-8"?>\n' + new XMLSerializer().serializeToString(c);
}
$('copy').addEventListener('click', async () => {
  const s = exportSVG();
  if (!s) { msg.textContent = 'No template yet.'; return; }
  try { await navigator.clipboard.writeText(s); msg.textContent = 'SVG copied. Paste it into a file ending in .svg, or straight into Inkscape.'; }
  catch { msg.textContent = 'Copy was blocked by the browser.'; }
});
$('dl').addEventListener('click', () => {
  const s = exportSVG();
  if (!s) { msg.textContent = 'No template yet.'; return; }
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([s], {type: 'image/svg+xml'}));
  a.download = `tower-${P.seed}.svg`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
});

/* ---------- layout ---------- */
new ResizeObserver(() => {
  const r = stage.getBoundingClientRect();
  W = Math.max(2, r.width | 0); H = Math.max(2, r.height | 0);
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.setSize(W, H, false);
  camera.aspect = W / H; camera.updateProjectionMatrix();
  if (sphere) { frame(); scheduleTemplate(150); }
  draw();
}).observe(stage);

applyMode();
load();
