// Chrome serializes this function for injection into the extension's isolated world.
export function pageRequest(request) {
  const maxItems = 16;
  const maxLabel = 100;
  const maxElements = 1200;
  const outline = "rgb(11, 109, 238)";
  const stateKey = "__reflexCoreLocalPageObservationV1";
  const { operation, session, url, heading } = request;

  function visible(element) {
    return element.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true }) &&
      element.getClientRects().length > 0;
  }

  function label(element) {
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    let value = "";
    let complete = false;
    for (let count = 0; count < 48; count++) {
      const node = walker.nextNode();
      if (!node) {
        complete = true;
        break;
      }
      const parent = node.parentElement;
      if (!parent.closest("input, textarea, select, option, button, [contenteditable]") &&
          parent.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) {
        const remaining = maxLabel - value.length;
        value += node.nodeValue.slice(0, remaining);
        if (node.nodeValue.length > remaining) break;
      }
    }
    return { text: value.replace(/\s+/gu, " ").trim(), complete };
  }

  function scan() {
    const headings = [];
    const links = [];
    const walker = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_ELEMENT);
    let complete = false;
    let exactHeadings = true;
    let omitted = false;
    for (let count = 0; count < maxElements; count++) {
      const element = walker.nextNode();
      if (!element) {
        complete = !omitted;
        break;
      }
      const tag = element.tagName;
      const isHeading = /^H[1-6]$/u.test(tag);
      const isLink = tag === "A" && element.hasAttribute("href");
      if (!isHeading && !isLink) continue;
      const items = isHeading ? headings : links;
      if ((omitted && items.length === maxItems) || !visible(element)) continue;
      const { text, complete: exact } = label(element);
      if (isHeading && !exact) exactHeadings = false;
      if (!text) continue;
      // Each list has a separate display budget. Keep walking for the other
      // category, but never promote a clipped observation to exact evidence.
      if (items.length === maxItems) omitted = true;
      else items.push({ element, text });
      if (omitted && headings.length === maxItems && links.length === maxItems) break;
    }
    return { headings, links, complete, exactHeadings };
  }

  function stop(state) {
    state.animation?.cancel();
    clearTimeout(state.timer);
    window.removeEventListener("pagehide", state.pageHide);
    delete globalThis[stateKey];
  }

  if (location.protocol !== "http:" || location.hostname !== "127.0.0.1" ||
      window.top !== window) {
    throw new Error("Document changed");
  }

  let state = globalThis[stateKey];
  if (operation === "stop") {
    if (state?.session === session) stop(state);
    return true;
  }
  if (location.href !== url || document.visibilityState !== "visible") {
    throw new Error("Document changed or became hidden");
  }

  if (operation === "observe") {
    if (state) stop(state);
    const { headings, links, complete, exactHeadings } = scan();
    state = { session, headings, expires: performance.now() + 60_000 };
    state.pageHide = () => stop(state);
    state.timer = setTimeout(() => stop(state), 60_000);
    window.addEventListener("pagehide", state.pageHide, { once: true });
    globalThis[stateKey] = state;
    return { headings: headings.map(item => item.text), links: links.map(item => item.text), complete, exactHeadings };
  }

  if (state?.session !== session || performance.now() >= state.expires) {
    throw new Error("Observation expired");
  }
  const picked = Number.isInteger(heading) ? state.headings[heading] : undefined;
  if (!picked?.element.isConnected || !visible(picked.element) || label(picked.element).text !== picked.text) {
    throw new Error("Heading changed");
  }

  if (operation === "check-exact" || operation === "highlight-exact" || operation === "verify-exact") {
    const current = scan();
    const matches = current.headings.filter(item => item.text.toLowerCase() === picked.text.toLowerCase());
    if (!current.complete || !current.exactHeadings || matches.length !== 1 || matches[0].element !== picked.element) {
      return false;
    }
    if (operation === "check-exact") return true;
  }

  if (operation === "highlight" || operation === "highlight-exact") {
    state.animation?.cancel();
    const before = getComputedStyle(picked.element);
    if (before.outlineColor === outline && before.outlineStyle === "solid" && before.outlineWidth === "3px") {
      return false;
    }
    const style = { outline: "3px solid #0b6dee", outlineOffset: "2px" };
    state.animation = picked.element.animate([style, style], { duration: 5000 });
    return true;
  }
  if (operation === "verify" || operation === "verify-exact") {
    const style = getComputedStyle(picked.element);
    return state.animation?.effect?.target === picked.element && state.animation.playState === "running" &&
      style.outlineColor === outline && style.outlineStyle === "solid" && style.outlineWidth === "3px";
  }
  throw new Error("Unknown page operation");
}
