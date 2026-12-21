import { enablePngReview } from "./png-review.js";

const schema = "reflexcore.browser.v1";
const storageKey = "studioWindowKey";
const hex32 = /^[a-f0-9]{32}$/u;
const encode = value => new TextEncoder().encode(value);
const hex = bytes => Array.from(new Uint8Array(bytes), byte => byte.toString(16).padStart(2, "0")).join("");

function requireCheck(valid) {
  if (!valid) throw new Error("Unconfirmed browser observation");
}

// Chrome injects only this function into the visible top document. No URL, label,
// form value, file body or image bytes are requested from the page.
function measureMedia() {
  if (window !== top || document.visibilityState !== "visible" ||
      !(location.protocol === "https:" || (location.protocol === "http:" && location.hostname === "127.0.0.1"))) {
    return null;
  }
  const counts = { images: 0, videos: 0, width: 0, height: 0, partial: 0 };
  const walk = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_ELEMENT);
  for (let visited = 0; visited < 1200; visited++) {
    const element = walk.nextNode();
    if (!element) return counts;
    const image = element instanceof HTMLImageElement && element.complete && element.naturalWidth && element.naturalHeight;
    const video = element instanceof HTMLVideoElement && element.readyState >= 1 && element.videoWidth && element.videoHeight;
    if ((!image && !video) || element.closest("form, input, textarea, select, option, button, [contenteditable]") ||
        !element.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) continue;
    const box = element.getBoundingClientRect();
    if (!(box.width > 0 && box.height > 0)) continue;
    if (video) {
      counts.videos++;
      continue;
    }
    const { naturalWidth: width, naturalHeight: height } = element;
    if (width > 100_000 || height > 100_000) {
      counts.partial = 1;
      continue;
    }
    counts.images++;
    if (width * height > counts.width * counts.height) {
      counts.width = width;
      counts.height = height;
    }
  }
  if (walk.nextNode()) counts.partial = 1;
  return counts;
}

async function pageCounts(tabId) {
  const [result, extra] = await chrome.scripting.executeScript({
    target: { tabId, frameIds: [0] }, world: "ISOLATED", func: measureMedia,
  });
  const document = result?.documentId?.replaceAll("-", "").toLowerCase();
  requireCheck(!extra && result?.frameId === 0 && result.result && hex32.test(document));
  const { images, videos, width, height, partial } = result.result;
  return { images, videos, width, height, partial, document };
}

function exchange(port, request, signal) {
  return new Promise((resolve, reject) => {
    signal.throwIfAborted();
    function finish() {
      signal.removeEventListener("abort", fail);
      port.onDisconnect.removeListener(fail);
      port.onMessage.removeListener(receive);
    }
    function fail() {
      void chrome.runtime.lastError;
      finish();
      reject(new Error("Studio did not reply"));
    }
    function receive(message) {
      finish();
      resolve(message);
    }
    signal.addEventListener("abort", fail, { once: true });
    port.onDisconnect.addListener(fail);
    port.onMessage.addListener(receive);
    try {
      port.postMessage(request);
    } catch {
      fail();
    }
  });
}

async function windowFields(target, media, signal) {
  const sampled = Date.now();
  const window = target.windowId, tab = target.id;
  const inventory = await chrome.runtime.sendMessage({ operation: "window-counts", window, tab });
  requireCheck(inventory && Number.isInteger(inventory.total) && inventory.total > 0 && inventory.total <= 10_000);
  const { total, pinned, audible, discarded, grouped } = inventory;
  signal.throwIfAborted();
  const { images, videos, width, height, partial, document } = media ? await pageCounts(tab) :
    { images: 0, videos: 0, width: 0, height: 0, partial: 0, document: "-" };
  return { window, tab, total, pinned, audible, discarded, grouped, images, videos, width, height, partial, document, sampled };
}

async function checkTarget(target, signal) {
  signal.throwIfAborted();
  const current = await chrome.tabs.get(target.id);
  requireCheck(current.windowId === target.windowId && current.active && !current.incognito &&
    current.status === "complete" && !current.pendingUrl && current.url === target.url);
  signal.throwIfAborted();
}

