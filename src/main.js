import * as THREE from 'three';
import {OrbitControls} from 'three/addons/controls/OrbitControls.js';
import {V,Y} from './geometry.js';
import {build} from './grammar.js';
import {renderTemplate} from './template.js';

const $=id=>document.getElementById(id);
const P={seed:4217,count:16,overhang:0.6,towers:0.2,wobble:0.5,stilt:3.2,fov:30,az:-40,ink:'#6fc3ea',mode:'overlay'};
const LAYERS=[['visible','Visible edges',true],['hidden','Hidden edges (draw through)',true],['contour','Cross-contours',true],['detail','Windows, doors, rails',true],['shadow','Light and shadow zones',true],['guide','Horizon and vanishing points',true]];
const lay={};LAYERS.forEach(([k,,on])=>lay[k]=on);

/* ---------- renderer / scene ---------- */
const stage=$('stage'),canvas=$('gl'),svg=$('tpl'),status=$('status');
const renderer=new THREE.WebGLRenderer({canvas,antialias:true});
renderer.shadowMap.enabled=true;renderer.shadowMap.type=THREE.PCFSoftShadowMap;
const scene=new THREE.Scene();const paper=new THREE.Color(0xf3f1ec);scene.background=paper;
const hemi=new THREE.HemisphereLight(0xffffff,0x8d8476,1.4);scene.add(hemi);
const sun=new THREE.DirectionalLight(0xffffff,2.2);sun.castShadow=true;sun.shadow.mapSize.set(2048,2048);sun.shadow.bias=-.0004;sun.shadow.normalBias=.04;scene.add(sun,sun.target);
const camera=new THREE.PerspectiveCamera(P.fov,1,.1,5000);
const controls=new OrbitControls(camera,canvas);
let S=null,W=1,H=1;

function placeLight(){
  if(!S)return;const c=S.sphere.center,r=S.sphere.radius;
  const toCam=camera.position.clone().sub(c);toCam.y=0;if(toCam.lengthSq()<1e-6)toCam.set(0,0,1);toCam.normalize();
  const hz=toCam.applyAxisAngle(Y,P.az*Math.PI/180),el=50*Math.PI/180;
  const dir=hz.multiplyScalar(Math.cos(el)).add(V(0,Math.sin(el),0));
  sun.position.copy(c).addScaledVector(dir,r*3);sun.target.position.copy(c);
  const sc=sun.shadow.camera;sc.left=sc.bottom=-r*1.15;sc.right=sc.top=r*1.15;sc.near=.1;sc.far=r*6;sc.updateProjectionMatrix();
}
function frame(dirOverride){
  const c=S.sphere.center,r=S.sphere.radius;
  const dir=dirOverride||camera.position.clone().sub(controls.target).normalize();
  const vf=P.fov*Math.PI/180,hf=2*Math.atan(Math.tan(vf/2)*camera.aspect);
  const dist=r*1.06/Math.sin(Math.min(vf,hf)/2);
  camera.fov=P.fov;camera.position.copy(c).addScaledVector(dir,dist);camera.near=Math.max(.1,dist-r*3);camera.far=dist+r*4;camera.updateProjectionMatrix();
  controls.target.copy(c);controls.update();
}
let rq=false;
function draw(){if(rq)return;rq=true;requestAnimationFrame(()=>{rq=false;placeLight();renderer.render(scene,camera)})}
controls.addEventListener('change',()=>{const d=camera.position.distanceTo(controls.target),r=S?S.sphere.radius:10;camera.near=Math.max(.1,d-r*3);camera.far=d+r*4;camera.updateProjectionMatrix();draw()});
controls.addEventListener('start',()=>{if(P.mode!=='shaded'){svg.style.visibility='hidden';canvas.style.visibility='visible'}});
controls.addEventListener('end',()=>scheduleTemplate(10));

