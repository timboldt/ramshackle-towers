// Build a single self-contained HTML file (three.js inlined) at dist/tower.html,
// handy for publishing as a claude.ai artifact or emailing. Runs its own vite build first.
import {build} from 'vite';
import {readFileSync,writeFileSync,readdirSync} from 'node:fs';

await build({logLevel:'warn',build:{assetsInlineLimit:1e9,cssCodeSplit:false,modulePreload:false,rollupOptions:{output:{inlineDynamicImports:true}}}});
let html=readFileSync('dist/index.html','utf8');
const js=readdirSync('dist/assets').find(f=>f.endsWith('.js'));
const code=readFileSync('dist/assets/'+js,'utf8').replace(/<\/script/g,'<\\/script');
html=html.replace(/<script type="module" crossorigin src="[^"]+"><\/script>/,()=>`<script type="module">${code}</script>`);
writeFileSync('dist/tower.html',html);
console.log('wrote dist/tower.html',(html.length/1024).toFixed(0)+' KB');