async function sendObservation(key, target, signal, operation, observe) {
  const selecting = operation === "select_png";
  requireCheck((selecting || operation === "observe") && typeof key === "string" && hex32.test(key));
  const channel = hex(await crypto.subtle.digest("SHA-256", encode(schema + "|" + key))).slice(0, 32);
  const mac = await crypto.subtle.importKey("raw", encode(key), { name: "HMAC", hash: "SHA-256" }, false, ["sign", "verify"]);
  const challenge = hex(crypto.getRandomValues(new Uint8Array(16)));
  const extension = chrome.runtime.id;
  const message = (role, request, fields = []) => encode([role, channel, challenge, extension, request, ...fields].join("|"));
  async function checkProof(reply, role, request, size) {
    requireCheck(reply?.schema === schema && reply.request === request && Object.keys(reply).length === size &&
      typeof reply.proof === "string" && /^[a-f0-9]{64}$/u.test(reply.proof));
    const signature = Uint8Array.from(reply.proof.match(/../gu), pair => parseInt(pair, 16));
    requireCheck(await crypto.subtle.verify("HMAC", mac, signature, message(role, request)));
    signal.throwIfAborted();
  }
  await checkTarget(target, signal);
  const port = chrome.runtime.connectNative("com.reflexcore.chrome_local_page");
  const disconnect = () => port.disconnect();
  signal.addEventListener("abort", disconnect, { once: true });
  try {
    const hello = await exchange(port, { schema, operation: "connect", channel, challenge, extension }, signal);
    const request = hello?.request;
    requireCheck(typeof request === "string" && hex32.test(request));
    await checkProof(hello, selecting ? "select-png" : "studio", request, 3);
    await checkTarget(target, signal);
    const fields = await observe();
    const proof = hex(await crypto.subtle.sign("HMAC", mac, message(operation, request, Object.values(fields))));
    await checkTarget(target, signal);
    const reply = await exchange(port, { schema, operation, request, ...fields, proof }, signal);
    await checkProof(reply, selecting ? "selected" : "accepted", request, 4);
    requireCheck(reply.accepted === true);
    await checkTarget(target, signal);
    return fields;
  } finally {
    signal.removeEventListener("abort", disconnect);
    disconnect();
  }
}

