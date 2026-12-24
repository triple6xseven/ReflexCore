'use strict';
// Non-visual regression for the Citadel 0.4.3 user-visible deployment contract.
const fs=require('node:fs'),vm=require('node:vm'),assert=require('node:assert/strict'),S=require('./strategy');
const elements=new Map(),listeners=new Map();let idCounter=0,frame;
function el(id){
 if(elements.has(id))return elements.get(id);
 const e={id,value:id==='mission'?'destroy-core':'',dataset:{},style:{},children:[],disabled:false,hidden:false,textContent:'',innerHTML:'',
  classList:{add(){},remove(){},toggle(){}},
  setAttribute(){},querySelector(q){return el(id+':'+q);},appendChild(x){this.children.push(x);},
  getBoundingClientRect(){return {left:0,top:0,width:1024,height:640};},
  addEventListener(t,fn){this[t+'Event']=fn;},dispatchEvent(ev){this[ev.type+'Event']?.(ev);},
  click(){this.clickEvent?.();}};
 elements.set(id,e);return e;
}
const context=new Proxy({},{get(obj,p){return obj[p]||function(){};},set(obj,p,v){obj[p]=v;return true;}});
const canvas={getContext(name){return name==='webgl2'?null:context;}};
const document={body:{classList:{contains(){return false;},add(){},remove(){}}},
 getElementById(id){return id==='terrain'||id==='battle'?canvas:el(id);},
 querySelector(q){if(q==='#battle'||q==='#terrain')return canvas;if(q==='.lane.active')return {dataset:{lane:'center'}};return el(q);},
 querySelectorAll(q){if(q==='.troop')return el('roster').children;if(q==='.lane')return ['north','center','south'].map(v=>el(v));return [];},
 createElement(){return el('created-'+(++idCounter));},activeElement:{tagName:'BODY'}};
const window={ReflexStrategy:S,addEventListener(t,fn){listeners.set(t,fn);},dispatchEvent(ev){listeners.get(ev.type)?.(ev);}};
const script=fs.readFileSync(require('node:path').join(__dirname,'game.js'),'utf8');
vm.runInNewContext(script,{window,document,performance:{now:()=>0},requestAnimationFrame(fn){frame=fn;},console,setTimeout,clearTimeout,encodeURIComponent,Math,Event:class Event{constructor(type){this.type=type;}}});
const game=window.ReflexCitadel;
assert(game,'Game API missing');
let now=0;
function advance(frames){for(let i=0;i<frames;i++){now+=50;frame(now);}}
function waitReady(){for(let i=0;i<100&&game.snapshot().elapsed+1e-9<game.snapshot().deploymentReadyAt;i++)advance(1);
 assert(game.snapshot().elapsed+1e-9>=game.snapshot().deploymentReadyAt,'Pacing did not advance');}
function rejected(type,x,y,source){
 const before=JSON.stringify(game.snapshot());
 assert.equal(game.deployAt(type,x,y,source),false);
 assert.equal(JSON.stringify(game.snapshot()),before,'Rejected placement mutated the game');
}
game.plan();assert(game.snapshot().plan,'Plan missing');
game.launch();
assert.equal(game.snapshot().phase,'deploy');
assert.equal(game.snapshot().units.length,0,'Launch must NOT automatically spawn troops');
let placement,events=0;
window.addEventListener('citadel-unit-deployed',()=>{placement=game.snapshot();events++;});
rejected('giant',880,318,'PLAYER');
assert.equal(game.deployAt('giant',120,318),true,'Valid card should deploy');
let s=game.snapshot();assert.equal(s.phase,'battle');assert.equal(s.units.length,1);assert.equal(s.spent,S.TYPES.giant.cost);
assert.equal(s.events.at(-1).kind,'deploy');assert.equal(placement.units[0].x,120);
assert.equal(placement.stats.deployed,1);
assert.equal(placement.deploymentReadyAt,1.5,'Deployment event must already carry next deadline');
rejected('giant',140,324,'PLAYER');rejected('archer',160,333,'HEADLESS');
assert.equal(events,1,'Rejected burst emitted a deployment event');
advance(29);rejected('giant',140,324,'PLAYER');
game.stop();const stopped=game.snapshot();advance(12);
assert.equal(game.snapshot().elapsed,stopped.elapsed,'Paused clock advanced');
rejected('giant',140,324,'PLAYER');
game.resume();advance(1);
assert.equal(game.deployAt('giant',140,324),true,'Exact ready time should accept');
waitReady();rejected('giant',160,333,'PLAYER'); // now exhausted, not cooling
s=game.snapshot();for(const [type,n] of Object.entries(s.plan.remaining))for(let j=0;j<n;j++){
 waitReady();assert(game.deployAt(type,170+j*20,166+(j%2)*30));
}
const lastPlacement=placement;
advance(1000);
assert.deepEqual(placement,lastPlacement);
assert.notEqual(game.snapshot().elapsed,placement.elapsed,'Capture must precede simulation advancement');
assert(game.snapshot().buildings.some(b=>b.hp<b.max),'Combat must apply damage and show changed HP');
game.reset();assert.equal(game.snapshot().phase,'planning');assert.equal(game.snapshot().units.length,0);
assert.equal(game.snapshot().deploymentReadyAt,0);
game.chooseMission('no-giants');game.launch();
rejected('giant',90,200,'PLAYER');
const card=el('roster').children.find(b=>b.dataset.type==='archer');
card.dispatchEvent({type:'pointerdown',pointerId:17,clientX:90,clientY:200});
window.dispatchEvent({type:'pointerup',pointerId:17,clientX:90,clientY:200});
assert.equal(game.snapshot().stats.deployed,0,'Plain card click must not deploy');
card.dispatchEvent({type:'pointerdown',pointerId:17,clientX:90,clientY:200});
window.dispatchEvent({type:'pointerup',pointerId:18,clientX:130,clientY:220});
assert.equal(game.snapshot().stats.deployed,0,'Unrelated pointer must not deploy');
window.dispatchEvent({type:'pointerup',pointerId:17,clientX:130,clientY:220});
assert.equal(game.snapshot().stats.deployed,1,'Moved matching pointer should deploy');
el('speed-control').value='2';el('speed-control').changeEvent();
advance(14);rejected('archer',160,200,'PLAYER');advance(1);
assert(game.deployAt('archer',160,200),'2x speed follows the same simulated clock');
advance(30);assert(game.deployAt('archer',170,200));rejected('archer',180,200,'PLAYER');
console.log('Citadel deployment: one shared match-clock gate, no burst or click-spawn, exact event receipt, pause/speed/reset and mission controls PASSED');
