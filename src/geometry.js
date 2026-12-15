import * as THREE from 'three';
import {OBB} from 'three/addons/math/OBB.js';

export const V=(x,y,z)=>new THREE.Vector3(x,y,z);
export const Y=V(0,1,0);

/* ---------- RNG ---------- */
export function mulberry(s){let a=s>>>0;return()=>{a=a+0x6D2B79F5|0;let t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296}}

/* ---------- geometry helpers ---------- */
export const MAT={stone:new THREE.MeshLambertMaterial({color:0xd9d1c3}),plank:new THREE.MeshLambertMaterial({color:0xb48a5e}),roof:new THREE.MeshLambertMaterial({color:0xc76b43}),rock:new THREE.MeshLambertMaterial({color:0x9d968b}),timber:new THREE.MeshLambertMaterial({color:0x6e4d31})};
export function trisFromGeom(g,M){const n=g.index?g.toNonIndexed():g;const p=n.attributes.position;const out=[];for(let i=0;i<p.count;i+=3){out.push([0,1,2].map(k=>V(p.getX(i+k),p.getY(i+k),p.getZ(i+k)).applyMatrix4(M)))}g.dispose();if(n!==g)n.dispose();return out}
export function geomFromTris(tris){const a=new Float32Array(tris.length*9);let i=0;for(const t of tris)for(const p of t){a[i++]=p.x;a[i++]=p.y;a[i++]=p.z}const g=new THREE.BufferGeometry();g.setAttribute('position',new THREE.BufferAttribute(a,3));g.computeVertexNormals();return g}
export function triN(t){return new THREE.Vector3().subVectors(t[1],t[0]).cross(new THREE.Vector3().subVectors(t[2],t[0]))}
export function orient(t,ref){const c=V(0,0,0).add(t[0]).add(t[1]).add(t[2]).multiplyScalar(1/3);return triN(t).dot(c.sub(ref))<0?[t[0],t[2],t[1]]:t}
export function quad(out,a,b,c,d,ref){out.push(orient([a,b,c],ref),orient([a,c,d],ref))}
export function boxOf(pieces){const b=new THREE.Box3();for(const pc of pieces)for(const t of pc.tris)for(const p of t)b.expandByPoint(p);return b}
export function beamTris(p,q,t){const d=new THREE.Vector3().subVectors(q,p);const len=d.length();const g=new THREE.BoxGeometry(t,len,t).translate(0,len/2,0);const M=new THREE.Matrix4().compose(p,new THREE.Quaternion().setFromUnitVectors(Y,d.normalize()),V(1,1,1));return trisFromGeom(g,M)}
export function rectXZ(hx,hz,y){return[V(-hx,y,-hz),V(hx,y,-hz),V(hx,y,hz),V(-hx,y,hz),V(-hx,y,-hz)]}
export function ringPts(r,y,n=32){const a=[];for(let i=0;i<=n;i++){const t=i/n*Math.PI*2;a.push(V(Math.cos(t)*r,y,Math.sin(t)*r))}return a}

export function roofTris(w,d,h,pitch,hip,e){
  const swap=d>w,W=(swap?d:w)/2+e,D=(swap?w:d)/2+e,rh=pitch*D;
  const A=V(-W,h,-D),B=V(W,h,-D),C=V(W,h,D),E=V(-W,h,D);
  let x1=-W,x2=W;if(hip){x1=Math.min(-0.001,-W+D);x2=Math.max(0.001,W-D)}
  const R1=V(x1,h+rh,0),R2=V(x2,h+rh,0),ref=V(0,h+rh*0.3,0);const o=[];
  quad(o,E,C,R2,R1,ref);quad(o,A,R1,R2,B,ref);o.push(orient([A,E,R1],ref),orient([B,R2,C],ref));quad(o,A,B,C,E,ref);
  if(swap)for(const p of new Set(o.flat())){const x=p.x;p.x=p.z;p.z=-x}
  return{tris:o,rh}
}

/* face frames for window placement on a box (local) */
export function faceMap(face,off){return[(u,y)=>V(u,y,off),(u,y)=>V(-u,y,-off),(u,y)=>V(off,y,-u),(u,y)=>V(-off,y,u)][face]}

