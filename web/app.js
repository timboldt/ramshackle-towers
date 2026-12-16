// Thin viewer: all geometry comes from the Rust server; this file only displays it.
import * as THREE from 'three';
import {OrbitControls} from 'three/addons/controls/OrbitControls.js';

const $ = id => document.getElementById(id);
const stage = $('stage'), canvas = $('gl'), status = $('status');

const MAT_COLOR = {stone: 0xd9d1c3, plank: 0xb48a5e, roof: 0xc76b43, rock: 0x9d968b, timber: 0x6e4d31};

const renderer = new THREE.WebGLRenderer({canvas, antialias: true});
renderer.shadowMap.enabled = true;
const scene = new THREE.Scene();
scene.background = new THREE.Color(0xf3f1ec);
scene.add(new THREE.HemisphereLight(0xffffff, 0x8d8476, 1.4));
const sun = new THREE.DirectionalLight(0xffffff, 2.2);
sun.position.set(5, 10, 7);
scene.add(sun);
const camera = new THREE.PerspectiveCamera(30, 1, 0.1, 5000);
const controls = new OrbitControls(camera, canvas);
controls.addEventListener('change', draw);

let group = null, sphere = null, framed = false;

/* ---------- controls: each maps 1:1 onto a field of Params in src/params.rs ---------- */
const P = {seed: 4217, count: 16, overhang: 0.6, towers: 0.2, wobble: 0.5, stilt: 3.2};
const SLIDERS = [
  ['count', 'Modules', 3, 32, 1],
  ['overhang', 'Overhang (plausible to Seuss)', 0, 1.4, 0.05],
  ['towers', 'Towers', 0, 1, 0.05],
  ['wobble', 'Wobble', 0, 1.5, 0.05],
  ['stilt', 'Longest stilt allowed', 0.5, 7, 0.1],
];
$('controls').innerHTML =
  `<fieldset><legend>Structure</legend>
   <div class="row"><input type="number" id="seed" aria-label="Seed" value="${P.seed}"><button id="reroll">Reroll</button></div>` +
  SLIDERS.map(([k, label, min, max, step]) =>
    `<label class="r">${label}<output id="o-${k}">${P[k]}</output><input type="range" id="${k}" min="${min}" max="${max}" step="${step}" value="${P[k]}"></label>`).join('') +
  `</fieldset>
   <fieldset><legend>View</legend>
   <label class="chk"><input type="checkbox" id="showEdges"><span>Show crease edges and lines</span></label>
   </fieldset>`;
let regenT = 0;
const regen = () => { clearTimeout(regenT); regenT = setTimeout(load, 60); };
for (const [k] of SLIDERS) {
  $(k).addEventListener('input', e => { P[k] = +e.target.value; $('o-' + k).textContent = e.target.value; regen(); });
}
$('showEdges').addEventListener('change', e => {
  const pv = group?.getObjectByName('preview');
  if (pv) { pv.visible = e.target.checked; draw(); }
});
$('seed').addEventListener('change', e => { P.seed = Math.max(0, e.target.value | 0); load(); });
$('reroll').addEventListener('click', () => { P.seed = (Math.random() * 1e6) | 0; $('seed').value = P.seed; load(); });

function draw() { renderer.render(scene, camera); }

function frame(dir) {
  const [c, r] = sphere, center = new THREE.Vector3(...c);
  const vf = camera.fov * Math.PI / 180, hf = 2 * Math.atan(Math.tan(vf / 2) * camera.aspect);
  const dist = r * 1.06 / Math.sin(Math.min(vf, hf) / 2);
  camera.position.copy(center).addScaledVector(dir, dist);
  camera.near = Math.max(0.1, dist - r * 3); camera.far = dist + r * 4;
  camera.updateProjectionMatrix();
  controls.target.copy(center); controls.update();
}

let reqId = 0;
async function load() {
  const t0 = performance.now(), id = ++reqId;
  const q = new URLSearchParams({...P, ...Object.fromEntries(new URLSearchParams(location.search))});
  const res = await fetch('/api/model?' + q);
  if (!res.ok) { status.textContent = 'Model request failed: ' + res.status; return; }
  const m = await res.json();
  if (id !== reqId) return; // a newer request superseded this one
  if (group) { scene.remove(group); group.traverse(o => o.geometry?.dispose()); }
  group = new THREE.Group();
  for (const mesh of m.meshes) {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(mesh.positions, 3));
    g.computeVertexNormals();
    group.add(new THREE.Mesh(g, new THREE.MeshLambertMaterial({color: MAT_COLOR[mesh.mat]})));
  }
  // Preview of what the template will trace: crease edges plus annotation lines.
  const preview = new THREE.Group();
  const eg = new THREE.BufferGeometry();
  eg.setAttribute('position', new THREE.Float32BufferAttribute(m.edges, 3));
  preview.add(new THREE.LineSegments(eg, new THREE.LineBasicMaterial({color: 0x1f2a33})));
  const lineMat = {contour: new THREE.LineBasicMaterial({color: 0x2a6f99}), detail: new THREE.LineBasicMaterial({color: 0xb03a2e})};
  for (const l of m.lines) {
    preview.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(l.pts.map(p => new THREE.Vector3(...p))), lineMat[l.cat]));
  }
  preview.name = 'preview';
  preview.visible = $('showEdges').checked;
  group.add(preview);
  scene.add(group);
  sphere = m.sphere;
  if (!framed) { frame(new THREE.Vector3(0.62, 0.34, 1).normalize()); framed = true; }
  status.textContent = `seed ${P.seed} · ${m.modules} modules · ${m.stats.tries} tries · built in ${m.ms.toFixed(0)} ms, shown in ${(performance.now() - t0).toFixed(0)} ms`;
  draw();
}

new ResizeObserver(() => {
  const r = stage.getBoundingClientRect(), W = Math.max(2, r.width | 0), H = Math.max(2, r.height | 0);
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.setSize(W, H, false);
  camera.aspect = W / H; camera.updateProjectionMatrix();
  draw();
}).observe(stage);

load();
