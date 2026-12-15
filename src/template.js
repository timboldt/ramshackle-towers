import * as THREE from 'three';
import {V,Y} from './geometry.js';

/* Hidden-line template: depth pass for visibility, shadow-mapped pass for shadow zones,
   then every crease/silhouette/annotation line is sampled in screen space and split
   into visible/hidden runs. Output is SVG path data grouped by layer. */
const depthMat=new THREE.ShaderMaterial({side:THREE.DoubleSide,vertexShader:'varying float vz;void main(){vec4 mv=modelViewMatrix*vec4(position,1.0);vz=-mv.z;gl_Position=projectionMatrix*mv;}',fragmentShader:'varying float vz;void main(){gl_FragColor=vec4(vz,0.0,0.0,1.0);}'});
const shadeMat=new THREE.MeshLambertMaterial({color:0xffffff});
let rtD=null,rtS=null;
function ensureRT(W,H){if(!rtD||rtD.width!==W||rtD.height!==H){rtD?.dispose();rtS?.dispose();rtD=new THREE.WebGLRenderTarget(W,H,{type:THREE.FloatType});rtS=new THREE.WebGLRenderTarget(W,H)}}
const f1=n=>n.toFixed(1);

export function renderTemplate(ctx){
  const {renderer,scene,camera,hemi,sun,paper,S,W,H,ink}=ctx;
  camera.updateMatrixWorld();ensureRT(W,H);
  // depth pass
  const dbuf=new Float32Array(W*H*4);
  scene.background=null;renderer.setClearColor(0,0);scene.overrideMaterial=depthMat;
  renderer.setRenderTarget(rtD);renderer.clear();renderer.render(scene,camera);renderer.readRenderTargetPixels(rtD,0,0,W,H,dbuf);
  // shadow pass
  const sbuf=new Uint8Array(W*H*4);const hi=hemi.intensity,si=sun.intensity;hemi.intensity=0;sun.intensity=3;
  scene.background=new THREE.Color(0xffffff);scene.overrideMaterial=shadeMat;
  renderer.setRenderTarget(rtS);renderer.clear();renderer.render(scene,camera);renderer.readRenderTargetPixels(rtS,0,0,W,H,sbuf);
  hemi.intensity=hi;sun.intensity=si;scene.overrideMaterial=null;scene.background=paper;renderer.setRenderTarget(null);

  const vm=camera.matrixWorldInverse,pm=camera.projectionMatrix,tmp=new THREE.Vector3();
  const proj=p=>{tmp.copy(p).applyMatrix4(vm);const vz=-tmp.z;tmp.applyMatrix4(pm);return[(tmp.x+1)/2*W,(1-tmp.y)/2*H,vz]};
  const vis=(x,y,vz)=>{const ix=Math.round(x),iy=Math.round(y);if(ix<0||iy<0||ix>=W||iy>=H)return true;let m=0;
    for(let dy=-1;dy<=1;dy++)for(let dx=-1;dx<=1;dx++){const xx=ix+dx,yy=iy+dy;if(xx<0||yy<0||xx>=W||yy>=H){m=Infinity;continue}const d=dbuf[((H-1-yy)*W+xx)*4];if(d===0){m=Infinity;break}if(d>m)m=d}
    return vz<=m+.05+vz*2e-4};
  const out={visible:[],hidden:[],contour:[],detail:[]};
  const seg=(a,b,cat)=>{const pa=proj(a),pb=proj(b);if(pa[2]<=0||pb[2]<=0)return;const len=Math.hypot(pb[0]-pa[0],pb[1]-pa[1]);if(len<.3)return;
    const n=Math.max(1,Math.ceil(len/2.5));let prev=pa,pv=vis(pa[0],pa[1],pa[2]),start=[pa[0],pa[1]];const tv=new THREE.Vector3();
    const emit=(s,e,v)=>{const tgt=v?(cat==='edge'?out.visible:out[cat]):(cat==='edge'?out.hidden:null);if(tgt&&Math.hypot(e[0]-s[0],e[1]-s[1])>.4)tgt.push(`M${f1(s[0])} ${f1(s[1])}L${f1(e[0])} ${f1(e[1])}`)};
    for(let k=1;k<=n;k++){const q=k===n?pb:proj(tv.copy(a).lerp(b,k/n));const qv=vis(q[0],q[1],q[2]);
      if(qv!==pv){const mid=[(prev[0]+q[0])/2,(prev[1]+q[1])/2];emit(start,mid,pv);start=mid;pv=qv}prev=q}
    emit(start,[pb[0],pb[1]],pv)};
  const cp=camera.position,dv=new THREE.Vector3();
  for(const pc of S.pieces){const e=pc.edges;for(const [a,b] of e.crease)seg(a,b,'edge');
    for(const s of e.smooth){dv.subVectors(cp,s.a);if((s.ns[0].dot(dv)>0)!==(s.ns[1].dot(dv)>0))seg(s.a,s.b,'edge')}}
  for(const L of S.lines)for(let i=0;i+1<L.pts.length;i++)seg(L.pts[i],L.pts[i+1],L.cat);

  // shadow zones: marching squares on a 2px grid
  const c=2,gw=Math.floor(W/c),gh=Math.floor(H/c),m=new Uint8Array(gw*gh);
  for(let y=0;y<gh;y++)for(let x=0;x<gw;x++){const px=x*c,py=y*c,i=((H-1-py)*W+px)*4;m[y*gw+x]=sbuf[i]<10&&dbuf[i]>0?1:0}
  const loops=marching(m,gw,gh).map(l=>rdp(l,.9)).filter(l=>Math.abs(area(l))*c*c>60);
  const shadowD=loops.map(l=>'M'+l.map(p=>f1(p[0]*c)+' '+f1(p[1]*c)).join('L')+'Z').join('');

  const gd=guides(proj,ctx);
  const html=
   `<g data-layer="shadow"><path d="${shadowD}" fill="${ink}" fill-opacity="0.13" fill-rule="evenodd" stroke="${ink}" stroke-width="0.8" stroke-dasharray="1.5 2.5"/></g>`+
   `<g data-layer="hidden"><path d="${out.hidden.join('')}" fill="none" stroke="${ink}" stroke-width="0.7" stroke-dasharray="4 3" stroke-opacity="0.75"/></g>`+
   `<g data-layer="contour"><path d="${out.contour.join('')}" fill="none" stroke="${ink}" stroke-width="0.6" stroke-opacity="0.8"/></g>`+
   `<g data-layer="detail"><path d="${out.detail.join('')}" fill="none" stroke="${ink}" stroke-width="0.9"/></g>`+
   `<g data-layer="visible"><path d="${out.visible.join('')}" fill="none" stroke="${ink}" stroke-width="1.3" stroke-linecap="round"/></g>`+
   `<g data-layer="guide" font-family="Inter,sans-serif" font-size="11" fill="${ink}" stroke="${ink}">${gd}</g>`;
  return {viewBox:`0 0 ${W} ${H}`,html};
}
function marching(m,W,H){
  const segs=[];
  for(let y=0;y<H-1;y++)for(let x=0;x<W-1;x++){
    const a=m[y*W+x],b=m[y*W+x+1],cc=m[(y+1)*W+x+1],d=m[(y+1)*W+x],idx=a*8+b*4+cc*2+d;if(idx===0||idx===15)continue;
    const T=[x+.5,y],Rt=[x+1,y+.5],B=[x+.5,y+1],L=[x,y+.5];
    switch(idx){case 1:case 14:segs.push([L,B]);break;case 2:case 13:segs.push([B,Rt]);break;case 3:case 12:segs.push([L,Rt]);break;case 4:case 11:segs.push([T,Rt]);break;
      case 5:segs.push([L,T],[B,Rt]);break;case 6:case 9:segs.push([T,B]);break;case 7:case 8:segs.push([L,T]);break;case 10:segs.push([T,Rt],[L,B]);break}}
  const key=p=>p[0]+','+p[1],adj=new Map();
  const add=(p,q)=>{const k=key(p);if(!adj.has(k))adj.set(k,{p,n:[]});adj.get(k).n.push(q)};
  for(const [p,q] of segs){add(p,q);add(q,p)}
  const used=new Set(),loops=[];
  for(const [k0,n0] of adj){if(used.has(k0))continue;const loop=[];let cur=n0,ck=k0;
    while(cur&&!used.has(ck)){used.add(ck);loop.push(cur.p);let nx=null;for(const q of cur.n)if(!used.has(key(q))){nx=q;break}if(!nx)break;ck=key(nx);cur=adj.get(ck)}
    if(loop.length>3)loops.push(loop)}
  return loops
}
function rdp(pts,eps){if(pts.length<4)return pts;const keep=new Uint8Array(pts.length);keep[0]=keep[pts.length-1]=1;const st=[[0,pts.length-1]];
  while(st.length){const [i,j]=st.pop();const [ax,ay]=pts[i],[bx,by]=pts[j];const dx=bx-ax,dy=by-ay,L=Math.hypot(dx,dy)||1e-9;let mi=-1,md=eps;
    for(let k=i+1;k<j;k++){const d=Math.abs((pts[k][0]-ax)*dy-(pts[k][1]-ay)*dx)/L;if(d>md){md=d;mi=k}}if(mi>0){keep[mi]=1;st.push([i,mi],[mi,j])}}
  return pts.filter((_,k)=>keep[k])}
