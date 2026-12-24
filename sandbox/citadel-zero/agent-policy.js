/* ReflexCore Citadel 0.4.5: bounded deterministic tactics over observed game state.
 * No DOM, system input, files, secrets, network or shell. Same module runs in Node.
 */
(function(root){'use strict';
const ALLOWED=['giant','archer','sapper','raider','medic'];
const COST=Object.freeze({giant:55,archer:25,sapper:40,raider:30,medic:35});
const LANES=Object.freeze({north:170,center:320,south:470});
function clamp(n,a,b){return Math.max(a,Math.min(b,n));}
function finite(n,def){return Number.isFinite(Number(n))?Number(n):def;}
function deployed(s){return Array.isArray(s?.units)?s.units:[];}
function structures(s){return Array.isArray(s?.buildings)?s.buildings.filter(b=>finite(b.hp,0)>0):[];}
function valid(s){return !!s&&['planning','deploy','battle'].includes(s.phase)&&s.plan&&s.plan.remaining;}
function liveThreat(s){return structures(s).filter(b=>['cannon','tower','core'].includes(b.type));}
function missionVerified(s){
 if(!s||s.phase!=='done')return false;
 const b=Array.isArray(s.buildings)?s.buildings:[];
 return s.mission==='disable-defenses'?b.filter(x=>['cannon','tower'].includes(x.type)).every(x=>Number(x.hp)===0):Number(s.coreHp)===0;
}
const pointValid=o=>o&&Number.isFinite(o.x)&&o.x>=0&&o.x<=1024&&Number.isFinite(o.y)&&o.y>=0&&o.y<=640;
const dist2=(a,b)=>(a.x-b.x)**2+(a.y-b.y)**2;
function segmentDist2(p,a,b){
 const dx=b.x-a.x,dy=b.y-a.y,len=dx*dx+dy*dy;
 const t=len===0?0:clamp(((p.x-a.x)*dx+(p.y-a.y)*dy)/len,0,1);
 return dist2(p,{x:a.x+t*dx,y:a.y+t*dy});
}
function geometry(s){
 if(!Array.isArray(s.buildings)||!Array.isArray(s.units)||s.buildings.length>40||s.units.length>100)return null;
 if(s.buildings.some(b=>!pointValid(b)||typeof b.id!=='string'||b.id.length<1||b.id.length>40||/[^a-zA-Z0-9-]/.test(b.id)||
  !['core','cannon','tower','wall'].includes(b.type)||!Number.isFinite(b.hp)||b.hp<0||!Number.isFinite(b.max)||b.max<1||b.max>10000||b.hp>b.max))return null;
 if(s.units.some(u=>!pointValid(u)||!Number.isSafeInteger(u.id)||u.id<=0||!ALLOWED.includes(u.type)||
  !Number.isFinite(u.hp)||u.hp<0||!Number.isFinite(u.max)||u.max<1||u.max>10000||u.hp>u.max))return null;
 if(s.buildings.filter(b=>b.type==='core').length!==1)return null;
 if(new Set(s.buildings.map(b=>b.id)).size!==s.buildings.length||new Set(s.units.map(u=>u.id)).size!==s.units.length)return null;
 return {live:s.buildings.filter(b=>b.hp>0),allies:s.units.filter(u=>u.hp>0)};
}
function targetsFor(s,type,live,allies){
 const threats=live.filter(o=>['cannon','tower','core'].includes(o.type)&&
  (s.mission!=='disable-defenses'||o.type!=='core'));
 if(!threats.length)return [];
 const tier=(arr,kind)=>arr.filter(o=>o.type===kind);
 const prefer=(first,fallback)=>first.length?first:fallback;
 const fallback=threats;
 if(type==='medic')return prefer(allies.filter(u=>u.hp<u.max),allies).map(u=>({...u,allyTarget:true}));
 if(type==='sapper')return prefer(tier(live,'wall'),s.mission==='disable-defenses'?threats:live);
 if(type==='giant')return prefer(tier(threats,'cannon'),threats);
 return prefer(tier(threats,'tower'),fallback);
}
// Bounded geometric *approach* estimate, not a path or proof that an
// observed feature is a real obstacle. Equal observations rank identically.
function rankApproach(type,index,s,live,allies){
 const x=clamp(Math.round(100+((index*71)%170)),50,315);
 const legacy=Object.values(LANES).map(y=>clamp(Math.round(y+((index*37)%91)-45),50,590));
 let best=null;
 const cmp=(a,b)=>a<b?-1:a>b?1:0;
 const order=(a,b)=>cmp(a.cross,b.cross)||cmp(a.crowd,b.crowd)||cmp(a.distance,b.distance)||
  cmp(String(a.target),String(b.target))||cmp(a.y,b.y);
 for(const target of targetsFor(s,type,live,allies)){
  const ys=[...new Set([80,160,240,320,400,480,560,...legacy,...legacy.map(y=>640-y),
   ...[-60,0,60].map(d=>clamp(Math.round(target.y+d),50,590))])];
  for(const y of ys){
   const p={x,y};
   if(live.some(b=>dist2(p,b)<32*32)||allies.some(u=>dist2(p,u)<24*24))continue;
   const candidate={x,y,target:target.id,
    cross:live.filter(b=>(target.allyTarget||b.id!==target.id)&&segmentDist2(b,p,target)<48*48).length,
    crowd:allies.filter(u=>dist2(p,u)<60*60).length,distance:dist2(p,target)};
   if(!best||order(candidate,best)<0)best=candidate;
  }
 }
 if(!best)return null;
 return {x:best.x,y:best.y,lane:best.y<240?'north':best.y>400?'south':'center'};
}
function decideDeploy(s,index=0){
 if(!valid(s)||!['deploy','battle'].includes(s.phase)||!['destroy-core','disable-defenses','no-giants'].includes(s.mission))return null;
 if(!Number.isInteger(index)||index<0||index>48||!Number.isInteger(s.remaining)||s.remaining<0||s.remaining>5000)return null;
 const current=geometry(s);if(!current)return null;
 const {live,allies:ally}=current,rest=s.plan.remaining;
 if(typeof rest!=='object'||Array.isArray(rest)||Object.entries(rest).some(([type,count])=>!ALLOWED.includes(type)||!Number.isInteger(count)||count<0||count>30))return null;
 const threat=live.filter(b=>['cannon','tower','core'].includes(b.type)&&(s.mission!=='disable-defenses'||b.type!=='core'));
 if(!threat.length)return null;
 const damaged=ally.some(u=>u.hp/u.max<0.62);
 const walls=live.filter(b=>b.type==='wall').length;
 const score={giant:threat.length?95:40,archer:75,sapper:walls?110:28,raider:65,medic:damaged?115:30};
 if(!ally.length){score.giant+=50;score.archer+=12;}
 if(s.mission==='disable-defenses')score.archer+=30;
 const affordable=ALLOWED.filter(type=>!(s.mission==='no-giants'&&type==='giant')&&
  !(type==='medic'&&!ally.length)&&Number.isInteger(rest[type])&&rest[type]>0&&COST[type]<=s.remaining);
 if(!affordable.length)return null;
 const type=affordable.sort((a,b)=>score[b]-score[a]||ALLOWED.indexOf(a)-ALLOWED.indexOf(b))[0];
 const approach=rankApproach(type,index,s,live,ally);
 return approach?Object.freeze({kind:'deploy',type,...approach,reason:'Observed geometry: bounded clearance, spacing and distance'}):null;
}
function decideCombat(s,memory={}){
 if(!s||s.phase!=='battle'||!deployed(s).length)return null;
 const t=finite(s.elapsed,0),cd=s.cooldowns||{},ready=key=>t+0.0001>=finite(cd[key],0);
 if(!s.sonar&&ready('sonar')&&t>1.5&&liveThreat(s).length&&deployed(s).length>=2)
  return {kind:'skill',name:'sonar',reason:'Defenses active, EMP ready'};
 if(ready('heal')&&deployed(s).some(u=>u.max>0&&u.hp/u.max<0.55))
  return {kind:'skill',name:'heal',reason:'Ally below 55% HP, heal ready'};
 if(!s.overdrive&&ready('rage')&&(s.coreHp<350||t>=10))
  return {kind:'skill',name:'rage',reason:'Attack window, overdrive ready'};
 const threats=liveThreat(s),focus=threats.find(b=>b.type==='cannon')||threats.find(b=>b.type==='tower')||threats.find(b=>b.type==='core');
 if(focus&&s.focusTargetId!==focus.id&&t-finite(memory.lastFocusAt,-100)>=4)
  return {kind:'focus',id:focus.id,x:focus.x,y:focus.y,reason:'Prioritize active defense before core'};
 return null;
}
function proveDeploy(before,after,action){
 if(!before||!after||action?.kind!=='deploy')return {ok:false,code:'INVALID_EVIDENCE'};
 const beforeIds=new Set(deployed(before).map(u=>u.id));
 const created=deployed(after).filter(u=>!beforeIds.has(u.id)&&u.type===action.type);
 const cost=COST[action.type];
 // Count, cost, game-owned unit ID and location must all agree.
 const ids=created.filter(u=>Math.hypot(u.x-action.x,u.y-action.y)<3);
 const countOk=after.stats?.deployed===before.stats?.deployed+1;
 const energyOk=Number(after.spent)-Number(before.spent)===cost;
 const planOk=(!before.plan&&!after.plan)||after.plan?.remaining?.[action.type]===before.plan?.remaining?.[action.type]-1;
 const ok=ids.length===1&&countOk&&energyOk&&planOk;
 return {ok,code:ok?'UNIT_CREATED_VERIFIED':'DEPLOYMENT_NOT_VERIFIED',unitId:ids[0]?.id??null,energySpent:cost};
}
const api=Object.freeze({decideDeploy,decideCombat,proveDeploy,missionVerified,COST});
if(typeof module!=='undefined'&&module.exports)module.exports=api;
root.ReflexCitadelPolicy=api;
})(typeof window!=='undefined'?window:globalThis);