function regenerate(keepView){
  if(S){scene.remove(S.group);S.group.traverse(o=>o.geometry&&o.geometry.dispose())}
  const t0=performance.now();S=build(P);scene.add(S.group);
  frame(keepView?null:V(.62,.34,1).normalize());
  status.textContent=`seed ${P.seed} · ${S.nmods} modules · ${(performance.now()-t0).toFixed(0)} ms`;
  draw();scheduleTemplate(30);
}

/* ---------- template ---------- */
let tT=0;function scheduleTemplate(ms){clearTimeout(tT);tT=setTimeout(()=>{try{makeTemplate()}catch(e){console.error(e);status.textContent='Template failed: '+e.message}applyMode()},ms)}
function makeTemplate(){
  if(!S)return;placeLight();
  const r=renderTemplate({renderer,scene,camera,hemi,sun,paper,S,W,H,ink:P.ink});
  draw();svg.setAttribute('viewBox',r.viewBox);svg.innerHTML=r.html;applyLayers();
}

/* ---------- UI ---------- */
const nums=['count','overhang','towers','wobble','stilt','fov','az'];
const fmt={count:v=>v,overhang:v=>(+v).toFixed(2),towers:v=>(+v).toFixed(2),wobble:v=>(+v).toFixed(2),stilt:v=>(+v).toFixed(1),fov:v=>v+'°',az:v=>(v>0?'+':'')+v+'°'};
for(const k of nums){const el=$(k);el.value=P[k];$('o-'+k).textContent=fmt[k](P[k]);
  el.addEventListener('input',()=>{P[k]=+el.value;$('o-'+k).textContent=fmt[k](el.value);
    if(k==='fov'){frame();draw();scheduleTemplate(120)}else if(k==='az'){draw();scheduleTemplate(120)}else{clearTimeout(regenT);regenT=setTimeout(()=>regenerate(true),60)}})}
let regenT=0;
$('seed').value=P.seed;
$('seed').addEventListener('change',()=>{P.seed=(+$('seed').value)|0;regenerate(true)});
$('reroll').addEventListener('click',()=>{P.seed=(Math.random()*1e6)|0;$('seed').value=P.seed;regenerate(true)});
$('layers').innerHTML=LAYERS.map(([k,t])=>`<label class="chk"><input type="checkbox" id="L-${k}" ${lay[k]?'checked':''}><span>${t}</span></label>`).join('');
LAYERS.forEach(([k])=>$('L-'+k).addEventListener('change',e=>{lay[k]=e.target.checked;applyLayers()}));
function applyLayers(){svg.querySelectorAll('g[data-layer]').forEach(g=>g.style.display=lay[g.dataset.layer]?'':'none')}
$('ink').addEventListener('change',e=>{P.ink=e.target.value;scheduleTemplate(10)});
document.querySelectorAll('[data-mode]').forEach(b=>b.addEventListener('click',()=>{P.mode=b.dataset.mode;applyMode()}));
function applyMode(){document.querySelectorAll('[data-mode]').forEach(b=>b.classList.toggle('on',b.dataset.mode===P.mode));
  canvas.style.visibility=P.mode==='template'?'hidden':'visible';canvas.style.opacity=P.mode==='overlay'?'.45':'1';svg.style.visibility=P.mode==='shaded'?'hidden':'visible'}

function exportSVG(){const c=svg.cloneNode(true);c.querySelectorAll('g[data-layer]').forEach(g=>{if(!lay[g.dataset.layer])g.remove();g.removeAttribute('style')});
  c.setAttribute('width',W);c.setAttribute('height',H);c.removeAttribute('id');c.insertAdjacentHTML('afterbegin',`<rect width="${W}" height="${H}" fill="#fff"/>`);
  return '<?xml version="1.0" encoding="UTF-8"?>\n'+new XMLSerializer().serializeToString(c)}
