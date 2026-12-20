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
  const { operation, url, session, id, goal } = request ?? {};
  const pathMode = request?.pathMode === true;
  const discoveryMode = request?.discoveryMode === true;
  const empty = { complete: false, controls: [] };
  const unavailable = () => operation === "observe" ? empty :
    operation === "locate-visible" ? { status: "unconfirmed" } : false;

  if ((discoveryMode && !pathMode) || typeof session !== "string" || !session || session.length > 128 ||
      typeof url !== "string" || location.href !== url ||
      !["http:", "https:"].includes(location.protocol) ||
      !allowedHosts.includes(location.hostname) || window.top !== window) {
    return unavailable();
  }

  const parsed = new URL(url);
  if (parsed.username || parsed.password) return unavailable();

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
    state.visibleMatch = null;
    state.absentNeedle = null;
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
  if (document.visibilityState !== "visible") return unavailable();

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

  function nativeDetails(node) {
    if (node.localName !== "summary") return null;
    const details = node.parentElement;
    // Grouped native details can close their peers, so they are not actionable.
    return details instanceof HTMLDetailsElement && details.firstElementChild === node &&
      !details.hasAttribute("name") && !node.closest(forbidden) ? details : null;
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
      const details = nativeDetails(node);
      if (!details) continue;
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

  function exactGoal(value) {
    return typeof value === "string" && value.length <= maxLabel &&
      !/[\u0000-\u0008\u000e-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u.test(value)
      ? value.trim().replace(/\s+/gu, " ").normalize("NFC").toLowerCase() : "";
  }

  function scanVisible(needle) {
    if (!document.documentElement) return { status: "incomplete" };
    const seen = new Map();
    const walker = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_ELEMENT);
    let visited = 0;
    let match = null;
    let matches = 0;
    let overDepth = false;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (++visited > maxElements) return { status: "incomplete" };
      const details = nativeDetails(node);
      if (!details || node.closest("[aria-disabled=true]") || !visible(node)) continue;
      const owner = details.parentElement?.closest("details") ?? null;
      const parent = owner ? seen.get(owner) : null;
      // This second check rejects collapsed (and unsupported) scopes before
      // any attempt to read their labels, even if a browser reports a CSS box.
      if (owner && !parent?.open) continue;
      const label = readLabel(node);
      // An unsupported label on a visibly open native ancestor leaves
      // its visible descendants' eligibility unproved. Never claim absence
      // or uniqueness by silently dropping that subtree.
      if (!label.complete || (details.open && !label.text)) return { status: "incomplete" };
      if (!label.text) continue;
      if (seen.size >= maxControls) return { status: "incomplete" };
      const control = {
        summary: node, details, label: label.text, open: details.open,
        parent, depth: (parent?.depth ?? 0) + 1,
      };
      seen.set(details, control);
      if (label.text.toLowerCase() !== needle) continue;
      matches++;
      if (control.depth > maxPathDepth) overDepth = true;
      else match = control;
    }
    if (overDepth) return { status: "incomplete" };
    if (matches > 1) return { status: "ambiguous" };
    return match ? { status: "found", match } : { status: "absent" };
  }

  function sameVisibleLineage(previous, live) {
    while (previous && live) {
      if (previous.details !== live.details || previous.summary !== live.summary ||
          previous.label !== live.label || previous.depth !== live.depth) return false;
      previous = previous.parent;
      live = live.parent;
    }
    return !previous && !live;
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
      openedId: null, ancestors: [], invalid: false, preflightStatus: null, visibleMatch: null,
      absentNeedle: null, fallbackMutated: false,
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

  function fallbackIsFresh(state) {
    if (!state.absentNeedle || state.fallbackMutated) return true;
    // A read-only advance into an already-open scope cannot reveal labels.
    // Re-prove global absence until the first scoped write; after that, new
    // labels are expected and are only evaluated inside the bound route.
    if (scanVisible(state.absentNeedle).status === "absent" && hasTime(state)) return true;
    expire(state);
    return false;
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

  if (operation === "locate-visible") {
    if (!discoveryMode || !liveState(state) || state.preflightStatus !== null) return unavailable();
    // Baseline callers may omit preflight, but must not switch an existing
    // scoped run to a second independent search.
    state.preflightStatus = "unconfirmed";
    if (state.controls !== null || state.ancestors.length || state.openedId !== null) return unavailable();
    const needle = exactGoal(goal);
    if (!needle) return unavailable();
    const { status, match } = scanVisible(needle);
    if (!hasTime(state)) return unavailable();
    state.preflightStatus = status;
    if (status === "absent") state.absentNeedle = needle;
    if (status !== "found") return { status };
    const ref = crypto.randomUUID();
    state.visibleMatch = { id: ref, match, needle, opened: false };
    return { status, id: ref, open: match.open, depth: match.depth };
  }

  if (operation === "open-visible" || operation === "verify-visible") {
    if (!discoveryMode || !liveState(state) || state.preflightStatus !== "found") return false;
    const bound = state.visibleMatch;
    if (!bound || bound.id !== id) return false;
    const { status, match: live } = scanVisible(bound.needle);
    if (status !== "found" || !sameVisibleLineage(bound.match, live) || !hasTime(state)) return false;
    if (operation === "verify-visible") return live.open && (bound.match.open || bound.opened);
    if (bound.opened || bound.match.open || live.open || !hasTime(state)) return false;
    // Same native, one-write actuator: no navigation, click or arbitrary code.
    live.details.open = true;
    bound.opened = true;
    return true;
  }

  if (discoveryMode && state?.preflightStatus && state.preflightStatus !== "absent") return unavailable();

  if (operation === "observe") {
    // A delayed path observation never starts a new root run, even if a
    // different popup replaced this session after an advance.
    if (!pathMode) {
      if (state) clear(state);
      state = start();
    }
    // A repeat observation at the same stage cannot replenish its write budget.
    // Only advance consumes an existing stage and permits a fresh observation.
    if (!liveState(state) || state.controls !== null || !fallbackIsFresh(state)) return empty;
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
  if (!fallbackIsFresh(state)) return false;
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
  state.fallbackMutated = true;
  return true;
}
