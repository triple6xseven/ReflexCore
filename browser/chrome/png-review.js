// An isolated-world lease keeps only the exact DOM nodes in the current document.
// The popup holds the review list. Neither side persists a media address.
function inspectPngs(action, session, origin, index) {
  const name = "__reflexCorePngReviewV1";
  const old = globalThis[name];
  function release() {
    const state = globalThis[name];
    if (!state || state.session !== session) return;
    clearTimeout(state.timer);
    window.removeEventListener("pagehide", state.release);
    delete globalThis[name];
  }
  if (action === "close") {
    if (old?.session === session) old.release();
    return null;
  }
  if (window !== top || location.origin !== origin || document.visibilityState !== "visible") return null;
  function candidate(node) {
    if (!(node instanceof HTMLImageElement) || !node.isConnected || node.ownerDocument !== document ||
        !node.complete || node.isContentEditable || node.closest("form, button, select, [contenteditable]")) return null;
    const { naturalWidth: width, naturalHeight: height, currentSrc: url } = node;
    if (!url || url.length > 480 || !url.startsWith(origin + "/") ||
        !/^\/[a-z0-9._/-]+\.png$/iu.test(url.slice(origin.length)) || /[^\x21-\x7e]/u.test(url) ||
        !width || !height || width > 8192 || height > 8192 || width * height > 8_000_000 ||
        !node.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) return null;
    const box = node.getBoundingClientRect();
    return box.width > 0 && box.height > 0 ? { width, height, url } : null;
  }
  if (action === "verify") {
    if (old?.session !== session || performance.now() >= old.expires) return null;
    return candidate(old.nodes[index]);
  }
  if (action !== "scan") return null;
  old?.release();
  const walker = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_ELEMENT);
  const items = [], nodes = [], seen = new Set();
  for (let visited = 0; visited < 1200 && nodes.length < 16; visited++) {
    const node = walker.nextNode();
    if (!node) break;
    const item = candidate(node);
    if (!item || seen.has(item.url)) continue;
    seen.add(item.url);
    items.push(item);
    nodes.push(node);
  }
  globalThis[name] = { session, nodes, release, expires: performance.now() + 60_000, timer: setTimeout(release, 60_000) };
  window.addEventListener("pagehide", release, { once: true });
  return { items, partial: Boolean(walker.nextNode()) };
}

function eligiblePage(page) {
  if (!page || page.username || page.password) return false;
  if (page.protocol === "http:") return page.hostname === "127.0.0.1" && Number(page.port) >= 1024;
  return page.protocol === "https:" && !page.port && page.hostname.length <= 253 &&
    /^(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63}$/u.test(page.hostname) &&
    !page.hostname.endsWith(".localhost") && !page.hostname.endsWith(".local");
}