export function makeBox(sp,M,R){
  const rr=(a,b)=>a+(b-a)*R();
  const {w,d,floors,floorH,mat}=sp,h=floors*floorH;
  const pieces=[{tris:trisFromGeom(new THREE.BoxGeometry(w,h,d).translate(0,h/2,0),M),mat,kind:'body'}];
  const rf=roofTris(w,d,h,rr(.75,1.25),R()<.3,0.28);
  pieces.push({tris:rf.tris.map(t=>t.map(p=>p.clone().applyMatrix4(M))),mat:MAT.roof,kind:'roof'});
  const lines=[];
  for(let k=1;k<floors;k++)lines.push({cat:'contour',pts:rectXZ(w/2+.012,d/2+.012,k*floorH).map(p=>p.applyMatrix4(M))});
  const faces=[[w/2,d/2],[w/2,d/2],[d/2,w/2],[d/2,w/2]];
  faces.forEach(([half,off],f)=>{const fm=faceMap(f,off+.012);
    for(let k=0;k<floors;k++){const n=Math.max(1,Math.min(3,Math.floor(half*2/1.2)));
      for(let j=0;j<n;j++){if(R()<.25)continue;const cx=-half+(j+.5)*(2*half/n),ww=.36,wh=.52,y0=k*floorH+floorH*.36;
        lines.push({cat:'detail',pts:[fm(cx-ww/2,y0),fm(cx+ww/2,y0),fm(cx+ww/2,y0+wh),fm(cx-ww/2,y0+wh),fm(cx-ww/2,y0)].map(p=>p.applyMatrix4(M))});
        lines.push({cat:'detail',pts:[fm(cx,y0),fm(cx,y0+wh)].map(p=>p.applyMatrix4(M))});
      }}});
  const corners=[[1,1],[1,-1],[-1,-1],[-1,1]].map(([a,b])=>V(a*(w/2-.06),0,b*(d/2-.06)).applyMatrix4(M));
  return{pieces,lines,rh:rf.rh,h,corners,roofIdx:1,obb:mkOBB(M,w/2+.28,d/2+.28,h,rf.rh)}
}
export function mkOBB(M,hx,hz,h,rh){const ht=(h+rh)/2;const o=new OBB(V(0,ht,0).applyMatrix4(M),V(Math.max(.05,hx-.07),Math.max(.05,ht-.07),Math.max(.05,hz-.07)),new THREE.Matrix3().setFromMatrix4(M));o.bodyH=h;o.full=[hx,hz,h,rh,M];return o}
export function bodyOBB(o){const [hx,hz,h,,M]=o.full;return mkOBB(M,hx-.28,hz-.28,h,0)}
export function makeTower(sp,M,R){
  const {r,h}=sp;
  const pieces=[{tris:trisFromGeom(new THREE.CylinderGeometry(r,r,h,24,1).translate(0,h/2,0),M),mat:MAT.stone,kind:'body'},
    {tris:trisFromGeom(new THREE.ConeGeometry(r*1.3,r*2.2,24,1).translate(0,h+r*1.1,0),M),mat:MAT.roof,kind:'roof'}];
  const lines=[];
  for(let y=.7;y<h-.2;y+=.75)lines.push({cat:'contour',pts:ringPts(r+.012,y).map(p=>p.applyMatrix4(M))});
  lines.push({cat:'contour',pts:ringPts(r*1.3*.55+.01,h+r*2.2*.45,32).map(p=>p.applyMatrix4(M))});
  for(let y=.8;y<h-.6;y+=1.1){const n=1+(R()*2|0);for(let i=0;i<n;i++){const ph=R()*Math.PI*2,c=V(Math.cos(ph)*(r+.012),0,Math.sin(ph)*(r+.012)),t=V(-Math.sin(ph),0,Math.cos(ph)),ww=.17,wh=.5;
    const q=(u,v)=>c.clone().addScaledVector(t,u).setY(y+v).applyMatrix4(M);
    lines.push({cat:'detail',pts:[q(-ww,0),q(ww,0),q(ww,wh),q(0,wh+.18),q(-ww,wh),q(-ww,0)]})}}
  const corners=[];for(let i=0;i<6;i++){const a=i/6*Math.PI*2;corners.push(V(Math.cos(a)*r*.88,0,Math.sin(a)*r*.88).applyMatrix4(M))}
  return{pieces,lines,rh:r*2.2,h,corners,roofIdx:1,obb:mkOBB(M,r*1.3,r*1.3,h,r*2.2)}
}

export function computeEdges(tris){
  const map=new Map(),q=v=>Math.round(v.x*1e3)+','+Math.round(v.y*1e3)+','+Math.round(v.z*1e3);
  for(const t of tris){const n=triN(t);if(n.lengthSq()<1e-10)continue;n.normalize();
    for(let i=0;i<3;i++){const a=t[i],b=t[(i+1)%3],ka=q(a),kb=q(b);if(ka===kb)continue;const key=ka<kb?ka+'|'+kb:kb+'|'+ka;let e=map.get(key);if(!e){e={a,b,ns:[]};map.set(key,e)}e.ns.push(n)}}
  const crease=[],smooth=[],cT=Math.cos(25*Math.PI/180);
  for(const e of map.values()){if(e.ns.length!==2){crease.push([e.a,e.b]);continue}const d=e.ns[0].dot(e.ns[1]);if(d<cT)crease.push([e.a,e.b]);else if(d<.99999)smooth.push(e)}
  return{crease,smooth}
}
