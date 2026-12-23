// Exercise the isolated page entry point, without Chrome permissions or a native host.
import assert from "node:assert/strict";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import { inspectPngs } from "../browser/chrome/png-review.js";

test("a known image load survives a coalesced scan without increasing its budget", () => {
  const origin = "https://fixture.example";
  class Element { isConnected = true; }
  class Image extends Element {
    constructor(name) { super(); this.currentSrc = origin + "/" + name + ".png"; }
    complete = true; naturalWidth = 64; naturalHeight = 32;
    get ownerDocument() { return document; }
    hasAttribute() { return false; } closest() { return null; }
    checkVisibility() { return true; } getBoundingClientRect() { return { width: 64, height: 32 }; }
  }
  const missed = new Image("not-observed"), direct = new Image("loaded"), hidden = new Image("gone");
  const document = new EventTarget(), window = new EventTarget();
  const root = document.documentElement = new Element();
  document.visibilityState = "visible";
  let traversed = 0;
  document.createTreeWalker = node => {
    let count = 0;
    return { nextNode() {
      if (node !== root) return null;
      traversed++;
      return ++count <= 1200 ? new Element() : count === 1201 ? missed : null;
    } };
  };
  let mutations, command, timerId = 0;
  const timers = new Map(), sent = [];
  const port = { onMessage: { addListener(fn) { command = fn; } }, onDisconnect: { addListener() {} },
    postMessage(item) { sent.push(item.url); }, disconnect() {} };
  let loaded;
  document.addEventListener = (name, fn) => { if (name === "load") loaded = fn; };
  const entry = runInNewContext("(" + inspectPngs.toString() + ")", {
    window, top: window, document, location: { origin }, chrome: { runtime: { connect: () => port } },
    Element, HTMLImageElement: Image, HTMLPictureElement: class {}, NodeFilter: { SHOW_ELEMENT: 1 },
    MutationObserver: class { constructor(fn) { mutations = fn; } observe() {} disconnect() {} },
    setTimeout(fn, ms) { timers.set(++timerId, { fn, ms }); return timerId; }, clearTimeout(id) { timers.delete(id); },
  });
  const flush = () => {
    for (const [id, { fn, ms }] of [...timers]) if (ms === 250) { timers.delete(id); fn(); }
  };
  assert.equal(entry("watch", null, origin, 60, false, { min_height: 1, shape: "any" }), true);
  // A busy renderer coalesces unrelated mutations. The actual image is farther
  // down the page, so the document walker alone cannot reach it.
  mutations(Array(33).fill({ type: "childList" }));
  loaded({ target: new Image("evicted") });
  for (let i = 0; i < 32; i++) {
    const narrow = new Image("narrow-" + i);
    narrow.naturalWidth = 1;
    loaded({ target: narrow });
  }
  loaded({ target: hidden });
  loaded({ target: direct });
  hidden.isConnected = false;
  flush();
  assert.deepEqual(sent, [], "no discovery credit yet");
  command("next");
  flush();
  assert.deepEqual(sent, [direct.currentSrc], "don't discard a known load behind a broad walk");
  assert.ok(traversed > 0 && traversed <= 1200 - 32, "root and load checks must share the same 1,200-element budget");
  loaded({ target: direct });
  command("next");
  flush();
  assert.deepEqual(sent, [direct.currentSrc], "no duplicate or unobserved far-away address");
});