const msg=$('msg');
$('copy').addEventListener('click',async()=>{try{await navigator.clipboard.writeText(exportSVG());msg.textContent='SVG copied. Paste it into a file ending in .svg, or straight into Inkscape.'}catch(e){msg.textContent='Copy was blocked by the browser.'}});
let dlNS=null;
// Inside a claude.ai artifact, saving goes through its downloads capability; when served locally, a plain <a download> works.
if(window.claude&&window.claude.use){window.claude.use('downloads').then(d=>{dlNS=d;if(!d)$('dl').hidden=true}).catch(()=>{$('dl').hidden=true})}
$('dl').addEventListener('click',async()=>{if(!dlNS){const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([exportSVG()],{type:'image/svg+xml'}));a.download=`tower-${P.seed}.svg`;a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000);return}try{await dlNS.save({filename:`tower-${P.seed}.svg`,data:new Blob([exportSVG()],{type:'image/svg+xml'})});msg.textContent='Saved.'}catch(e){msg.textContent='Save was declined or failed; Copy SVG still works.'}});

/* thumbnails */
const thumbs=$('thumbs');let tr=null;
$('thumbBtn').addEventListener('click',()=>{
  if(!tr){tr=new THREE.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});tr.setSize(180,220)}
  const base=(Math.random()*1e6)|0,sc=new THREE.Scene();sc.background=new THREE.Color(0xffffff);
  const flat=new THREE.MeshBasicMaterial({color:0x2a4c6b});sc.overrideMaterial=flat;
  const cam=new THREE.PerspectiveCamera(P.fov,180/220,.1,5000);const dir=camera.position.clone().sub(controls.target).normalize();
  let html='<div class="hd"><span>Pick a silhouette</span><button id="thClose">Close</button></div>';const seeds=[];
  for(let i=0;i<12;i++){const sd=base+i*7919;seeds.push(sd);const T=build({...P,seed:sd});sc.add(T.group);
    const r=T.sphere.radius,vf=P.fov*Math.PI/180,hf=2*Math.atan(Math.tan(vf/2)*cam.aspect),dist=r*1.05/Math.sin(Math.min(vf,hf)/2);
    cam.position.copy(T.sphere.center).addScaledVector(dir,dist);cam.near=Math.max(.1,dist-r*3);cam.far=dist+r*3;cam.lookAt(T.sphere.center);cam.updateProjectionMatrix();
    tr.render(sc,cam);html+=`<figure tabindex="0" data-seed="${sd}"><img alt="Silhouette for seed ${sd}" src="${tr.domElement.toDataURL()}"><figcaption>seed ${sd}</figcaption></figure>`;
    sc.remove(T.group);T.group.traverse(o=>o.geometry&&o.geometry.dispose())}
  thumbs.innerHTML=html;thumbs.hidden=false;$('thClose').onclick=()=>thumbs.hidden=true;
  thumbs.querySelectorAll('figure').forEach(fg=>{const go=()=>{P.seed=+fg.dataset.seed;$('seed').value=P.seed;thumbs.hidden=true;regenerate(true)};fg.onclick=go;fg.onkeydown=e=>{if(e.key==='Enter')go()}});
});

const ro=new ResizeObserver(()=>{const r=stage.getBoundingClientRect();W=Math.max(2,Math.floor(r.width));H=Math.max(2,Math.floor(r.height));
  renderer.setPixelRatio(Math.min(devicePixelRatio,2));renderer.setSize(W,H,false);camera.aspect=W/H;camera.updateProjectionMatrix();if(S){frame();draw();scheduleTemplate(150)}});
ro.observe(stage);
{const r=stage.getBoundingClientRect();W=Math.max(2,Math.floor(r.width));H=Math.max(2,Math.floor(r.height));renderer.setPixelRatio(Math.min(devicePixelRatio,2));renderer.setSize(W,H,false);camera.aspect=W/H}
applyMode();regenerate(false);
window.__dbg={get S(){return S},P,makeTemplate,camera};
