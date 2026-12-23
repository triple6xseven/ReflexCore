// An isolated-world lease keeps only the exact DOM nodes in the current document.
// The popup holds the review list. Neither side persists a media address.
export function inspectPngs(action, session, origin, index, includePhotos, filter) {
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
  // This function also runs by itself in the isolated document. A watch
  // without explicit UHD approval must retain its original ceiling.
  const maxPixels = action === "watch" && filter?.uhd !== true ? 8_000_000 : 3840 * 2160;
  let unavailable = false;
  function candidate(node, batch) {
    if (!(node instanceof HTMLImageElement) || !node.isConnected || node.ownerDocument !== document ||
        !node.complete || node.isContentEditable || node.closest("form, button, select, [contenteditable]")) return null;
    const url = node.currentSrc;
    if (!url || batch?.seen.has(url) || url.length > 480 || !url.startsWith(origin + "/") ||
        !/^\/[a-z0-9._/-]*[a-z0-9._-]\.(?:png|jpe?g|webp)$/iu.test(url.slice(origin.length)) || /[^\x21-\x7e]/u.test(url) ||
        (action === "watch" && includePhotos !== true && !/\.png$/iu.test(url)) ||
        !node.naturalWidth || !node.naturalHeight ||
        !node.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) return null;
    const box = node.getBoundingClientRect();
    if (!(box.width > 0 && box.height > 0)) return null;
    let { naturalWidth: width, naturalHeight: height } = node;
    if (node.hasAttribute("srcset") || node.parentElement instanceof HTMLPictureElement) {
      // naturalWidth is density-corrected. Read only the decoded, selected image.
      // The visible rectangle excludes codec padding. No alternative URL is loaded.
      if (batch && batch.probes++ >= 32) {
        unavailable = true;
        return null;
      }
      let frame;
      try {
        frame = new VideoFrame(node, { timestamp: 0 });
        ({ width, height } = frame.visibleRect);
      } catch {
        unavailable = true;
        return null;
      } finally {
        frame?.close();
      }
    }
    if (!Number.isInteger(width) || !Number.isInteger(height) || width < 1 || height < 1 ||
        width > 8192 || height > 8192 || width * height > maxPixels) return null;
    return { width, height, url };
  }
  if (action === "watch") {
    // The isolated page gets only dimensions and shape, never the rule secret, output
    // folder, or native session. One credit from the worker admits one image.
    const port = chrome.runtime.connect({ name: "png-watch-page" });
    function matches(item) {
      if (!item || item.width < index || item.height < filter.min_height) return false;
      const shape = item.width === item.height ? "square" : item.width > item.height ? "landscape" : "portrait";
      return filter.shape === "any" || filter.shape === shape;
    }
    const seen = new Set(), imageHints = new Set(), roots = new Set(), pending = [];
    let ready = false, closed = false, timer;
    function inspect() {
      timer = undefined;
      if (closed || !ready || document.visibilityState !== "visible") return;
      if (location.origin !== origin || window !== top) return end();
      if (!pending.length && (imageHints.size || roots.size)) {
        const batch = { seen: new Set(seen), probes: 0 };
        let left = 1200;
        function consider(node) {
          left--;
          const item = candidate(node, batch);
          if (!matches(item)) return;
          pending.push(node);
          batch.seen.add(item.url);
        }
        // A load gives us the exact node. A broad mutation rescan can exhaust
        // the whole budget before reaching it on a long or infinite-scroll page.
        for (const image of imageHints) {
          consider(image);
          if (batch.seen.size >= 16) break;
        }
        imageHints.clear();
        for (const root of roots) {
          if (!left || batch.seen.size >= 16) break;
          if (!root.isConnected) continue;
          const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);
          for (let node = root; node && left > 0 && batch.seen.size < 16; node = walker.nextNode()) {
            consider(node);
          }
        }
        roots.clear();
      }
      while (pending.length) {
        const sampled = Date.now();
        const item = candidate(pending.shift());
        if (!matches(item) || seen.has(item.url)) continue;
        ready = false;
        seen.add(item.url);
        port.postMessage({ ...item, sampled });
        return;
      }
      if (imageHints.size || roots.size) schedule();
    }
    function schedule(root) {
      if (closed) return;
      if (root instanceof HTMLImageElement) {
        if (!imageHints.has(root) && imageHints.size >= 32) imageHints.delete(imageHints.values().next().value);
        imageHints.add(root);
      } else if (root instanceof Element) {
        if (roots.size >= 32) {
          roots.clear();
          roots.add(document.documentElement);
        } else roots.add(root);
      }
      if (ready && !timer && document.visibilityState === "visible") timer = setTimeout(inspect, 250);
    }
    const observer = new MutationObserver(records => {
      if (records.length > 32) return schedule(document.documentElement);
      for (const record of records) {
        if (record.type === "attributes") schedule(record.target);
        else if (record.addedNodes.length > 32) schedule(record.target);
        else for (const node of record.addedNodes) schedule(node);
      }
    });
    const loaded = event => { if (event.target instanceof HTMLImageElement) schedule(event.target); };
    const visible = () => schedule(document.documentElement);
    function end() {
      if (closed) return;
      closed = true;
      observer.disconnect();
      clearTimeout(timer);
      clearTimeout(expiry);
      document.removeEventListener("load", loaded, true);
      document.removeEventListener("visibilitychange", visible);
      window.removeEventListener("pagehide", end);
      port.disconnect();
    }
    const expiry = setTimeout(end, 30 * 60_000);
    port.onDisconnect.addListener(() => { void chrome.runtime.lastError; end(); });
    port.onMessage.addListener(command => {
      if (command !== "next" || ready || seen.size >= 16) return end();
      ready = true;
      schedule();
    });
    document.addEventListener("load", loaded, true);
    document.addEventListener("visibilitychange", visible);
    window.addEventListener("pagehide", end, { once: true });
    observer.observe(document, { childList: true, subtree: true, attributes: true,
      attributeFilter: ["src", "srcset", "sizes", "hidden", "class", "style", "width", "height", "open", "contenteditable"] });
    schedule(document.documentElement);
    return true;
  }
  if (action === "verify") {
    if (old?.session !== session || performance.now() >= old.expires) return null;
    return candidate(old.nodes[index]);
  }
  if (action !== "scan") return null;
  old?.release();
  const walker = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_ELEMENT);
  const items = [], nodes = [], batch = { seen: new Set(), probes: 0 };
  for (let visited = 0; visited < 1200 && nodes.length < 16; visited++) {
    const node = walker.nextNode();
    if (!node) break;
    const item = candidate(node, batch);
    if (!item) continue;
    batch.seen.add(item.url);
    items.push(item);
    nodes.push(node);
  }
  globalThis[name] = { session, nodes, release, expires: performance.now() + 60_000, timer: setTimeout(release, 60_000) };
  window.addEventListener("pagehide", release, { once: true });
  return { items, partial: Boolean(walker.nextNode()), unavailable };
}