function area(l){let s=0;for(let i=0;i<l.length;i++){const a=l[i],b=l[(i+1)%l.length];s+=a[0]*b[1]-b[0]*a[1]}return s/2}
function guides(proj,{camera,S,W,H}){
  let g='';const f=new THREE.Vector3();camera.getWorldDirection(f);const cp=camera.position;
  const fh=V(f.x,0,f.z);
  if(fh.lengthSq()>1e-6){fh.normalize();
    const p1=proj(cp.clone().addScaledVector(fh.clone().applyAxisAngle(Y,.3),1e5)),p2=proj(cp.clone().addScaledVector(fh.clone().applyAxisAngle(Y,-.3),1e5));
    const sl=(p2[1]-p1[1])/((p2[0]-p1[0])||1e-9),y0=p1[1]-sl*p1[0],yW=y0+sl*W;
    if((y0>=0&&y0<=H)||(yW>=0&&yW<=H)){g+=`<line x1="0" y1="${f1(y0)}" x2="${W}" y2="${f1(yW)}" stroke-width="0.8" stroke-dasharray="10 4 2 4"/><text x="10" y="${f1(y0-6)}" stroke="none">horizon · eye level</text>`}
    else g+=`<text x="10" y="${y0<0?18:H-28}" stroke="none">${y0<0?'eye level is above the page':'eye level is below the page'}</text>`;
  }
  const yaw=S.rootYaw,axes=[['x',V(Math.cos(yaw),0,-Math.sin(yaw))],['z',V(Math.sin(yaw),0,Math.cos(yaw))],['vertical',V(0,1,0)]];
  for(const [nm,ax] of axes){const d=ax.dot(f);if(Math.abs(d)<.02)continue;const P2=proj(cp.clone().addScaledVector(ax,Math.sign(d)*1e6));
    const x=P2[0],y=P2[1];
    if(x>=0&&x<=W&&y>=0&&y<=H){g+=`<path d="M${f1(x-7)} ${f1(y)}h14M${f1(x)} ${f1(y-7)}v14" stroke-width="1.2"/><circle cx="${f1(x)}" cy="${f1(y)}" r="4" fill="none"/><text x="${f1(x+8)}" y="${f1(y-8)}" stroke="none">VP ${nm}</text>`}
    else{const cx=W/2,cy=H/2,dx=x-cx,dy=y-cy,s=Math.min((W/2-18)/Math.abs(dx||1e-9),(H/2-18)/Math.abs(dy||1e-9)),ex=cx+dx*s,ey=cy+dy*s,an=Math.atan2(dy,dx),dist=Math.hypot(dx,dy)/Math.max(W,H);
      if(dist>40)continue;
      g+=`<g transform="translate(${f1(ex)} ${f1(ey)}) rotate(${f1(an*180/Math.PI)})"><path d="M-12 0h12m-5 -4l5 4l-5 4" fill="none" stroke-width="1.2"/></g><text x="${f1(ex-(dx>0?92:-14))}" y="${f1(ey+(dy>0?-8:16))}" stroke="none">VP ${nm} ${dist.toFixed(1)}× off page</text>`}
  }
  return g
}
