'use strict';
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawn}=require('node:child_process'),{createRequire}=require('node:module');
const readline=require('node:readline'),assert=require('node:assert/strict'),crypto=require('node:crypto');
// Run from the source tree against its matching, locally built native CLI.
// The sandbox has no dependency on a desktop, third party game or emulator.
const root=fs.realpathSync(path.join(__dirname,'..'));
const dir=path.join(root,'sandbox','citadel-zero');
const exe=fs.realpathSync(path.join(root,'target','release','reflexcore.exe'));
const req=createRequire(path.join(dir,'agent-headless.js'));
const P=req('./agent-policy'),S=req('./strategy'),W=req('./agent-rust').world;
const schema='reflexcore.citadel.bridge.v1';
const missions=['destroy-core','disable-defenses','no-giants'];
function setup(mission){
 const source=fs.readFileSync(path.join(dir,'agent-headless.js'),'utf8');
 // Reuse exact DOM/clock bootstrap before the JS-policy loop; no engine rewrite.
 const marker='const game=win.ReflexCitadel;game.plan();game.launch();';
 assert.equal(source.split(marker).length,2,'Headless bootstrap changed');
 const prelude=source.slice(0,source.indexOf(marker)+marker.length);
 const factory=new Function('require','__dirname',prelude+'\nreturn {game,tick:ms=>callback(ms)};}\nreturn run;');
 return factory(req,dir)(mission);
}
async function bound(p,label,ms=10000){
 let t;
 try{return await Promise.race([p,new Promise((_,reject)=>{t=setTimeout(()=>reject(Error(label+' timeout')),ms);})]);}
 finally{clearTimeout(t);}
}
async function run(mission){
 const temp=fs.mkdtempSync(path.join(os.tmpdir(),'citadel-native-fixture-'));
 let child,closed,seq=0,index=0,proposed=0,committed=0,parity=0,now=0,nextCombat=null;
 let stderr='',minGap=Infinity,lastPlace=null;
 const deployed=[];
 try{
  const {game,tick}=setup(mission);
  child=spawn(exe,['citadel-bridge','serve'],{cwd:root,shell:false,windowsHide:true,
    env:{...process.env,LOCALAPPDATA:temp},stdio:['pipe','pipe','pipe']});
  let processError;
  child.on('error',e=>{processError=e;});
  child.stderr.setEncoding('utf8');child.stderr.on('data',s=>{stderr=(stderr+s).slice(-4096);});
  child.stdin.on('error',e=>{processError=e;});
  closed=new Promise(resolve=>child.once('close',(code,signal)=>resolve({code,signal,processError})));
  const lines=readline.createInterface({input:child.stdout,crlfDelay:Infinity});
  const iter=lines[Symbol.asyncIterator]();
  async function send(op,s){
   assert(!processError,String(processError));
   const request={schema,seq:++seq,op,world:W(s)};
   const payload=JSON.stringify(request);
   assert(seq<=2500&&Buffer.byteLength(payload)<=16384);
   await bound(new Promise((resolve,reject)=>child.stdin.write(payload+'\n',e=>e?reject(e):resolve())),op+' write');
   const line=await bound(iter.next(),op+' response');
   assert(!line.done,'Native stdout ended: '+stderr);
   const answer=JSON.parse(line.value);
   assert.equal(answer.schema,schema);assert.equal(answer.ok,true,op+' '+JSON.stringify(answer));
   return answer;
  }
  assert.equal((await send('start',game.snapshot())).code,'RUST_GOAL_AGENT_READY');
  for(let i=0;i<4000;i++){
   const before=game.snapshot();if(before.phase==='done')break;
   const pending=Object.values(before.plan?.remaining||{}).some(n=>n>0);
   let request=false;
   if(pending)request=before.elapsed+1e-9>=before.deploymentReadyAt;
   else{
    if(nextCombat===null)nextCombat=before.deploymentReadyAt+0.4;
    if(before.elapsed+1e-9>=nextCombat){request=true;nextCombat=before.elapsed+0.4;}
   }
   if(request){
    const reply=await send('next',before),a=reply.action;
    if(a===null){assert.equal(reply.code,'NO_VALID_ACTION');assert(!pending,'Pending deployment was not proposed');}
    else{
     proposed++;assert.equal(reply.code,'ACTION_PROPOSED');let expected,after;
     if(pending){
      const js=P.decideDeploy(before,index);assert(js,'Missing JS control on same snapshot');
      assert.deepEqual([a.kind,a.type,a.x,a.y,a.lane],['deploy',js.type,js.x,js.y,js.lane],'JS/Rust deployment parity');parity++;
      const cost=S.TYPES[a.type].cost;assert(mission!=='no-giants'||a.type!=='giant');
      assert(game.deployAt(a.type,a.x,a.y,'NATIVE-FIXTURE'),'Game rejected proposal');after=game.snapshot();
      const old=new Set(before.units.map(u=>u.id));const created=after.units.filter(u=>!old.has(u.id));
      assert.equal(created.length,1);assert.equal(after.units.length,before.units.length+1);
      assert.deepEqual([created[0].type,created[0].x,created[0].y],[a.type,a.x,a.y]);
      assert.equal(after.spent-before.spent,cost);assert.equal(before.remaining-after.remaining,cost);
      assert.equal(after.stats.deployed,before.stats.deployed+1);
      for(const [t,n] of Object.entries(before.plan.remaining))assert.equal(after.plan.remaining[t],n-Number(t===a.type));
      assert.equal(after.events.at(-1).kind,'deploy');
      assert(Math.abs(after.deploymentReadyAt-before.elapsed-1.5)<1e-8);
      if(lastPlace!==null){const gap=before.elapsed-lastPlace;assert(gap>=1.5-1e-8);minGap=Math.min(minGap,gap);}
      lastPlace=before.elapsed;deployed.push(a.type);index++;expected='UNIT_CREATED_VERIFIED';
     }else{
      assert(['skill','focus'].includes(a.kind),'Unexpected combat action');
      if(a.kind==='skill'){
       assert(['sonar','heal','rage'].includes(a.name));assert(game.activateSkill(a.name),'Game rejected skill');after=game.snapshot();
       assert(after.cooldowns[a.name]>before.cooldowns[a.name]);
       if(a.name==='sonar')assert.equal(after.sonar,true);
       if(a.name==='rage')assert.equal(after.overdrive,true);
       if(a.name==='heal')assert(after.stats.healed>before.stats.healed);
       expected='COOLDOWN_VERIFIED';
      }else{
       assert(game.focusAt(a.x,a.y),'Game rejected focus');after=game.snapshot();
       assert.equal(after.focusTargetId,a.id);expected='FOCUS_TARGET_VERIFIED';
      }
     }
     assert.equal(after.elapsed,before.elapsed,'No tick between action and receipt');assert.equal(after.mission,mission);
     const proof=await send('commit',after);committed++;assert.equal(proof.code,expected);
     assert.equal(proof.verified,true);assert.equal(proof.verified_steps,committed);
    }
   }
   now+=50;tick(now);
  }
  const end=game.snapshot();assert.equal(end.phase,'done','No verified terminal state');assert.equal(end.stats.deployed,deployed.length);
  const dead=id=>end.buildings.filter(b=>b.id===id).length===1&&end.buildings.find(b=>b.id===id).hp===0;
  if(mission==='disable-defenses'){
   assert(['cannon-n','cannon-s','tower'].every(dead));assert(end.buildings.filter(b=>['cannon','tower'].includes(b.type)).every(b=>b.hp===0));
  }else{assert(dead('core'));assert.equal(end.coreHp,0);}
  if(mission==='no-giants')assert(!deployed.includes('giant'));
  const finish=await send('finish',end);assert.equal(finish.code,'GOAL_VERIFIED');assert.equal(finish.goal_verified,true);
  assert.equal(finish.verified_steps,committed);assert.equal(proposed,committed);assert.equal(parity,index);
  assert(index>0&&committed>index&&Number.isFinite(minGap));
  child.stdin.end();const status=await bound(closed,'native exit');assert.equal(status.code,0,stderr);assert.equal(status.signal,null);assert(!status.processError);
  const ledger=fs.readFileSync(path.join(temp,'ReflexCore','private','citadel','experience.jsonl'),'utf8').trim().split(/\r?\n/).map(JSON.parse);
  assert.equal(ledger.length,committed);
  for(const row of ledger){assert.equal(row.schema,'reflexcore.citadel.experience.v1');assert.equal(row.mission,mission);assert.equal(row.verified,true);}
  console.log(JSON.stringify({mission,verified:true,elapsed:end.elapsed,spent:end.spent,proposed,committed,parity,minGap,isolatedLedger:ledger.length}));
 }finally{
  // Fail closed; do not retry an uncertain request. Terminate only our child.
  if(child){if(child.exitCode===null&&child.signalCode===null){child.stdin.destroy();child.kill();}if(closed)await bound(closed,'cleanup child exit');}
  // temp is a unique directory created by this fixture.
  assert(path.dirname(temp)===os.tmpdir()&&path.basename(temp).startsWith('citadel-native-fixture-'));
  fs.rmSync(temp,{recursive:true,force:true});
 }
}
(async()=>{
 console.log(JSON.stringify({binary:exe,sha256:crypto.createHash('sha256').update(fs.readFileSync(exe)).digest('hex')}));
 for(const m of missions)await run(m);
})().catch(e=>{console.error(e.stack||e);process.exitCode=1;});