export function eligiblePage(page) {
  if (!page || page.username || page.password) return false;
  if (page.protocol === "http:") return page.hostname === "127.0.0.1" && Number(page.port) >= 1024;
  return page.protocol === "https:" && !page.port && page.hostname.length <= 253 &&
    /^(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63}$/u.test(page.hostname) &&
    !page.hostname.endsWith(".localhost") && !page.hostname.endsWith(".local");
}

function watchControls(tab) {
  const start = document.getElementById("png-watch");
  const stop = document.getElementById("png-unwatch");
  const status = document.getElementById("png-watch-status");
  const port = chrome.runtime.connect({ name: "png-watch-control" });
  let closed = false;
  function send(operation) {
    if (closed) return;
    start.disabled = true;
    port.postMessage({ operation, window: tab.windowId, tab: tab.id });
  }
  start.addEventListener("click", () => send("start"));
  stop.addEventListener("click", () => send("stop"));
  document.getElementById("stop").addEventListener("click", () => send("stop"));
  port.onMessage.addListener(state => {
    start.disabled = state.active;
    stop.hidden = !state.active;
    status.textContent = state.message;
  });
  port.onDisconnect.addListener(() => {
    void chrome.runtime.lastError;
    closed = true;
    start.disabled = true;
    stop.hidden = true;
    status.textContent = "Watch status unavailable. Reopen the toolbar.";
  });
  send("status");
}