export function enablePngReview(tab, checkTarget, sendSelection) {
  const page = tab.url && new URL(tab.url);
  if (!eligiblePage(page)) return () => {};
  const root = document.getElementById("png-review");
  const status = document.getElementById("png-status");
  const origin = document.getElementById("png-origin");
  const scan = document.getElementById("png-scan");
  const send = document.getElementById("png-send");
  const cancel = document.getElementById("png-cancel");
  const size = document.getElementById("png-size");
  const list = document.getElementById("png-list");
  const results = document.getElementById("png-results");
  const changed = "The image changed. Scan this page again.";
  const prompt = "Review a direct PNG from this page.";
  let current;

  async function inspect(state, action, index = -1) {
    const target = { tabId: tab.id };
    if (state.id) target.documentIds = [state.id];
    else target.frameIds = [0];
    const [reply, extra] = await chrome.scripting.executeScript({
      target, world: "ISOLATED", func: inspectPngs, args: [action, state.session, page.origin, index],
    });
    if (action === "close") return;
    if (extra || reply?.frameId !== 0 || !reply.documentId || (state.id && state.id !== reply.documentId)) {
      throw new Error("Unbound document");
    }
    state.id = reply.documentId;
    if (current !== state) {
      void inspect(state, "close").catch(() => {});
      throw new Error("Review expired");
    }
    return reply.result;
  }

  function clear(message) {
    const state = current;
    current = undefined;
    if (state) {
      clearTimeout(state.timer);
      state.controller.abort();
      if (state.id) void inspect(state, "close").catch(() => {});
    }
    origin.textContent = "";
    results.replaceChildren();
    list.hidden = true;
    scan.disabled = false;
    send.disabled = true;
    size.disabled = false;
    cancel.hidden = true;
    status.textContent = message;
  }

  function render() {
    const state = current;
    if (!state || !state.items || state.sending) return;
    results.replaceChildren();
    send.disabled = true;
    state.selected = undefined;
    state.items.forEach((item, index) => {
      if (item.width < Number(size.value)) return;
      const label = document.createElement("label");
      const radio = document.createElement("input");
      radio.type = "radio";
      radio.name = "png-selection";
      radio.addEventListener("change", () => {
        if (state !== current || !radio.checked || state.sending) return;
        state.selected = index;
        send.disabled = false;
      });
      label.append(radio, item.width + " × " + item.height + " · " + item.url.slice(page.origin.length));
      results.append(label);
    });
    status.textContent = (results.childElementCount ? "Choose an image to send for review." :
      "No images match this width.") + (state.partial ? " Page scan reached its limit." : "");
  }

  size.addEventListener("change", render);
  cancel.addEventListener("click", () => clear("Review closed. Check Studio for any selection already sent."));
  scan.addEventListener("click", async () => {
    if (root.hidden || scan.disabled) return;
    clear("Scanning this page…");
    const state = { session: crypto.randomUUID(), controller: new AbortController() };
    current = state;
    scan.disabled = true;
    cancel.hidden = false;
    state.timer = setTimeout(() => clear("Page scan expired. Try again."), 8_000);
    try {
      await checkTarget(state.controller.signal);
      const response = await inspect(state, "scan");
      await checkTarget(state.controller.signal);
      if (state !== current) return;
      if (!response?.items?.length) {
        clear(response?.partial ? "No direct PNGs in the scanned area." : "No eligible visible PNGs on this page.");
        return;
      }
      clearTimeout(state.timer);
      state.items = response.items;
      state.partial = response.partial;
      state.timer = setTimeout(() => clear("Review expired. Scan this page again."), 60_000);
      origin.textContent = page.origin;
      list.hidden = false;
      scan.disabled = false;
      render();
    } catch {
      if (state === current) clear("Could not inspect this page. Reopen the toolbar to retry.");
    }
  });

  send.addEventListener("click", async () => {
    const state = current;
    if (!state || state.sending || send.disabled || !Number.isInteger(state.selected)) return;
    state.sending = true;
    scan.disabled = size.disabled = send.disabled = true;
    for (const radio of results.querySelectorAll("input")) radio.disabled = true;
    status.textContent = "Checking the selected image…";
    const { signal } = state.controller;
    const { selected, items } = state;
    const expected = items[selected];
    let invalid = false;
    async function verify() {
      const sampled = Date.now();
      const item = await inspect(state, "verify", selected);
      signal.throwIfAborted();
      if (!item || item.url !== expected.url || item.width !== expected.width || item.height !== expected.height) {
        invalid = true;
        throw new Error("Image changed");
      }
      const document = state.id.replaceAll("-", "").toLowerCase();
      if (!/^[0-9a-f]{32}$/u.test(document)) throw new Error("Missing document");
      return { window: tab.windowId, tab: tab.id, document, width: item.width, height: item.height, sampled, url: item.url };
    }
    const timer = setTimeout(() => {
      if (state === current) clear("No confirmation. Check Studio before retrying.");
    }, 8_000);
    try {
      await checkTarget(signal);
      await verify();
      await sendSelection(signal, verify);
      if (state === current) clear("Studio received the selection for review.");
    } catch {
      if (state === current) clear(invalid ? changed : "No confirmation. Start PNG review in Studio and scan again.");
    } finally {
      clearTimeout(timer);
    }
  });

  return available => {
    if (!available) clear("");
    else if (root.hidden) status.textContent = prompt;
    root.hidden = !available;
  };
}
