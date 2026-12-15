import * as THREE from 'three';
import {V,Y,MAT,mulberry,trisFromGeom,geomFromTris,orient,quad,beamTris,faceMap,makeBox,makeTower,bodyOBB,computeEdges} from './geometry.js';

/* ---------- the stacking grammar ---------- */
export function build(par){
  const R=mulberry(par.seed),rr=(a,b)=>a+(b-a)*R();
  const S={group:new THREE.Group(),pieces:[],lines:[],solids:[],mods:[],stats:{collide:0,noSupport:0,tooLong:0,skipped:0,tries:0}};
  const addPiece=(pc,solid)=>{const mesh=new THREE.Mesh(geomFromTris(pc.tris),pc.mat);mesh.castShadow=mesh.receiveShadow=true;pc.mesh=mesh;S.group.add(mesh);S.pieces.push(pc);if(solid)S.solids.push(mesh);return pc};
  const removePiece=pc=>{S.group.remove(pc.mesh);pc.mesh.geometry.dispose();S.pieces.splice(S.pieces.indexOf(pc),1);const i=S.solids.indexOf(pc.mesh);if(i>=0)S.solids.splice(i,1)};

  // rock
  const H=rr(3.2,4.6),N=18,Lh=[0,H*rr(.3,.4),H*rr(.65,.8),H],Lf=[1.32,1.18,1.0,.84],base=4.3;
  const rad=[...Array(N)].map(()=>rr(.82,1.15)),ang=[...Array(N)].map((_,i)=>(i+rr(-.3,.3))/N*Math.PI*2);
  const rings=Lh.map((y,l)=>{const ox=l?rr(-.3,.3):0,oz=l?rr(-.3,.3):0;return ang.map((a,i)=>{const f=base*Lf[l]*rad[i]*rr(.9,1.1);return V(Math.cos(a)*f+ox,y+(l>0&&l<3?rr(-.3,.3):0),Math.sin(a)*f+oz)})});
  const rt=[];
  for(let l=0;l<3;l++)for(let i=0;i<N;i++){const j=(i+1)%N,a=rings[l][i],b=rings[l][j],c=rings[l+1][j],d=rings[l+1][i];quad(rt,a,b,c,d,V(0,(a.y+c.y)/2,0))}
  const ctop=V(0,H,0),cbot=V(0,0,0);rings[3].forEach(p=>{ctop.x+=p.x/N;ctop.z+=p.z/N});
  for(let i=0;i<N;i++){const j=(i+1)%N;rt.push(orient([ctop,rings[3][i],rings[3][j]],V(ctop.x,H-1,ctop.z)),orient([cbot,rings[0][j],rings[0][i]],V(0,1,0)))}
  const rock=addPiece({tris:rt,mat:MAT.rock,kind:'rock'},true);rock.mesh.userData.mod=null;
  for(let y=.45;y<H-.25;y+=.55){const pts=[];for(let i=0;i<=N;i++){const k=i%N;let l=0;while(l<2&&rings[l+1][k].y<y)l++;const a=rings[l][k],b=rings[l+1][k],t=Math.min(1,Math.max(0,(y-a.y)/(b.y-a.y)));const p=a.clone().lerp(b,t);p.x*=1.015;p.z*=1.015;pts.push(p)}S.lines.push({cat:'contour',pts})}

  const ray=new THREE.Raycaster();ray.firstHitOnly=true;
  function tryPlace(cand,parent,mode,meta,maxSt=par.stilt){
    const box=cand.obb;
    for(const m of S.mods){if(m===parent)continue;if(m.box.intersectsOBB(box)){S.stats.collide++;return false}}
    const targets=S.solids.filter(o=>!(mode==='terrace'&&parent&&parent.roof&&o===parent.roof.mesh));
    const stilts=[],landed=new Set();
    for(const c of cand.corners){
      ray.set(c.clone().add(V(0,.05,0)),V(0,-1,0));ray.far=maxSt+.3;
      let hit=ray.intersectObjects(targets,false)[0];
      if(hit&&hit.distance-.05<.15)continue;
      if((!hit||hit.distance-.05>maxSt)&&parent){
        const pc=V(0,0,0).applyMatrix4(parent.M),inH=V(pc.x-c.x,0,pc.z-c.z);
        if(inH.lengthSq()>1e-4){inH.normalize();ray.set(c.clone(),inH.add(V(0,-1.2,0)).normalize());ray.far=maxSt*1.2;hit=ray.intersectObjects(targets,false)[0];if(hit&&hit.distance<.1)hit=null}
      }
      if(!hit){S.stats.noSupport++;return false}
      const dist=hit.distance-.05;
      if(dist>maxSt*1.2){S.stats.tooLong++;return false}
      stilts.push([c,hit.point.clone()]);const hm=hit.object.userData.mod;if(hm&&hit.object.userData.kind==='roof')landed.add(hm);
    }
    // commit
    if(mode==='terrace'&&parent&&parent.roof){removePiece(parent.roof);parent.roof=null;parent.box=bodyOBB(parent.box)}
    const mod={...meta,kids:0,roofLanded:false,box,par:parent};
    cand.pieces.forEach((pc,i)=>{addPiece(pc,true);pc.mesh.userData.mod=mod;pc.mesh.userData.kind=pc.kind});
    mod.body=cand.pieces[0];mod.roof=cand.pieces[cand.roofIdx];
    S.lines.push(...cand.lines);
    const tops=[];
    for(const [a,b] of stilts){addPiece({tris:beamTris(b,a,.13),mat:MAT.timber,kind:'stilt'},false);tops.push([a,b])}
    for(let i=0;i+1<tops.length;i++){if(R()<.55){const [a1]=tops[i],[a2,b2]=tops[i+1];if(a1.distanceTo(a2)<4){const low=a2.clone().lerp(b2,.55);addPiece({tris:beamTris(low,a1,.09),mat:MAT.timber,kind:'stilt'},false)}}}
    landed.forEach(m=>m.roofLanded=true);
    if(parent)parent.kids++;
    S.mods.push(mod);return true;
  }
  // root
  {const sp={w:rr(4,5),d:rr(3.3,4.1),floors:2,floorH:rr(1.4,1.6),mat:MAT.stone};const yaw=rr(-.4,.4);
   const M=new THREE.Matrix4().compose(V(rr(-.4,.4),H,rr(-.4,.4)),new THREE.Quaternion().setFromEuler(new THREE.Euler(0,yaw,0)),V(1,1,1));
   const c=makeBox(sp,M,R);tryPlace(c,null,'top',{type:'box',w:sp.w,d:sp.d,h:c.h,rh:c.rh,M,yaw,level:0,topFails:0},50)}
  let tries=0;
  while(S.mods.length<par.count&&tries<par.count*150){
    tries++;
    const hosts=S.mods.filter(m=>m.type==='box'&&m.kids<5);if(!hosts.length)break;
    const ws=hosts.map(m=>Math.pow(1+m.level,.7)/(1+m.kids*.8));let pick=R()*ws.reduce((a,b)=>a+b),pi=0;while(pick>ws[pi]){pick-=ws[pi];pi++}
    const parent=hosts[Math.min(pi,hosts.length-1)],level=parent.level+1;
    const isT=R()<par.towers*(level>=2?1:.4);
    const s=Math.max(.65,1-.05*level);
    const sp=isT?{r:rr(.65,1.05),h:rr(2.2,4.2)}:{w:rr(2.0,3.4)*s,d:rr(1.8,3.0)*s,floors:R()<.5?1:2,floorH:rr(1.3,1.6),mat:level<2&&R()<.5?MAT.stone:MAT.plank};
    const cw=isT?sp.r:sp.w/2,cd=isT?sp.r:sp.d/2;
    const side=parent.topFails>6||R()<.55;
    let mode,lp,swap=false;
    if(side){
      mode='side';const NS=[V(0,0,1),V(0,0,-1),V(1,0,0),V(-1,0,0)],pp=V(0,0,0).applyMatrix4(parent.M);const rad=V(pp.x,0,pp.z);const rl=rad.length();
      const fw=NS.map(nn=>{const wn=nn.clone().transformDirection(parent.M);return rl<.5?1:Math.max(.04,wn.dot(rad)/rl+.35)});let fp=R()*fw.reduce((a,b)=>a+b),f=0;while(f<3&&fp>fw[f]){fp-=fw[f];f++}
      const n=NS[f],t=V(n.z,0,-n.x);
      const half=f<2?parent.w/2:parent.d/2,off=f<2?parent.d/2:parent.w/2,cn=f<2?cd:cw;
      const y=rr(.3,Math.max(.4,parent.h-.5));
      lp=n.clone().multiplyScalar(off+cn+.03).addScaledVector(t,rr(-half,half)*.9).setY(y);
    }else{
      const mx=Math.max(0,parent.w/2-cw)+par.overhang*cw*1.5,mz=Math.max(0,parent.d/2-cd)+par.overhang*cd*1.5;
      const ox=rr(-mx,mx),oz=rr(-mz,mz),covers=Math.abs(ox)<cw*.7&&Math.abs(oz)<cd*.7;
      if(!parent.roof)mode='top';else if(!parent.roofLanded&&(covers||isT||R()<.75))mode='terrace';else if(isT){S.stats.skipped++;continue}else mode='stilts';
      lp=V(ox,parent.h+(mode==='stilts'?parent.rh+rr(.25,.7):0),oz);swap=R()<.15;
    }
    const pos=lp.applyMatrix4(parent.M);
    const yaw=parent.yaw+rr(-1,1)*.35*par.wobble*(side?.4:1)+(swap?Math.PI/2:0);
    const M=new THREE.Matrix4().compose(pos,new THREE.Quaternion().setFromEuler(new THREE.Euler(rr(-1,1)*.05*par.wobble,yaw,rr(-1,1)*.05*par.wobble,'YXZ')),V(1,1,1));
    const cand=isT?makeTower(sp,M,R):makeBox(sp,M,R);
    const ok=tryPlace(cand,parent,mode,isT?{type:'tower',w:sp.r*2,d:sp.r*2,h:cand.h,rh:cand.rh,M,yaw,level}:{type:'box',w:sp.w,d:sp.d,h:cand.h,rh:cand.rh,M,yaw,level,topFails:0});
    if(!ok&&!side)parent.topFails=(parent.topFails||0)+1;
  }
  // decorations: chimneys and balconies
  for(const m of S.mods){
    if(m.type!=='box')continue;
    if(m.roof&&R()<.45){const cx=rr(-.25,.25)*m.w,cz=rr(-.2,.2)*m.d;const ch=m.rh+.75;const M2=m.M.clone().multiply(new THREE.Matrix4().makeTranslation(cx,m.h+.05,cz));addPiece({tris:trisFromGeom(new THREE.BoxGeometry(.42,ch,.42).translate(0,ch/2,0),M2),mat:MAT.stone,kind:'chimney'},false)}
    if(m.level>=1&&R()<.35){
      const f=R()*4|0,half=f<2?m.w/2:m.d/2,off=f<2?m.d/2:m.w/2,fm=faceMap(f,0),bw=Math.min(1.4,half*1.4),u=rr(-half+bw/2,half-bw/2),y=Math.min(m.h-.2,1.45);
      const loc=[fm(u-bw/2,y),fm(u+bw/2,y)];const n=fm(0,0).sub(faceMap(f,1)(0,0)).multiplyScalar(-1);// outward unit
      const ctr=fm(u,y).addScaledVector(n,off+.32);
      const g=new THREE.BoxGeometry(f<2?bw:.64,.1,f<2?.64:bw).translate(ctr.x,ctr.y-.05,ctr.z);
      addPiece({tris:trisFromGeom(g,m.M),mat:MAT.plank,kind:'balcony'},false);
      const outer=[fm(u-bw/2,y).addScaledVector(n,off+.62),fm(u+bw/2,y).addScaledVector(n,off+.62)];
      for(const o of outer){const wallPt=o.clone().addScaledVector(n,-.62).add(V(0,-.6,0));addPiece({tris:beamTris(wallPt.applyMatrix4(m.M),o.clone().add(V(0,-.1,0)).applyMatrix4(m.M),.08),mat:MAT.timber,kind:'stilt'},false)}
      const rail=[loc[0].clone().addScaledVector(n,off),outer[0],outer[1],loc[1].clone().addScaledVector(n,off)].map(p=>p.clone().add(V(0,.75,0)).applyMatrix4(m.M));
      S.lines.push({cat:'detail',pts:rail});
      for(const p of [outer[0],outer[1]])S.lines.push({cat:'detail',pts:[p.clone().applyMatrix4(m.M),p.clone().add(V(0,.75,0)).applyMatrix4(m.M)]});
    }
  }
  // door on the root
  {const m=S.mods[0];if(m){const fm=faceMap(0,m.d/2+.012),dw=.7,dh=1.15;S.lines.push({cat:'detail',pts:[fm(-dw/2,0),fm(-dw/2,dh),fm(0,dh+.3),fm(dw/2,dh),fm(dw/2,0)].map(p=>p.applyMatrix4(m.M))})}}
  for(const pc of S.pieces)pc.edges=computeEdges(pc.tris);
  const bb=new THREE.Box3().setFromObject(S.group);S.sphere=bb.getBoundingSphere(new THREE.Sphere());S.rootYaw=S.mods[0]?S.mods[0].yaw:0;S.nmods=S.mods.length;S.stats.tries=tries;
  return S;
}