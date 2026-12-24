// Controlled fixture DOM. Executes the exact same test body as the retained
// real Chromium harness, but models only declared fixture visibility and
// CharacterData API semantics. No browser/physical layout/heap claim.
import vm from "node:vm";
import { readFile,writeFile,mkdir } from "node:fs/promises";
import { dirname,join,resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { randomUUID } from "node:crypto";
import { performance } from "node:perf_hooks";
import assert from "node:assert/strict";
const here=dirname(fileURLToPath(import.meta.url));
const root=resolve(process.argv[2]??"");
assert.ok(process.argv[2],"Supply new owned scratch directory");
await mkdir(root);
const url="http://127.0.0.1:8000/";
const code={};
for(const arm of ["before","after"]){
  code[arm]={};
  for(const name of ["document","disclosure-document"]){
    code[arm][name]=(await readFile(join(here,arm,name+".js"),"utf8")).replace(/^export function /mu,"function ");
  }
}
class Node {
  static ELEMENT_NODE=1;static TEXT_NODE=3;
  constructor(type){this.nodeType=type;this.parentElement=null;this.children=[]}
  get nodeValue(){return this.nodeType===3?this._text:null}
  get isConnected(){for(let p=this;p;p=p.parentElement)if(p===document.documentElement)return true;return false;}
  contains(node){for(let p=node;p;p=p.parentElement)if(p===this)return true;return false;}
  append(...nodes){for(const node of nodes){node.parentElement=this;this.children.push(node)}}
  replaceChildren(...nodes){for(const n of this.children)n.parentElement=null;this.children=[];this.append(...nodes)}
}
class CharacterData extends Node{
  constructor(text){super(3);this._text=String(text)}
  get length(){return this._text.length}
  substringData(start,count){return this._text.slice(start,start+count)}
}
class Element extends Node{
  constructor(tag){super(1);this.tagName=tag.toUpperCase();this.localName=tag;this.style={};this.hidden=false;this.attrs=new Map();this.animations=[]}
  get firstElementChild(){return this.children.find(x=>x.nodeType===1)??null}
  get offsetWidth(){return 560}
  set href(value){this.attrs.set("href",value)}
  hasAttribute(name){return this.attrs.has(name)||name==="hidden"&&this.hidden||name==="open"&&this.open}
  matches(selectors){return selectors.split(",").some(sel=>{
    sel=sel.trim();
    if(sel==="details:not([open])")return this.localName==="details"&&!this.open;
    const m=/^([a-z0-9]+)?(?:\[([a-z-]+)(?:=([^\] ]+)(?: i)?)?\])?$/u.exec(sel);
    if(!m)throw Error("unsupported simulated selector "+sel);
    if(m[1]&&this.localName!==m[1])return false;
    if(!m[2])return true;
    const [attr,val]=[m[2],m[3]];
    if(!this.hasAttribute(attr))return false;
    return val===undefined||String(this.attrs.get(attr)).toLowerCase()===val.toLowerCase();
  })}
  closest(sel){for(let p=this;p;p=p.parentElement)if(p.matches(sel))return p;return null}
  checkVisibility(){
    if(!this.isConnected||this.style.display==="contents")return false;
    for(let p=this;p;p=p.parentElement){
      if(p.hidden||p.style.display==="none"||p.style.visibility==="hidden"||p.style.opacity==="0")return false;
      if(p!==this&&p.localName==="details"&&!p.open&&!(p.firstElementChild?.localName==="summary"&&p.firstElementChild.contains(this)))return false;
    }
    return true;
  }
  getClientRects(){return this.checkVisibility()?[{}]:[]}
  querySelector(sel){
    const stack=[...this.children];
    while(stack.length){const n=stack.shift();if(n.nodeType!==1)continue;if(n.matches(sel))return n;stack.unshift(...n.children)}
    return null;
  }
  animate(){const node=this;const a={effect:{target:node},playState:"running",cancel(){a.playState="idle";node.animations=node.animations.filter(x=>x!==a)}};this.animations.push(a);return a}
  getAnimations(){return this.animations.filter(a=>a.playState==="running")}
}
class HTMLDetailsElement extends Element{constructor(){super("details");this.open=false}}
const html=new Element("html"),body=new Element("body"),main=new Element("main");html.append(body);body.append(main);
const document={
  documentElement:html,body,visibilityState:"visible",
  createElement:name=>name==="details"?new HTMLDetailsElement():new Element(name),
  createTextNode:value=>new CharacterData(value),
  querySelector:sel=>html.querySelector(sel),
  createTreeWalker(scope,flags){
    const stack=[...scope.children];return {nextNode(){while(stack.length){const n=stack.shift();stack.unshift(...n.children);if((n.nodeType===1&&(flags&1))||(n.nodeType===3&&(flags&4)))return n;}return null}};
  },
};
function getComputedStyle(e){
  const active=e.getAnimations().length>0;
  return {display:e.style.display??"block",visibility:e.style.visibility??"visible",opacity:e.style.opacity??"1",
    outlineColor:active?"rgb(11, 109, 238)":"rgb(0, 0, 0)",outlineStyle:active?"solid":"none",outlineWidth:active?"3px":"0px"};
}
const listeners=new Map();
const window={addEventListener:(name,fn)=>listeners.set(fn,name),removeEventListener:(_name,fn)=>listeners.delete(fn)};window.top=window;
const context=vm.createContext({
  window,document,Node,CharacterData,HTMLDetailsElement,
  NodeFilter:{SHOW_ELEMENT:1,SHOW_TEXT:4},location:new URL(url),URL,
  performance,crypto:{randomUUID},getComputedStyle,
  navigator:{userAgent:"controlled-fixture-dom (not Chromium)"},
  setTimeout:()=>1,clearTimeout:()=>{},requestAnimationFrame:cb=>queueMicrotask(cb),
});
const real=await readFile(join(here,"bench.mjs"),"utf8");
const prefix="const result=await page.evaluate(async ({code,url})=>{";
const suffix="  },{code,url});";
const start=real.indexOf(prefix)+prefix.length,end=real.indexOf(suffix,start);
assert.ok(start>=prefix.length&&end>start,"exact harness test body");
const fn=vm.runInContext("(async ({code,url})=>{"+real.slice(start,end)+"})",context);
const result=await fn({code,url});
result.fixtureMode="simulated DOM; no native layout, measured string units only; timing is not Chrome latency";
await writeFile(join(root,"results.json"),JSON.stringify(result,null,2)+"\n");
console.log(JSON.stringify(result,null,2));
