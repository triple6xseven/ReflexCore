// A watch belongs to one explicitly authorized top document. Only the worker
// holds the native connection. A popup disappearing does not cancel the watch.
import { eligiblePage, inspectPngs } from "./png-review.js";

const schema = "reflexcore.watch.v1";
const storageKey = "studioWindowKey";
const unavailable = "Watch unavailable. Check the pairing, site rule and queue in Studio.";
const stopped = "Stopped watching. Check Media Hunter for files already accepted.";
const controls = new Map();
const hex = data => Array.from(new Uint8Array(data), b => b.toString(16).padStart(2, "0")).join("");
let current;
let message = "";

function show(text) {
  message = text;
  for (const [port, tab] of controls) {
    const other = current && tab !== current.tab;
    try {
      port.postMessage({ active: Boolean(current), message: other ? "Watching another page." : text });
    } catch {
      controls.delete(port);
    }
  }
}

function end(watch, reason = unavailable) {
  if (!watch || watch !== current) return;
  current = undefined;
  clearTimeout(watch.timeout);
  clearTimeout(watch.expiry);
  watch.page?.disconnect();
  watch.native?.disconnect();
  show(reason);
}

function expect(watch, phase, limit) {
  clearTimeout(watch.timeout);
  watch.phase = phase;
  if (limit) watch.timeout = setTimeout(() => end(watch), limit);
}

function check(condition) {
  if (!condition) throw new Error("Unconfirmed page watch");
}

function active(watch) {
  check(current === watch && Date.now() < watch.expires);
}

async function checkTab(watch) {
  const tab = await chrome.tabs.get(watch.tab);
  active(watch);
  check(tab.active && !tab.incognito && tab.windowId === watch.window && tab.status === "complete" &&
    !tab.pendingUrl && tab.url && (!watch.url || tab.url === watch.url));
  return tab;
}

async function start(watch) {
  const tab = await checkTab(watch);
  const url = new URL(tab.url);
  check(eligiblePage(url) && (await chrome.windows.get(tab.windowId)).type === "normal");
  active(watch);
  watch.url = tab.url;
  watch.origin = url.origin;
  const [binding, extra] = await chrome.scripting.executeScript({
    target: { tabId: tab.id, frameIds: [0] }, world: "ISOLATED",
    func: () => window === top && document.visibilityState === "visible" ? location.origin : null,
  });
  active(watch);
  check(!extra && binding?.frameId === 0 && binding.result === watch.origin && binding.documentId);
  watch.document = binding.documentId;
  await chrome.storage.local.setAccessLevel({ accessLevel: "TRUSTED_CONTEXTS" });
  const key = (await chrome.storage.local.get(storageKey))[storageKey];
  check(typeof key === "string" && /^[a-f0-9]{32}$/u.test(key));
  const input = new TextEncoder().encode(["rc-media-v1", key, chrome.runtime.id, watch.origin].join("|"));
  const token = hex(await crypto.subtle.digest("SHA-256", input));
  await checkTab(watch);
  active(watch);
  watch.native = chrome.runtime.connectNative("com.reflexcore.chrome_local_page");
  watch.native.onDisconnect.addListener(() => { void chrome.runtime.lastError; end(watch); });
  watch.native.onMessage.addListener(reply => {
    if (watch === current) receive(watch, reply).catch(() => end(watch));
  });
  expect(watch, "start", 8_000);
  watch.native.postMessage({ schema, operation: "start", origin: watch.origin, token,
    session: watch.session, tab: watch.tab, document: watch.document, sampled: Date.now() });
}

function next(watch) {
  if (watch.seen.size >= 16 || !watch.remaining) return end(watch, "Watch limit reached. Check the queue in Studio.");
  expect(watch, "observing");
  watch.page.postMessage("next");
  show("Watching this page. " + watch.seen.size + " sent · " + watch.remaining + " slots left in the Studio rule." +
    " Minimum " + watch.minimum + " × " + watch.filter.min_height + " px · " +
    (watch.filter.shape === "any" ? "any shape" : watch.filter.shape) +
    (watch.filter.uhd ? " · up to 4K UHD." : " · up to 8 MP.") +
    (watch.includePhotos ? "" : " PNG only. Set up collection again in Studio to include JPEG and WebP."));
}

