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

let group = null, sphere = null;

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

async function load() {
  const t0 = performance.now();
  const res = await fetch('/api/model');
  if (!res.ok) { status.textContent = 'Model request failed: ' + res.status; return; }
  const m = await res.json();
  if (group) { scene.remove(group); group.traverse(o => o.geometry?.dispose()); }
  group = new THREE.Group();
  for (const mesh of m.meshes) {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(mesh.positions, 3));
    g.computeVertexNormals();
    group.add(new THREE.Mesh(g, new THREE.MeshLambertMaterial({color: MAT_COLOR[mesh.mat]})));
  }
  const lineMat = new THREE.LineBasicMaterial({color: 0x2a6f99});
  for (const l of m.lines) {
    group.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(l.pts.map(p => new THREE.Vector3(...p))), lineMat));
  }
  scene.add(group);
  sphere = m.sphere;
  frame(new THREE.Vector3(0.62, 0.34, 1).normalize());
  status.textContent = `${(performance.now() - t0).toFixed(0)} ms`;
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