export function enablePngReview(tab, checkTarget, sendSelection) {
  const page = tab.url && new URL(tab.url);
  watchControls(tab);
  if (!eligiblePage(page)) return () => {};
  const root = document.getElementById("png-review");
  const status = document.getElementById("png-status");
  const origin = document.getElementById("png-origin");
  const scan = document.getElementById("png-scan");
  const send = document.getElementById("png-send");
  const cancel = document.getElementById("png-cancel");
  const filters = document.getElementById("png-filters");
  const width = document.getElementById("png-size");
  const height = document.getElementById("png-height");
  const shape = document.getElementById("png-shape");
  const type = document.getElementById("png-format");
  const list = document.getElementById("png-list");
  const results = document.getElementById("png-results");
  const changed = "The image changed. Scan this page again.";
  const prompt = "Review an image from this page.";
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
    filters.disabled = false;
    cancel.hidden = true;
    status.textContent = message;
  }

  function render() {
    const state = current;
    if (!state || !state.items || state.sending) return;
    results.replaceChildren();
    send.disabled = true;
    state.selected = undefined;
    if (!width.validity.valid || !height.validity.valid ||
        Number(width.value) * Number(height.value) > 3840 * 2160) {
      status.textContent = "Use whole pixels up to 8,192 per side and 8,294,400 in total (4K UHD).";
      return;
    }
    state.items.forEach((item, index) => {
      if (item.width < Number(width.value) || item.height < Number(height.value)) return;
      const orientation = item.width === item.height ? "square" : item.width > item.height ? "landscape" : "portrait";
      if (shape.value !== "any" && shape.value !== orientation) return;
      const format = /\.png$/iu.test(item.url) ? "PNG" : /\.webp$/iu.test(item.url) ? "WebP" : "JPEG";
      if (type.value !== "any" && type.value !== format) return;
      const label = document.createElement("label");
      const radio = document.createElement("input");
      radio.type = "radio";
      radio.name = "png-selection";
      radio.addEventListener("change", () => {
        if (state !== current || !radio.checked || state.sending) return;
        state.selected = index;
        send.disabled = false;
      });
      label.append(radio, format + " · " + item.width + " × " + item.height + " · " + item.url.slice(page.origin.length));
      results.append(label);
    });
    status.textContent = (results.childElementCount ? "Choose an image to send for review." :
      "No images match these filters in this scan.") + (state.partial ? " Page scan reached its limit." : "") +
      (state.unavailable ? " Some image dimensions were unavailable." : "");
  }

  filters.addEventListener("input", render);
  document.getElementById("png-clear").addEventListener("click", () => {
    width.value = height.value = "";
    shape.value = type.value = "any";
    render();
  });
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
        clear(response?.unavailable ? "Could not verify image dimensions. Try again after the page loads." :
          response?.partial ? "No eligible images in the scanned area." : "No eligible visible images on this page.");
        return;
      }
      clearTimeout(state.timer);
      state.items = response.items;
      state.partial = response.partial;
      state.unavailable = response.unavailable;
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
    scan.disabled = filters.disabled = send.disabled = true;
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
      if (state === current) clear(invalid ? changed : "No confirmation. Choose Review Chrome image in Studio and scan again.");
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