export function enableWindowCheck(tab) {
  const code = document.getElementById("browser-code");
  const media = document.getElementById("browser-media");
  const status = document.getElementById("browser-status");
  const result = document.getElementById("browser-result");
  const send = document.getElementById("browser-send");
  const cancel = document.getElementById("browser-cancel");
  const forget = document.getElementById("browser-forget");
  const form = document.getElementById("browser-form");
  const url = tab.url && new URL(tab.url);
  const canMeasure = url && !url.username && !url.password &&
    (url.protocol === "https:" || (url.protocol === "http:" && url.hostname === "127.0.0.1"));
  const prompt = "Enter the pairing key from Studio.";
  let remembered;
  let pending;
  let closed = false;
  const review = enablePngReview(tab, signal => checkTarget(tab, signal),
    (signal, observe) => sendObservation(remembered, tab, signal, "select_png", observe));
  function show(message) {
    if (closed) return;
    code.disabled = Boolean(remembered || pending);
    document.getElementById("browser-key").hidden = Boolean(remembered);
    media.disabled = !canMeasure || Boolean(pending);
    send.disabled = Boolean(pending);
    cancel.hidden = !pending;
    forget.hidden = !remembered || Boolean(pending);
    status.textContent = message;
    review(Boolean(remembered && !pending));
  }
  function stop() {
    closed = true;
    document.getElementById("stop").disabled = true;
    review(false);
    pending?.abort();
    remembered = undefined;
    code.value = "";
    form.hidden = true;
    result.hidden = true;
    status.textContent = "Check closed. Reopen the toolbar to start another.";
  }
  document.getElementById("browser-check").hidden = false;
  document.getElementById("stop").disabled = false;
  document.getElementById("stop").addEventListener("click", stop);
  window.addEventListener("pagehide", stop, { once: true });
  chrome.tabs.onUpdated.addListener((id, change) => {
    if (id === tab.id && (change.status === "loading" || change.url !== undefined)) stop();
  });
  chrome.tabs.onActivated.addListener(info => {
    if (info.windowId === tab.windowId && info.tabId !== tab.id) stop();
  });
  chrome.tabs.onRemoved.addListener(id => { if (id === tab.id) stop(); });
  chrome.tabs.onDetached.addListener(id => { if (id === tab.id) stop(); });
  chrome.tabs.onReplaced.addListener((_, id) => { if (id === tab.id) stop(); });
  cancel.addEventListener("click", () => pending?.abort());
  forget.addEventListener("click", async () => {
    if (closed || pending || !remembered) return;
    send.disabled = true;
    forget.disabled = true;
    review(false);
    result.hidden = true;
    try {
      await chrome.storage.local.remove(storageKey);
      remembered = undefined;
      media.checked = false;
      show(prompt);
    } catch {
      show("Could not forget the key. Try again.");
    } finally {
      forget.disabled = false;
    }
  });
  form.addEventListener("submit", async event => {
    event.preventDefault();
    if (closed || pending || send.disabled) return;
    const key = remembered || code.value.toLowerCase();
    if (!hex32.test(key)) return;
    const includeMedia = canMeasure && media.checked;
    code.value = "";
    media.checked = false;
    result.hidden = true;
    pending = new AbortController();
    const { signal } = pending;
    const timer = setTimeout(() => pending.abort(), 8_000);
    show("Connecting to Studio…");
    let message;
    try {
      // Some browser API calls (e.g. a busy renderer) cannot be aborted.
      // Let the operator exit while their eventual replies are discarded.
      const counts = await Promise.race([
        sendObservation(key, tab, signal, "observe", () => windowFields(tab, includeMedia, signal)),
        new Promise((_, reject) => signal.addEventListener("abort", () => reject(signal.reason), { once: true })),
      ]);
      signal.throwIfAborted();
      clearTimeout(timer);
      cancel.hidden = true;
      message = "Window summary verified by Studio.";
      result.textContent = [
        counts.total + " tabs", counts.pinned + " pinned", counts.audible + " audible",
        counts.discarded + " discarded", counts.grouped + " grouped",
      ].join(" · ");
      if (includeMedia) {
        result.textContent += ". " + counts.images + " images · " + counts.videos + " videos";
        if (counts.width) result.textContent += " · largest image " + counts.width + " × " + counts.height + " CSS px";
        if (counts.partial) result.textContent += " (partial scan)";
      }
      result.hidden = false;
      if (!remembered) {
        try {
          await chrome.storage.local.set({ [storageKey]: key });
          remembered = key;
        } catch {
          message = "Studio verified this summary but the key was not saved.";
        }
      }
    } catch {
      message = pending.signal.aborted ? "Check cancelled or expired. No confirmation." :
        "Studio unavailable. Check the pairing key and start a window check.";
    } finally {
      clearTimeout(timer);
      pending = undefined;
      show(message);
    }
  });
  async function load() {
    await chrome.storage.local.setAccessLevel({ accessLevel: "TRUSTED_CONTEXTS" });
    const key = (await chrome.storage.local.get(storageKey))[storageKey];
    if (closed) return;
    if (typeof key === "string" && hex32.test(key)) remembered = key;
    show(remembered ? "Paired. Waiting for your approval." : prompt);
  }
  chrome.storage.onChanged.addListener((changes, area) => {
    if (area === "local" && remembered && !forget.disabled && changes[storageKey]?.oldValue === remembered &&
        changes[storageKey].newValue !== remembered) stop();
  });
  load().catch(() => {
    form.hidden = true;
    status.textContent = "Profile storage unavailable. Reopen the toolbar to retry.";
  });
}
