// Chrome serializes this whole function into its isolated world. No module capture.
export function disclosureRequest(request) {
  const maxElements = 1200;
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
  const empty = { complete: false, controls: [] };

  if (typeof session !== "string" || !session || session.length > 128 ||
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

  let state = globalThis[stateKey];
  if (operation === "stop") {
    if (state?.session !== session || state.url !== url) return false;
    clear(state);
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

  function scan() {
    if (!document.documentElement) return { complete: false, controls: [] };
    const walker = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_ELEMENT);
    const controls = [];
    let visited = 0;
    let complete = true;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (++visited > maxElements) return { complete: false, controls };
      if (node.localName !== "summary" || !visible(node)) continue;
      const details = node.parentElement;
      // Native, ungrouped disclosures only. Named groups can close siblings.
      if (!(details instanceof HTMLDetailsElement) || details.firstElementChild !== node ||
          details.hasAttribute("name") || node.closest(forbidden) ||
          details.parentElement?.closest("details:not([open])")) continue;
      const label = readLabel(node);
      complete &&= label.complete;
      if (!label.text) continue;
      if (controls.length >= maxControls) return { complete: false, controls };
      controls.push({ summary: node, details, label: label.text, open: details.open });
    }
    return { complete, controls };
  }

  if (operation === "observe") {
    if (state) clear(state);
    const current = scan();
    if (!current.complete) return empty;
    const controls = current.controls.map(control => ({ ...control, id: crypto.randomUUID() }));
    state = { session, url, controls, until: performance.now() + 60_000, openedId: null };
    state.pageHide = () => clear(state);
    state.timer = setTimeout(state.pageHide, 60_000);
    window.addEventListener("pagehide", state.pageHide, { once: true });
    globalThis[stateKey] = state;
    return {
      complete: true,
      controls: controls.map(({ id, label, open }) => ({ id, label, open })),
    };
  }

  if (operation !== "open" && operation !== "verify") return false;
  if (!state || state.session !== session || state.url !== url) return false;
  if (performance.now() >= state.until) {
    clear(state);
    return false;
  }

  const original = typeof id === "string" && state.controls.find(control => control.id === id);
  if (!original) return false;
  const current = scan();
  if (!current.complete) return false;
  const key = value => value.toLowerCase();
  const matches = current.controls.filter(control => key(control.label) === key(original.label));
  const live = matches.length === 1 ? matches[0] : null;
  if (live?.summary !== original.summary || live.details !== original.details ||
      live.label !== original.label) return false;

  if (operation === "verify") return live.open && (state.openedId === id || (state.openedId === null && original.open));
  if (state.openedId !== null || original.open || live.open ||
      current.controls.length !== state.controls.length ||
      current.controls.some((control, index) => {
        const previous = state.controls[index];
        return control.summary !== previous.summary || control.details !== previous.details ||
          control.label !== previous.label || control.open !== previous.open;
      })) return false;

  // Direct native state change: no click handler, link navigation or form submission.
  live.details.open = true;
  state.openedId = id;
  return true;
}
