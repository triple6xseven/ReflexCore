'use strict';
// Fixed-scope headless runner: no browser, no network, no shell, no user-controlled paths.
const fs=require('node:fs'),vm=require('node:vm'),path=require('node:path');
const S=require('./strategy');
const policy=require('./agent-policy');
const allowed=['destroy-core','disable-defenses','no-giants'];
function run(mission){
  if(!allowed.includes(mission))throw Error('Invalid mission');
  const elements={};let callback=null;let n=0;
  function el(key){
    if(elements[key])return elements[key];
    const e={id:key,value:key==='mission'?'destroy-core':'',dataset:{},disabled:false,textContent:'',hidden:false,
      innerHTML:'',children:[],style:{},classList:{add(){},remove(){},toggle(){},contains(){return false}},
      querySelector(k){return el(key+':'+k);},addEventListener(type,fn){this[type+'Event']=fn;},
      setAttribute(){},dispatchEvent(evt){const fn=this[evt.type+'Event'];if(fn)fn();},
      click(){if(this.clickEvent)this.clickEvent();},appendChild(child){this.children.push(child);}};
    elements[key]=e;return e;
  }
  const ctx2d=new Proxy({},{get(_t,key){return ()=>{};},set(){return true;}});
  const canvas={getContext(name){return name==='webgl2'?null:ctx2d}};
  const doc={getElementById(id){return id==='terrain'||id==='battle'?canvas:el(id);},
    querySelector(q){if(q==='#battle'||q==='#terrain')return canvas;if(q==='.lane.active')return {dataset:{lane:'center'}};return el(q);},
    querySelectorAll(q){if(q==='.troop')return el('roster').children;if(q==='.lane')return ['north','center','south'].map(x=>el(x));return [];},
    createElement(){return el('troop'+(++n));},activeElement:{tagName:'BODY'}};
  const win={ReflexStrategy:S,addEventListener(){}};
  const seed={value:271828};
  const rand=()=>{seed.value=(Math.imul(seed.value,1664525)+1013904223)>>>0;return seed.value/4294967296;};
  const math=Object.create(Math);math.random=rand;
  const ctx={window:win,document:doc,performance:{now:()=>0},requestAnimationFrame(fn){callback=fn;},console,
    Math:math,fetch(){throw Error('Unexpected network')},setTimeout,clearTimeout};
  const source=fs.readFileSync(path.join(__dirname,'game.js'),'utf8');
  vm.runInNewContext(source,ctx,{filename:'game.js',timeout:2000});
  el('mission').value=mission;el('mission').changeEvent();
  const game=win.ReflexCitadel;game.plan();game.launch();
  let current=0,index=0,nextCombatAt=null;const memory={lastFocusAt:-100};
  const deployedTypes=[];
  for(let i=0;i<4000;i++){
    const before=game.snapshot();
    if(before.phase==='done')break;
    const pending=Object.values(before.plan?.remaining||{}).some(n=>n>0);
    if(pending&&before.elapsed+1e-9>=before.deploymentReadyAt){
      const choice=policy.decideDeploy(before,index);
      if(!choice||!game.deployAt(choice.type,choice.x,choice.y,'HEADLESS'))throw Error('Headless deployment rejected');
      const after=game.snapshot(),proof=policy.proveDeploy(before,after,choice);
      const old=new Set(before.units.map(u=>u.id));
      const created=after.units.filter(u=>!old.has(u.id));
      if(!proof.ok||created.length!==1||created[0].type!==choice.type)throw Error('Headless deployment not verified');
      deployedTypes.push(created[0].type);index++;
    }else if(!pending){
      // Let the last deployment settle; use fresh observations every 0.4s.
      if(nextCombatAt===null)nextCombatAt=before.deploymentReadyAt+0.4;
      if(before.elapsed+1e-9>=nextCombatAt){
        nextCombatAt=before.elapsed+0.4;
        const action=policy.decideCombat(before,memory);
        if(action){
          const accepted=action.kind==='skill'?game.activateSkill(action.name):game.focusAt(action.x,action.y);
          const after=game.snapshot();
          if(!accepted||(action.kind==='skill'?after.cooldowns[action.name]<=before.cooldowns[action.name]:after.focusTargetId!==action.id))
            throw Error('Headless action not verified');
          if(action.kind==='focus')memory.lastFocusAt=before.elapsed;
        }
      }
    }
    current+=50;callback(current);
  }
  const result=game.snapshot();
  const dead=id=>result.buildings.filter(b=>b.id===id).length===1&&result.buildings.find(b=>b.id===id).hp===0;
  // Actual terminal state is separate from the policy's recommendation or receipt.
  const verified=result.phase==='done'&&(mission==='disable-defenses'
    ?['cannon-n','cannon-s','tower'].every(dead)
    :dead('core'))&&(mission!=='no-giants'||!deployedTypes.includes('giant'));
  return {ok:true,schema:'reflexcore.citadel.headless.v1',engine:'Node.js VM deterministic game simulation',
    mission,verified,elapsed:result.elapsed,spent:result.spent,remainingUnits:result.units.length};
}
if(require.main===module){
  const arg=process.argv.find(v=>v.startsWith('--mission='));
  const mission=arg?arg.slice('--mission='.length):'destroy-core';
  if(!allowed.includes(mission)){console.error('Invalid mission');process.exit(2);}
  try{const result=run(mission);process.stdout.write(JSON.stringify(result)+'\n');if(!result.verified)process.exitCode=3;}
  catch(error){console.error(error.message);process.exitCode=1;}
}
module.exports={run};