async function receive(watch, reply) {
  active(watch);
  check(Number.isSafeInteger(reply?.remaining) && reply.remaining >= 0);
  watch.remaining = reply.remaining;
  if (watch.phase === "start") {
    check(reply.status === "ready" && watch.remaining > 0 && Number.isInteger(reply.min_width) &&
      reply.min_width > 0 && reply.min_width <= 8192);
    watch.minimum = reply.min_width;
    const filter = reply.filter ?? { min_height: 1, shape: "any", max_images: 16 };
    check(Number.isSafeInteger(filter.min_height) && filter.min_height >= 1 && filter.min_height <= 8192 &&
      Number.isSafeInteger(filter.max_images) && filter.max_images >= watch.remaining && filter.max_images <= 16 &&
      ["any", "landscape", "portrait", "square"].includes(filter.shape));
    check(filter.uhd === undefined || typeof filter.uhd === "boolean");
    watch.filter = { min_height: filter.min_height, shape: filter.shape, uhd: filter.uhd === true };
    // Omitted on hosts and saved rules that only authorize PNG.
    watch.includePhotos = reply.include_photos === true;
    expect(watch, "binding", 8_000);
    await checkTab(watch);
    active(watch);
    const [bound, extra] = await chrome.scripting.executeScript({
      target: { tabId: watch.tab, documentIds: [watch.document] }, world: "ISOLATED",
      func: inspectPngs, args: ["watch", null, watch.origin, watch.minimum, watch.includePhotos, watch.filter],
    });
    check(!extra && bound?.frameId === 0 && bound.documentId === watch.document && bound.result === true);
    return;
  }
  if (watch.phase === "submitted") {
    if (reply.status === "paused") return end(watch, "Queue paused. Resume it in Studio before watching again.");
    if (reply.status === "accepted") {
      // Wait until Rust is ready for a fresh observation. Acceptance is not
      // evidence of publication and an image can change during the download.
      expect(watch, "downloading", 45_000);
      return;
    }
    check(reply.status === "duplicate");
  } else check(watch.phase === "downloading" && reply.status === "next");
  next(watch);
}

async function submit(watch, item) {
  active(watch);
  check(watch.phase === "observing" && item && Object.keys(item).length === 4);
  expect(watch, "checking", 5_000);
  const { url, width, height, sampled } = item;
  check(typeof url === "string" && url.startsWith(watch.origin + "/") && url.length <= 480 &&
    /^\/[a-z0-9._/-]*[a-z0-9._-]\.(?:png|jpe?g|webp)$/iu.test(url.slice(watch.origin.length)) && !/[^\x21-\x7e]/u.test(url) &&
    (watch.includePhotos || /\.png$/iu.test(url)) &&
    Number.isInteger(width) && width >= watch.minimum && width <= 8192 &&
    Number.isInteger(height) && height >= watch.filter.min_height && height <= 8192 &&
    width * height <= (watch.filter.uhd ? 3840 * 2160 : 8_000_000) &&
    (watch.filter.shape === "any" || watch.filter.shape ===
      (width === height ? "square" : width > height ? "landscape" : "portrait")) &&
    watch.seen.size < 16 && !watch.seen.has(url) && Number.isSafeInteger(sampled));
  await checkTab(watch);
  active(watch);
  const age = Date.now() - sampled;
  check(age >= 0 && age < 5_000);
  watch.seen.add(url);
  expect(watch, "submitted", 8_000);
  watch.native.postMessage({ schema, operation: "png", session: watch.session, tab: watch.tab,
    document: watch.document, sampled, url, width, height });
  show("Watching this page. Sent an image address. Check the result in Studio.");
}

function control(port, request) {
  const { operation, window, tab } = request || {};
  if (!Number.isInteger(tab) || tab < 0 || !Number.isInteger(window) || window < 0 ||
      Object.keys(request).length !== 3 || !["start", "stop", "status"].includes(operation)) return;
  controls.set(port, tab);
  if (operation === "stop") end(current, stopped);
  if (operation !== "start" || current) return show(message);
  const watch = { tab, window, seen: new Set(), session: hex(crypto.getRandomValues(new Uint8Array(16))),
    expires: Date.now() + 30 * 60_000 };
  current = watch;
  watch.expiry = setTimeout(() => end(watch, "Watch expired after 30 minutes."), 30 * 60_000);
  expect(watch, "opening", 8_000);
  show("Checking the site rule…");
  start(watch).catch(() => end(watch));
}

chrome.runtime.onConnect.addListener(port => {
  const sender = port.sender;
  if (sender?.id !== chrome.runtime.id) return port.disconnect();
  if (port.name === "png-watch-control" && !sender.tab && sender.url === chrome.runtime.getURL("popup.html")) {
    port.onMessage.addListener(request => control(port, request));
    port.onDisconnect.addListener(() => controls.delete(port));
    return;
  }
  const watch = current;
  if (port.name !== "png-watch-page" || watch?.phase !== "binding" || sender.frameId !== 0 ||
      sender.documentId !== watch.document || sender.documentLifecycle !== "active" ||
      sender.origin !== watch.origin || sender.url !== watch.url || sender.tab?.id !== watch.tab ||
      sender.tab.windowId !== watch.window || sender.tab.incognito || !sender.tab.active) return port.disconnect();
  watch.page = port;
  port.onDisconnect.addListener(() => { void chrome.runtime.lastError; end(watch, stopped); });
  port.onMessage.addListener(item => submit(watch, item).catch(() => end(watch)));
  next(watch);
});

function lost(tab) {
  if (current?.tab === tab) end(current, stopped);
}
chrome.tabs.onUpdated.addListener((tab, change) => {
  if (change.url !== undefined || change.status === "loading") lost(tab);
});
chrome.tabs.onRemoved.addListener(lost);
chrome.tabs.onDetached.addListener(lost);
chrome.tabs.onReplaced.addListener((_, tab) => lost(tab));
chrome.storage.onChanged.addListener((changes, area) => {
  if (area === "local" && changes[storageKey]) end(current, stopped);
});
