import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { createServer } from "node:http";
import { once } from "node:events";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
const here=dirname(fileURLToPath(import.meta.url));
const require=createRequire(import.meta.url);
const {chromium}=require("playwright");
const root=resolve(process.argv[2]??"");
assert.ok(process.argv[2],"Supply new owned scratch directory");
await mkdir(root);await mkdir(join(root,"home"));await mkdir(join(root,"config"));await mkdir(join(root,"cache"));await mkdir(join(root,"tmp"));
const code={};
for(const arm of ["before","after"]) {
  code[arm]={};
  for(const name of ["document","disclosure-document"]) {
    code[arm][name]=(await readFile(join(here,arm,name+".js"),"utf8")).replace(/^export function /mu,"function ");
  }
}
const server=createServer((req,res)=>{res.writeHead(200,{"Content-Type":"text/html; charset=utf-8","Cache-Control":"no-store"});res.end("<!doctype html><meta charset=utf-8><title>Owned fixture</title><style>body{margin:0} h1,h2,summary{white-space:nowrap;overflow:hidden;width:560px;height:24px;font:16px sans-serif}</style><main></main>");});
server.listen(0,"127.0.0.1");await once(server,"listening");
const url="http://127.0.0.1:"+server.address().port+"/";
let browser;
try {
  browser=await chromium.launch({
    executablePath:process.env.CHROME_BIN || chromium.executablePath(),
    headless:true,
    args:["--no-sandbox","--disable-background-networking","--disable-component-update","--disable-sync","--no-proxy-server","--enable-precise-memory-info","--js-flags=--expose-gc"],
    env:{...process.env,HOME:join(root,"home"),XDG_CONFIG_HOME:join(root,"config"),XDG_CACHE_HOME:join(root,"cache"),TMPDIR:join(root,"tmp")},
  });
  const page=await browser.newPage();
  await page.route("**/*",route=>route.request().url().startsWith(url)?route.continue():route.abort());
  await page.goto(url);
  const result=await page.evaluate(async ({code,url})=>{
    const fns=Object.fromEntries(Object.entries(code).map(([k,v])=>[k,Object.fromEntries(Object.entries(v).map(([n,s])=>[n,new Function("return ("+s+")")()]))]));
    const container=document.querySelector("main");
    const text=(node,value)=>node.append(document.createTextNode(value));
    function element(tag,parent=container,value){
      const e=document.createElement(tag);parent.append(e);if(value!==undefined)text(e,value);return e;
    }
    function clear(){container.replaceChildren();}
    function summary(value){const d=element("details");const s=element("summary",d,value);element("p",d,"visible after open");return {d,s};}
    function req(op,session="probe",fields={}){return {operation:op,session,url,...fields};}
    const invoke=(arm,name,r)=>{
      try{return {value:fns[arm][name](r)}}catch(e){return {error:e.message}}
    };
    function normalizeDisclosure(observed) {
      if(!observed?.value?.controls)return observed;
      return {...observed,value:{...observed.value,controls:observed.value.controls.map(({id,...r})=>r)}};
    }
    const equal=(a,b,label)=>{
      if(JSON.stringify(a)!==JSON.stringify(b))throw Error(label+" mismatch "+JSON.stringify([a,b]));
    };
    // Trace only explicitly requested text values. Instrumentation is not used
    // for the timing pass, and never reads the entire node merely to measure it.
    function counters(fn) {
      const n=Object.getOwnPropertyDescriptor(Node.prototype,"nodeValue");
      const l=Object.getOwnPropertyDescriptor(CharacterData.prototype,"length");
      const sub=CharacterData.prototype.substringData;
      const stats={fullReads:0,fullUnits:0,lengthReads:0,substringReads:0,substringUnits:0,hiddenValueReads:0};
      Object.defineProperty(Node.prototype,"nodeValue",{...n,get:function(){
        const v=n.get.call(this);
        if(this.nodeType===Node.TEXT_NODE){
          stats.fullReads++;stats.fullUnits+=v.length;
          if(this.parentElement.closest("[hidden]"))stats.hiddenValueReads++;
        }return v;
      }});
      Object.defineProperty(CharacterData.prototype,"length",{...l,get:function(){
        if(this.nodeType===Node.TEXT_NODE)stats.lengthReads++;
        return l.get.call(this);
      }});
      CharacterData.prototype.substringData=function(start,count){
        const r=sub.call(this,start,count);
        if(this.nodeType===Node.TEXT_NODE){stats.substringReads++;stats.substringUnits+=r.length;
          if(this.parentElement.closest("[hidden]"))stats.hiddenValueReads++;}
        return r;
      };
      try {return {value:fn(),stats};}finally{
        Object.defineProperty(Node.prototype,"nodeValue",n);
        Object.defineProperty(CharacterData.prototype,"length",l);
        CharacterData.prototype.substringData=sub;
      }
    }
    function stop(arm,name,session="probe"){return invoke(arm,name,req("stop",session));}
    function setup(name,size=0,count=1){
      clear();
      if(name==="huge-heading"||name==="huge-summary"){
        for(let i=0;i<count;i++){
          const host=name==="huge-heading"?element("h2"):summary(undefined).s;
          text(host,String(i%10)+"x".repeat(size-1));
          const hidden=element("span",host);hidden.hidden=true;text(hidden,"hidden".repeat(10000));
        }
      } else if(name==="normal-heading"){
        const h=element("h2",container,"Restore ");
        const span=element("span",h);span.style.display="contents";text(span,"procedure");
        const hidden=element("span",h);hidden.hidden=true;text(hidden,"PRIVATE".repeat(1000));
        element("a",container,"Link").href="#x";
      } else if(name==="normal-summary"){
        const {s}=summary("Restore ");
        const span=element("span",s);span.style.display="contents";text(span,"procedure");
        const hidden=element("span",s);hidden.hidden=true;text(hidden,"PRIVATE".repeat(1000));
      }else if(name==="surrogate"){
        element("h2",container,"a".repeat(99)+"😀z");
      }else if(name==="zero-remain"){
        const h=element("h2",container,"a".repeat(100));text(h,"z".repeat(32000));
      }else if(name==="bidi"){
        summary("unsafe\u202econtrol");
      }else if(name==="forbidden"){
        const {s}=summary("safe ");element("button",s,"bad");
      }else if(name==="hidden-summary"){
        const {s}=summary("safe");const hidden=element("span",s);hidden.hidden=true;text(hidden,"z".repeat(1200000));
      }else throw Error("unknown fixture");
      // Force layout before the timing region.
      void document.body.offsetWidth;
    }
    const cases=[];
    for(const [fixture,name,size,count] of [
      ["normal-heading","document",0,1],["normal-summary","disclosure-document",0,1],
      ["surrogate","document",0,1],["zero-remain","document",0,1],["bidi","disclosure-document",0,1],
      ["forbidden","disclosure-document",0,1],["hidden-summary","disclosure-document",0,1],
      ["huge-heading","document",262144,8],["huge-summary","disclosure-document",262144,8]
    ]){
      const pair=[];
      for(const arm of ["before","after"]){
        setup(fixture,size,count);
        const t=counters(()=>invoke(arm,name,req("observe")));
        const value=name==="disclosure-document"?normalizeDisclosure(t.value):t.value;
        pair.push({value,stats:t.stats});
        stop(arm,name);
      }
      equal(pair[0].value,pair[1].value,fixture);
      if(pair.some(x=>x.stats.hiddenValueReads))throw Error("hidden value read");
      cases.push({fixture,name,size,count,before:pair[0],after:pair[1]});
    }
    const huge=cases.find(x=>x.fixture==="huge-heading");
    if(huge.after.stats.substringUnits!==800 || huge.after.stats.fullUnits!==0)throw Error("heading not bounded");
    const hugeS=cases.find(x=>x.fixture==="huge-summary");
    if(hugeS.after.stats.fullUnits!==0 || hugeS.after.value.value.complete!==false)throw Error("oversize summary read");
    const surrogate=cases.find(x=>x.fixture==="surrogate").after.value.value.headings[0];
    if(surrogate.length!==100 || surrogate.charCodeAt(99)!==0xd83d)throw Error("surrogate prefix changed");
    // Real native heading highlight and independent style witness after the
    // approved exact operation, followed by Stop and stale refusal.
    async function flows(arm){
      const r={};
      setup("normal-heading");
      const observed=invoke(arm,"document",req("observe"));
      const checked=invoke(arm,"document",req("check-exact","probe",{heading:0}));
      const opened=invoke(arm,"document",req("highlight-exact","probe",{heading:0}));
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      const verified=invoke(arm,"document",req("verify-exact","probe",{heading:0}));
      const css=getComputedStyle(container.querySelector("h2"));
      r.heading={observed,checked,opened,verified,outline:css.outlineColor==="rgb(11, 109, 238)"&&css.outlineWidth==="3px"};
      stop(arm,"document");
      r.heading.stale=invoke(arm,"document",req("verify-exact","probe",{heading:0}));
      r.heading.animationGone=container.querySelector("h2").getAnimations().length===0;
      setup("huge-heading",16000,1);
      const short=invoke(arm,"document",req("observe"));
      r.truncated={complete:short.value.exactHeadings,open:invoke(arm,"document",req("highlight-exact","probe",{heading:0})),
        animationCount:container.querySelector("h2").getAnimations().length};
      stop(arm,"document");
      setup("normal-summary");
      const opts={pathMode:true,discoveryMode:true};
      const d=container.querySelector("details");
      const begin=invoke(arm,"disclosure-document",req("begin","path",opts));
      const located=invoke(arm,"disclosure-document",req("locate-visible","path",{...opts,goal:"Restore procedure"}));
      const id=located.value.id;
      const openedD=invoke(arm,"disclosure-document",req("open-visible","path",{...opts,id}));
      const verifiedD=invoke(arm,"disclosure-document",req("verify-visible","path",{...opts,id}));
      r.disclosure={begin,located:{status:located.value.status,open:located.value.open,depth:located.value.depth},
        opened:openedD,verified:verifiedD,actualOpen:d.open};
      invoke(arm,"disclosure-document",req("stop","path",opts));
      r.disclosure.stale=invoke(arm,"disclosure-document",req("verify-visible","path",{...opts,id}));
      setup("normal-summary");
      const observe=invoke(arm,"disclosure-document",req("observe"));
      const oldId=observe.value.controls[0].id;
      text(container.querySelector("summary"),"x".repeat(16000));
      const refused=invoke(arm,"disclosure-document",req("open","probe",{id:oldId}));
      r.mutated={refused,actualOpen:container.querySelector("details").open};
      stop(arm,"disclosure-document");
      return r;
    }
    const flowsBefore=await flows("before"),flowsAfter=await flows("after");
    equal(flowsBefore,flowsAfter,"live flows");
    if(!flowsAfter.heading.verified.value||!flowsAfter.heading.outline||!flowsAfter.heading.animationGone||
       flowsAfter.truncated.open.value!==false||flowsAfter.heading.stale.error!=="Observation expired"||
       !flowsAfter.disclosure.actualOpen||!flowsAfter.disclosure.verified.value||
       flowsAfter.disclosure.stale.value!==false||flowsAfter.mutated.refused.value!==false||flowsAfter.mutated.actualOpen)throw Error("live verification failed");
    // Multi-node and exact-boundary differential panel. NUL, bidi, combining
    // marks and unpaired surrogate source text test native DOMString behavior.
    let seed=0x5e26f004,random=()=>{seed^=seed<<13;seed^=seed>>>17;seed^=seed<<5;return seed>>>0;};
    const tokens=["a"," ","\t","😀","e\u0301","\u0000","\u202e","\ud83d","中"];
    let generated=0;
    for(let i=0;i<256;i++){
      const name=i%2?"document":"disclosure-document";
      const cap=name==="document"?100:480;
      const pieces=[];
      for(let j=0;j<(i%4)+1;j++){
        const token=tokens[random()%tokens.length];
        const len=[0,1,cap-1,cap,cap+1,cap*2][random()%6];
        pieces.push(token.repeat(Math.floor(len/token.length)));
      }
      const values=[];
      for(const arm of ["before","after"]){
        clear();const host=name==="document"?element("h2"):summary(undefined).s;
        for(const piece of pieces)text(host,piece);
        const v=invoke(arm,name,req("observe"));
        values.push(name==="document"?v:normalizeDisclosure(v));
        stop(arm,name);
      }
      equal(values[0],values[1],"generated "+i);generated++;
    }
    const stat=v=>{v.sort((a,b)=>a-b);return {n:v.length,p50_ms:(v[v.length/2-1]+v[v.length/2])/2,p95_ms:v[Math.ceil(v.length*.95)-1]};};
    const timing={};
    for(const [fixture,name,size,count,n] of [
      ["normal-heading","document",0,1,100],["normal-summary","disclosure-document",0,1,100],
      ["huge-heading","document",262144,8,50],["huge-summary","disclosure-document",262144,8,50]
    ]){
      setup(fixture,size,count);
      const times={before:[],after:[]};
      for(let k=0;k<n;k++){
        for(const arm of (k%2?["after","before"]:["before","after"])){
          const start=performance.now();invoke(arm,name,req("observe"));stop(arm,name);
          times[arm].push(performance.now()-start);
        }
      }
      // This is sampled JS heap, not peak memory or RSS. Native DOM backing
      // and renderer layout are outside this metric; do not infer allocations.
      const heap={};
      for(const arm of ["before","after"]){
        if(globalThis.gc)gc();
        const before=performance.memory?.usedJSHeapSize??null;
        invoke(arm,name,req("observe"));
        const after=performance.memory?.usedJSHeapSize??null;
        stop(arm,name);heap[arm]={before,after,delta:before===null||after===null?null:after-before};
      }
      timing[fixture]={before:stat(times.before),after:stat(times.after),heap};
    }
    return {userAgent:navigator.userAgent,cases,generated,flows:flowsAfter,timing};
  },{code,url});
  await writeFile(join(root,"results.json"),JSON.stringify(result,null,2)+"\n");
  console.log(JSON.stringify(result,null,2));
}finally{await browser?.close();server.close();}
