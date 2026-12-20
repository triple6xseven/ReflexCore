// Chrome serializes this whole function into its isolated world. No module capture.
export function disclosureRequest(request) {
  const maxElements = 1200;
  const maxPathDepth = 3;
  const maxControls = 32;
  const maxLabelNodes = 64;
  const maxRawLabel = 480;
  const maxLabel = 120;
  const stateKey = "__reflexCoreDisclosureObservationV1";
  const allowedHosts = ["127.0.0.1", "localhost", "[::1]"];
  const forbidden = "a, button, input, textarea, select, option, label, form, iframe, object, embed, " +
    "audio[controls], video[controls], [contenteditable], [tabindex], [role]";
  const hidden = "[hidden], [inert], [aria-hidden=true]";
  const { operation, url, session, id } = request ?? {};
  const pathMode = request?.pathMode === true;
  const discoveryMode = request?.discoveryMode === true;
  const empty = { complete: false, controls: [] };

  if ((discoveryMode && !pathMode) || typeof session !== "string" || !session || session.length > 128 ||
      typeof url !== "string" || location.href !== url ||
      !["http:", "https:"].includes(location.protocol) ||
      !allowedHosts.includes(location.hostname) || window.top !== window) {
    return operation === "observe" ? empty : false;
  }

  const parsed = new URL(url);
  if (parsed.username || parsed.password) return operation === "observe" ? empty : false;

  function clear(state) {
    if (globalThis[stateKey] !== state) return;
    clearTimeout(state.timer);
    window.removeEventListener("pagehide", state.pageHide);
    delete globalThis[stateKey];
  }

  function expire(state) {
    if (globalThis[stateKey] !== state) return;
    clearTimeout(state.timer);
    window.removeEventListener("pagehide", state.pageHide);
    state.invalid = true;
    state.controls = null;
    state.ancestors = [];
    // Keep only this ineligible session record. Otherwise a delayed path
    // observation could restart at the root and resolve the wrong label.
  }

  let state = globalThis[stateKey];
  if (operation === "stop") {
    if (state?.session !== session || state.url !== url ||
        state.pathMode !== pathMode || state.discoveryMode !== discoveryMode) return false;
    if (pathMode) expire(state);
    else clear(state);
    return true;
  }
  if (document.visibilityState !== "visible") return operation === "observe" ? empty : false;

  function visible(element) {
    return !element.closest(hidden) &&
      element.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true }) &&
      element.getClientRects().length > 0;
  }

  function visibleText(parent, summary) {
    if (!parent || parent.closest(hidden)) return false;
    // A display:contents wrapper has no box of its own, but can render text
    // through the nearest boxed ancestor. Do not silently drop such text.
    let boxed = parent;
    while (boxed !== summary && getComputedStyle(boxed).display === "contents") {
      const css = getComputedStyle(boxed);
      if (css.visibility !== "visible" || css.opacity === "0") return false;
      boxed = boxed.parentElement;
    }
    return visible(boxed);
  }

  function readLabel(summary) {
    const walker = document.createTreeWalker(summary, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
    let text = "";
    let count = 0;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (++count > maxLabelNodes) return { complete: false, text: "" };
      if (node.nodeType === Node.ELEMENT_NODE) {
        if (node.matches(forbidden) || node.localName === "details" || node.localName === "summary") {
          return { complete: true, text: "" };
        }
        continue;
      }
      const parent = node.parentElement;
      if (!visibleText(parent, summary)) continue;
      // Do not inspect values or clip a long match into a misleading short label.
      if (node.nodeValue.length > maxRawLabel - text.length) return { complete: false, text: "" };
      text += node.nodeValue;
    }
    if (/[\u0000-\u0008\u000e-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u.test(text)) {
      return { complete: false, text: "" };
    }
    text = text.replace(/\s+/gu, " ").trim().normalize("NFC");
    // Full labels longer than the maximum cannot equal a legal target.
    return { complete: true, text: text.length > maxLabel ? "" : text };
  }

  function scan(scope = null) {
    if (!document.documentElement) return { complete: false, controls: [] };
    const walker = document.createTreeWalker(scope ?? document.documentElement, NodeFilter.SHOW_ELEMENT);
    const controls = [];
    const branches = discoveryMode ? new Map() : null;
    let visited = 0;
    let complete = true;
    let childHint;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (++visited > maxElements) return { complete: false, controls };
      if (childHint) {
        if (childHint.summary.contains(node)) {
          if (node.matches(forbidden) || node.localName === "details" || node.localName === "summary") {
            childHint.safe = false;
          }
          continue;
        }
        if (childHint.safe) childHint.branch.hasChild = true;
        childHint = undefined;
      }
      if (node.localName !== "summary") continue;
      const details = node.parentElement;
      // Native, ungrouped disclosures only. Named groups can close siblings.
      if (!(details instanceof HTMLDetailsElement) || details.firstElementChild !== node ||
          details.hasAttribute("name") || node.closest(forbidden)) continue;
      const owner = pathMode ? (details.parentElement?.closest("details") ?? null) : null;
      if (pathMode && node.closest("[aria-disabled=true]")) continue;
      if (pathMode && owner !== scope) {
        // Discovery may only learn that an observed container has a potential
        // immediate native child, never the child's hidden label or contents.
        // Preorder guarantees its parent's accepted summary was seen first.
        const branch = branches?.get(owner);
        if (branch && !branch.hasChild && !node.closest(hidden)) {
          childHint = { branch, summary: node, safe: true };
        }
        continue;
      }
      if (!visible(node) || details.parentElement?.closest("details:not([open])")) continue;
      const label = readLabel(node);
      complete &&= label.complete;
      if (!label.text) continue;
      if (controls.length >= maxControls) return { complete: false, controls };
      const control = { summary: node, details, label: label.text, open: details.open };
      if (discoveryMode) {
        control.hasChild = false;
        branches.set(details, control);
      }
      controls.push(control);
    }
    if (childHint?.safe) childHint.branch.hasChild = true;
    return { complete, controls };
  }

  function liveControl(original, current) {
    if (!current.complete) return null;
    const key = value => value.toLowerCase();
    const matches = current.controls.filter(control => key(control.label) === key(original.label));
    const live = matches.length === 1 ? matches[0] : null;
    if (!live || live.summary !== original.summary || live.details !== original.details ||
        live.label !== original.label) return null;
    return live;
  }

  // Re-prove the path, not just the leaf. The same leaf can be moved to another
  // parent, or a previously approved ancestor can be replaced, renamed or closed.
  function scopeIsLive(state) {
    let owner = null;
    for (const original of state.ancestors) {
      const current = liveControl(original, scan(owner));
      if (!current?.open) {
        state.invalid = true;
        state.controls = null;
        return false;
      }
      owner = current.details;
    }
    return true;
  }

  function start() {
    const next = {
      session, url, pathMode, discoveryMode, controls: null, until: performance.now() + 60_000,
      openedId: null, ancestors: [], invalid: false,
    };
    next.pageHide = () => pathMode ? expire(next) : clear(next);
    next.timer = setTimeout(next.pageHide, 60_000);
    window.addEventListener("pagehide", next.pageHide, { once: true });
    globalThis[stateKey] = next;
    return next;
  }

  function hasTime(state) {
    if (performance.now() < state.until) return true;
    if (pathMode) expire(state);
    else clear(state);
    return false;
  }

  function liveState(state) {
    return state?.session === session && state.url === url && state.pathMode === pathMode &&
      state.discoveryMode === discoveryMode && !state.invalid && hasTime(state) && (!pathMode || scopeIsLive(state));
  }

  function scopeOf(state) {
    return pathMode ? (state.ancestors.at(-1)?.details ?? null) : null;
  }

  if (operation === "begin") {
    if (!pathMode || state?.session === session) return false;
    if (state) clear(state);
    start();
    return true;
  }

  if (operation === "observe") {
    // A delayed path observation never starts a new root run, even if a
    // different popup replaced this session after an advance.
    if (!pathMode) {
      if (state) clear(state);
      state = start();
    }
    // A repeat observation at the same stage cannot replenish its write budget.
    // Only advance consumes an existing stage and permits a fresh observation.
    if (!liveState(state) || state.controls !== null) return empty;
    const current = scan(scopeOf(state));
    if (!current.complete) {
      if (pathMode) state.invalid = true;
      return empty;
    }
    if (!hasTime(state)) return empty;
    state.controls = current.controls.map(control => ({ ...control, id: crypto.randomUUID() }));
    state.openedId = null;
    return {
      complete: true,
      controls: state.controls.map(({ id, label, open, hasChild }) =>
        discoveryMode ? { id, label, open, hasChild } : { id, label, open }),
    };
  }

  if (operation !== "open" && operation !== "verify" && (!pathMode || operation !== "advance")) return false;
  if (!liveState(state) || !state.controls) return false;

  const original = typeof id === "string" && state.controls.find(control => control.id === id);
  if (!original) return false;
  const current = scan(scopeOf(state));
  const live = liveControl(original, current);
  if (!live || !hasTime(state)) return false;

  if (operation === "verify" || operation === "advance") {
    if (!live.open || (state.openedId !== id && !(state.openedId === null && original.open))) return false;
    if (operation === "verify") return true;
    // At most three observations in a path: root, child, grandchild.
    if (state.ancestors.length >= maxPathDepth - 1 ||
        (discoveryMode && (!original.hasChild || !live.hasChild))) return false;
    state.ancestors.push(original);
    state.controls = null;
    state.openedId = null;
    return true;
  }
  if (state.openedId !== null || original.open || live.open ||
      current.controls.length !== state.controls.length ||
      current.controls.some((control, index) => {
        const previous = state.controls[index];
        return control.summary !== previous.summary || control.details !== previous.details ||
          control.label !== previous.label || control.open !== previous.open ||
          (discoveryMode && control.hasChild !== previous.hasChild);
      }) || !hasTime(state)) return false;

  // Direct native state change: no click handler, link navigation or form submission.
  live.details.open = true;
  state.openedId = id;
  return true;
}
