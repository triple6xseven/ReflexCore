'use strict';
// Exercise actual game state through the existing public sandbox API.
// No private state injection, OS input, model, or network.
const vm=require('node:vm'),fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const S=require('./strategy'),P=require('./agent-policy'),headless=require('./agent-headless');
const source=fs.readFileSync(path.join(__dirname,'game.js'),'utf8');
function createGame(){
 const elements={};let callback=null,created=0,now=0;
 function element(key){if(elements[key])return elements[key];const el={id:key,value:key==='mission'?'destroy-core':'',dataset:{},disabled:false,textContent:'',hidden:false,innerHTML:'',children:[],style:{},classList:{add(){},remove(){},toggle(){}},querySelector(k){return element(key+':'+k);},addEventListener(type,fn){this[type+'Event']=fn;},click(){this.clickEvent?.();},appendChild(child){this.children.push(child);},setAttribute(){}};elements[key]=el;return el;}
 const ctx2d=new Proxy({}, {get(){return ()=>{};},set(){return true;}});
 const canvas={getContext(name){return name==='webgl2'?null:ctx2d;}};
 const doc={getElementById(id){return id==='terrain'||id==='battle'?canvas:element(id);},querySelector(q){if(q==='#battle'||q==='#terrain')return canvas;if(q==='.lane.active')return {dataset:{lane:'center'}};return element(q);},querySelectorAll(q){if(q==='.troop')return element('roster').children;if(q==='.lane')return ['north','center','south'].map(l=>element(l));return [];},createElement(){return element('troop'+(++created));},activeElement:{tagName:'BODY'}};
 const win={ReflexStrategy:S,addEventListener(){}};
 let seed=271828;const math=Object.create(Math);
 math.random=()=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/4294967296;};
 vm.runInNewContext(source,{window:win,document:doc,performance:{now:()=>0},requestAnimationFrame(fn){callback=fn;},console,fetch(){throw Error('no network');},Math:math,setTimeout,clearTimeout});
 return {game:win.ReflexCitadel,choose(m){element('mission').value=m;element('mission').changeEvent();},
  step(){now+=50;callback(now);}};
}
function trial(mission,style){
 const {game,choose,step}=createGame();choose(mission);game.plan();game.launch();
 const initial=game.snapshot(),orders=initial.plan.units.flatMap(q=>Array(q.count).fill(q.type));
 let index=0,first=null,last=null,minGap=Infinity,nextCombatAt=null;const memory={lastFocusAt:-100};
 for(let i=0;i<4000;i++){
  const before=game.snapshot();
  if(before.phase==='done')break;
  if(index<orders.length&&before.elapsed+1e-9>=before.deploymentReadyAt){
   const action=style==='observed'?P.decideDeploy(before,index):{type:orders[index],x:style==='rear-cluster'?120+(index%3)*16:220,y:style==='rear-cluster'?320+(index%4-1.5)*12:320};
   assert(action&&game.deployAt(action.type,action.x,action.y),'Ready action must be accepted');
   const after=game.snapshot(),newIds=after.units.filter(u=>!before.units.some(v=>v.id===u.id));
   assert.equal(newIds.length,1);assert.equal(newIds[0].type,action.type);
   if(first===null)first=before.elapsed;
   else minGap=Math.min(minGap,before.elapsed-last);
   last=before.elapsed;index++;
  }else if(index===orders.length&&style==='observed'){
   if(nextCombatAt===null)nextCombatAt=before.deploymentReadyAt+0.4;
   if(before.elapsed+1e-9>=nextCombatAt){
    nextCombatAt=before.elapsed+0.4;
    const action=P.decideCombat(before,memory);
    if(action){
     if(action.kind==='skill')assert(game.activateSkill(action.name));
     else{assert(game.focusAt(action.x,action.y));memory.lastFocusAt=before.elapsed;}
    }
   }
  }
  step();
 }
 const end=game.snapshot();
 assert.equal(end.phase,'done','Bounded trial must finish');
 const dead=id=>end.buildings.filter(b=>b.id===id).length===1&&end.buildings.find(b=>b.id===id).hp===0;
 const verified=mission==='disable-defenses'?['cannon-n','cannon-s','tower'].every(dead):dead('core');
 assert(minGap>=1.5-1e-9,'No accepted same-tick or early deployments');
 return {verified,elapsed:end.elapsed,spent:end.spent,deployed:end.stats.deployed,lost:end.stats.lost,minGap,first,last};
}
let rearWins=0,forwardWins=0;
for(const mission of ['destroy-core','disable-defenses','no-giants']){
 const observed=trial(mission,'observed'),cluster=trial(mission,'cluster'),rear=trial(mission,'rear-cluster');
 rearWins+=Number(rear.verified);forwardWins+=Number(cluster.verified);
 assert(observed.verified,'Observed policy must retain a positive control for '+mission);
 const result=headless.run(mission);
 assert.equal(result.verified,observed.verified,'Headless receipt disagrees with public game outcome');
 console.log(mission+': observed '+JSON.stringify(observed)+'; forward cluster '+JSON.stringify(cluster)+'; rear cluster '+JSON.stringify(rear));
}
assert.equal(rearWins,0,'Frozen rear-cluster negative control');
assert.equal(forwardWins,2,'Frozen forward-cluster comparison (not every simple strategy loses)');
console.log('Fixed field: observed 3/3, forward cluster '+forwardWins+'/3, rear cluster '+rearWins+'/3');
assert.throws(()=>headless.run('invalid'),/Invalid mission/);
