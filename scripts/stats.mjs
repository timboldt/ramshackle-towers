// Headless check of the stacking grammar: no WebGL needed (raycasts run on CPU meshes).
// Usage: npm run stats -- [firstSeed] [count] [k=v ...]   e.g. npm run stats -- 1 20 overhang=1.2 towers=0.4
import {build} from '../src/grammar.js';

const args=process.argv.slice(2);
const first=+(args[0]??1),n=+(args[1]??10);
const par={seed:0,count:16,overhang:0.6,towers:0.2,wobble:0.5,stilt:3.2};
for(const a of args.slice(2)){const [k,v]=a.split('=');if(!(k in par))throw new Error('unknown param '+k);par[k]=+v}

let tot=0;
console.log('seed      mods  tries  collide  noSupport  tooLong  ms');
for(let s=first;s<first+n;s++){
  const t0=performance.now();const S=build({...par,seed:s});const ms=performance.now()-t0;tot+=S.nmods;
  const st=S.stats;
  console.log(`${String(s).padEnd(9)} ${String(S.nmods).padStart(4)} ${String(st.tries).padStart(6)} ${String(st.collide).padStart(8)} ${String(st.noSupport).padStart(10)} ${String(st.tooLong).padStart(8)} ${ms.toFixed(0).padStart(4)}`);
}
console.log(`mean modules placed: ${(tot/n).toFixed(1)} / ${par.count}`);
