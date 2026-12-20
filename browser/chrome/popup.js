import { disclosureRequest } from "./disclosure-document.js";
import { runDisclosureDiscovery, runDisclosureGoal, runDisclosurePath } from "./disclosure-policy.js";
import { pageRequest } from "./document.js";
import { enableWindowCheck } from "./window-check.js";

const status = document.getElementById("status");
const results = document.getElementById("results");
const headings = document.getElementById("headings");
const links = document.getElementById("links");
const filter = document.getElementById("filter");
const stop = document.getElementById("stop");
const disclosureForm = document.getElementById("disclosure-form");
const disclosureGoal = document.getElementById("disclosure-goal");
const disclosureMode = document.getElementById("disclosure-mode");
const disclosurePathFields = document.getElementById("disclosure-path-fields");
const disclosureDiscoveryNote = document.getElementById("disclosure-discovery-note");
const disclosureChild = document.getElementById("disclosure-child");
const disclosureGrandchild = document.getElementById("disclosure-grandchild");
const disclosureRun = document.getElementById("disclosure-run");
const disclosureStatus = document.getElementById("disclosure-status");
const studioForm = document.getElementById("studio-form");
const pairingCode = document.getElementById("pairing-code");
const studioRun = document.getElementById("studio-run");

const studioHost = "com.reflexcore.chrome_local_page";
const studioSchema = "reflexcore.chrome.heading.v1";

let target;
let inspection;
let active = true;
let pending = false;
let expiry;
let studioSession;
let disclosureSession;

async function execute(target, operation, heading) {
  const tabTarget = { tabId: target.tabId };
  if (target.documentId) tabTarget.documentIds = [target.documentId];
  else tabTarget.frameIds = [0];
  const [reply, extra] = await chrome.scripting.executeScript({
    target: tabTarget,
    world: "ISOLATED",
    func: pageRequest,
    args: [{ operation, heading: heading ?? null, session: target.session, url: target.url }],
  });
  const result = reply?.result;
  const validResult = operation === "observe"
    ? validLabels(result?.headings) && validLabels(result.links) && typeof result.complete === "boolean" &&
      typeof result.exactHeadings === "boolean"
    : typeof result === "boolean";
  if (extra || reply?.frameId !== 0 || !reply.documentId || !validResult ||
      (target.documentId && target.documentId !== reply.documentId)) {
    throw new Error("Document binding unavailable");
  }
  return reply;
}

function validLabels(labels) {
  return Array.isArray(labels) && labels.length <= 16 &&
    labels.every(label => typeof label === "string" && label.length > 0 && label.length <= 100);
}

function disconnectStudio(session) {
  if (studioSession === session) studioSession = undefined;
  session.cancellation.abort();
  if (!session.disconnected) session.port.disconnect();
}

function end(message) {
  if (!active) return;
  active = false;
  clearTimeout(expiry);
  if (studioSession) disconnectStudio(studioSession);
  const disclosureInterrupted = disclosureSession?.openRequested;
  if (disclosureSession) stopDisclosure(disclosureSession);
  disclosureGoal.value = "";
  disclosureChild.value = "";
  disclosureGrandchild.value = "";
  disclosureMode.value = "single";
  syncDisclosureForm();
  disclosureStatus.textContent = "";
  results.hidden = true;
  headings.replaceChildren();
  links.replaceChildren();
  filter.value = "";
  pairingCode.value = "";
  inspection = undefined;
  // Stop also controls the window check, which can outlive a heading observation.
  stop.disabled = document.getElementById("browser-check").hidden;
  status.textContent = disclosureInterrupted ? message + " A section may have changed; check the page." : message;
  if (target?.documentId) execute(target, "stop").catch(() => {});
}

function setPending(value) {
  pending = value;
  studioRun.disabled = value;
  pairingCode.disabled = value;
  syncDisclosureForm();
  if (active) renderHeadings();
}

function showObservation(result) {
  inspection = result;
  links.replaceChildren(...inspection.links.map(label => {
    const row = document.createElement("li");
    row.textContent = label;
    return row;
  }));
  document.getElementById("links-panel").hidden = inspection.links.length === 0;
  renderHeadings();
}

function renderHeadings() {
  const query = filter.value.trim().toLowerCase();
  const items = inspection.headings.flatMap((heading, index) => {
    if (!heading.toLowerCase().includes(query)) return [];
    const row = document.createElement("li");
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = heading;
    button.title = "Highlight this heading";
    button.disabled = pending;
    button.addEventListener("click", () => highlight(index));
    row.append(button);
    return [row];
  });
  if (items.length === 0) {
    const empty = document.createElement("li");
    empty.textContent = "No matching headings.";
    items.push(empty);
  }
  headings.replaceChildren(...items);
}

async function currentTab(expectedWindowId) {
  const tab = await chrome.tabs.get(target.tabId);
  if (!active) return false;
  if (!tab.active || tab.status !== "complete" || tab.pendingUrl || tab.url !== target.url ||
      (expectedWindowId !== undefined && tab.windowId !== expectedWindowId)) {
    end("The tab changed. Open the extension again to continue.");
    return false;
  }
  return true;
}

function syncDisclosureForm() {
  const locked = !active || pending;
  const nested = disclosureMode.value === "nested";
  disclosureMode.disabled = locked;
  disclosureRun.disabled = locked;
  disclosureGoal.disabled = locked;
  disclosurePathFields.hidden = !nested;
  disclosureDiscoveryNote.hidden = disclosureMode.value !== "discovery";
  disclosureChild.required = nested;
  disclosureChild.disabled = locked || !nested;
  disclosureGrandchild.disabled = locked || !nested;
}

const disclosureMessages = {
  opened: "Opened the section and verified its state.",
  already_open: "The section was already open; its state was verified.",
  not_found: "No available section has that label.",
  ambiguous: "More than one section has that label. Nothing changed.",
  incomplete: "The page scan was incomplete. Nothing changed.",
  invalid_goal: "Enter the exact visible section label (up to 120 characters).",
  unconfirmed: "The section's final state could not be verified.",
};

function disclosurePathMessage(result, run) {
  const total = run.segments.length;
  if (result.status === "opened" || result.status === "already_open") {
    const suffix = result.status === "already_open" ? " The sections were already open." : "";
    return `Verified all ${total} sections in the path.` + suffix;
  }
  const problem = {
    not_found: "No available section has the next label.",
    ambiguous: "More than one section has the next label.",
    incomplete: "Could not fully inspect this part of the path.",
    invalid_goal: "Enter 2 or 3 exact labels (up to 120 characters each).",
    unconfirmed: "The next section or its scope could not be verified.",
  }[result.status] ?? disclosureMessages.unconfirmed;
  const verified = result.verified ?? 0;
  const progress = result.status === "invalid_goal" ? "" : `Verified ${verified} of ${total} sections. `;
  const effects = run.openRequested ? " Sections may have opened; no changes were undone." : "";
  return progress + problem + effects;
}

function disclosureDiscoveryMessage(result, run) {
  if (result.targetVerified === true) {
    return "Found and verified the requested section." +
      (result.status === "already_open" ? " It was already open." : "");
  }
  const problem = {
    not_found: "No available section has that label within the search limit.",
    ambiguous: "Stopped: more than one section could match or continue the search.",
    incomplete: "Could not fully inspect this part of the page.",
    invalid_goal: disclosureMessages.invalid_goal,
    unconfirmed: "The requested section could not be verified.",
  }[result.status] ?? disclosureMessages.unconfirmed;
  const progress = result.verified > 0
    ? ` Verified ${result.verified} ${result.verified === 1 ? "section" : "sections"} on the way.` : "";
  const effects = run.openRequested ? " Sections may have opened; no changes were undone." : "";
  return problem + progress + effects;
}

async function executeDisclosure(run, operation, id, label) {
  const [reply, extra] = await chrome.scripting.executeScript({
    target: { tabId: run.tabId, documentIds: [run.documentId] },
    world: "ISOLATED",
    func: disclosureRequest,
    args: [{ operation, url: run.url, session: run.session, ...(run.pathMode ? { pathMode: true } : {}),
      ...(run.discoveryMode ? { discoveryMode: true } : {}), ...(id === undefined ? {} : { id }),
      ...(run.discoveryMode && operation === "locate-visible" ? { goal: label } : {}) }],
  });
  if (!reply || extra || reply.frameId !== 0 || reply.documentId !== run.documentId) {
    throw new Error("Document binding unavailable");
  }
  return reply.result;
}

function stopDisclosure(run) {
  if (disclosureSession !== run) return;
  disclosureSession = undefined;
  void executeDisclosure(run, "stop").catch(() => {});
}

async function runDisclosure(event) {
  event.preventDefault();
  if (!active || pending || !inspection || !target?.documentId) return;
  const url = new URL(target.url);
  if (url.username || url.password) {
    disclosureStatus.textContent = "Unavailable on a page address containing credentials.";
    return;
  }
  const goal = disclosureGoal.value;
  const mode = disclosureMode.value;
  const discovery = mode === "discovery";
  const segments = mode === "nested" ? [goal, disclosureChild.value] : null;
  if (segments && disclosureGrandchild.value.trim()) segments.push(disclosureGrandchild.value);
  const run = { ...target, session: crypto.randomUUID(), segments, pathMode: discovery || segments !== null,
    discoveryMode: discovery, openRequested: false };
  disclosureSession = run;
  setPending(true);
  disclosureStatus.textContent = segments ? "Looking for the sections…" : "Looking for the section…";
  const request = async (operation, id, label) => {
    if (!(await currentTab(run.windowId)) || disclosureSession !== run) throw new Error("Task stopped");
    if (operation === "open" || operation === "open-visible") run.openRequested = true;
    return executeDisclosure(run, operation, id, label);
  };
  try {
    const result = await (discovery ? runDisclosureDiscovery({ goal, request }) :
      segments ? runDisclosurePath({ segments, request }) : runDisclosureGoal({ goal, request }));
    if (active && disclosureSession === run) {
      disclosureStatus.textContent = discovery ? disclosureDiscoveryMessage(result, run) :
        segments ? disclosurePathMessage(result, run) :
        disclosureMessages[result.status] ?? disclosureMessages.unconfirmed;
    }
  } catch {
    if (active && disclosureSession === run) {
      disclosureStatus.textContent = disclosureMessages.unconfirmed +
        (run.openRequested ? " A section may have changed; check the page." : "");
    }
  } finally {
    stopDisclosure(run);
    setPending(false);
  }
}

async function applyHighlight(index, exact) {
  const effect = await execute(target, exact ? "highlight-exact" : "highlight", index);
  if (!active || !effect.result) return false;
  return (await execute(target, exact ? "verify-exact" : "verify", index)).result === true;
}

async function highlight(index) {
  if (!active || pending) return;
  setPending(true);
  try {
    if (!(await currentTab())) return;
    const verified = await applyHighlight(index, false);
    if (active) {
      status.textContent = verified ? "Heading highlighted." : "Could not verify a new highlight.";
    }
  } catch {
    end("The page or heading changed. Open the extension again to continue.");
  } finally {
    setPending(false);
  }
}

function exchangeStudio(session, request, field, valid) {
  return new Promise((resolve, reject) => {
    const { port, cancellation: { signal } } = session;
    signal.throwIfAborted();
    function finish() {
      clearTimeout(timer);
      port.onMessage.removeListener(receive);
      signal.removeEventListener("abort", fail);
    }
    function fail() {
      finish();
      reject(new Error("Studio connection or authorization unavailable"));
    }
    function receive(reply) {
      if (!reply || reply.schema !== studioSchema || Object.keys(reply).length !== 2 || !valid(reply[field])) {
        fail();
        return;
      }
      finish();
      resolve(reply[field]);
    }
    const timer = setTimeout(fail, 4_000);
    port.onMessage.addListener(receive);
    signal.addEventListener("abort", fail, { once: true });
    try {
      port.postMessage(request);
    } catch {
      fail();
    }
  });
}

const confirmed = value => value === true;
function exactQuery(value) {
  return typeof value === "string" && value.trim().length > 0 &&
    value.length <= 100 && !/\p{Cc}/u.test(value);
}

async function runStudioTask(event) {
  event.preventDefault();
  if (!active || pending || !inspection) return;
  const code = pairingCode.value.trim().toLowerCase();
  if (!/^[0-9a-f]{32}$/u.test(code)) return;
  pairingCode.value = "";
  setPending(true);
  status.textContent = "Checking the Studio task…";
  let session;
  let dispatched = false;
  try {
    if (!(await currentTab())) return;
    const port = chrome.runtime.connectNative(studioHost);
    const cancellation = new AbortController();
    session = { port, cancellation, disconnected: false };
    studioSession = session;
    port.onDisconnect.addListener(() => {
      void chrome.runtime.lastError;
      session.disconnected = true;
      cancellation.abort();
      if (studioSession === session && dispatched) {
        end("The Studio task lost its connection. Its result is unconfirmed.");
      }
    });
    const query = await exchangeStudio(session, { operation: "claim", code }, "query", exactQuery);
    if (!(await currentTab())) return;
    cancellation.signal.throwIfAborted();
    const reply = await execute(target, "observe");
    if (!active) return;
    cancellation.signal.throwIfAborted();
    showObservation(reply.result);
    const name = query.replace(/\s+/gu, " ").trim().toLowerCase();
    const matching = inspection.headings.flatMap((heading, index) =>
      heading.toLowerCase() === name ? [index] : []);
    let outcome = "unconfirmed";
    if (inspection.complete && inspection.exactHeadings) {
      if (matching.length === 0) outcome = "not_found";
      else if (matching.length > 1) outcome = "ambiguous";
      else if ((await execute(target, "check-exact", matching[0])).result === true) {
        await exchangeStudio(session, { operation: "authorize", code }, "authorized", confirmed);
        if (!(await currentTab())) return;
        cancellation.signal.throwIfAborted();
        dispatched = true;
        if (await applyHighlight(matching[0], true)) outcome = "highlighted";
      }
    }
    if (!active) return;
    cancellation.signal.throwIfAborted();
    await exchangeStudio(session, { operation: "complete", code, outcome }, "accepted", confirmed);
    if (!active) return;
    const messages = {
      highlighted: "Studio task verified. Heading highlighted.",
      not_found: "No heading matched the Studio task.",
      ambiguous: "Multiple headings matched the Studio task.",
      unconfirmed: "Could not verify the Studio task.",
    };
    status.textContent = messages[outcome];
  } catch {
    if (active && dispatched) end("Could not verify the Studio task. Open the extension again to continue.");
    else if (active) status.textContent = "Studio task unavailable. Check the pairing code and connection.";
  } finally {
    if (session) disconnectStudio(session);
    setPending(false);
  }
}

async function observe() {
  if (!chrome.extension.getViews({ type: "popup" }).includes(window)) {
    end("Open ReflexCore Local Page from the Chrome toolbar.");
    return;
  }
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (!active) return;
    if (tab && !tab.incognito && Number.isInteger(tab.id)) enableWindowCheck(tab);
    const url = tab?.url && new URL(tab.url);
    if (!url || tab.incognito || url.protocol !== "http:" || url.hostname !== "127.0.0.1" ||
        tab.status !== "complete" || tab.pendingUrl || !Number.isInteger(tab.id)) {
      end("Heading search is available on loaded http://127.0.0.1 test pages only.");
      return;
    }
    target = { tabId: tab.id, windowId: tab.windowId, url: url.href, session: crypto.randomUUID() };
    stop.disabled = false;
    const reply = await execute(target, "observe");
    target.documentId = reply.documentId;
    if (!active) {
      execute(target, "stop").catch(() => {});
      return;
    }
    showObservation(reply.result);
    status.textContent = inspection.complete ? "Select a heading to highlight it for five seconds."
      : "Page scan reached its limit. Showing the observed headings and links.";
    results.hidden = false;
    expiry = setTimeout(() => end("The observation expired. Open the extension again to continue."), 60_000);
  } catch {
    end("Could not read the selected page. Open the extension again to retry.");
  }
}

disclosureForm.addEventListener("submit", runDisclosure);
disclosureMode.addEventListener("change", syncDisclosureForm);
window.addEventListener("pagehide", () => {
  if (disclosureSession) stopDisclosure(disclosureSession);
}, { once: true });
filter.addEventListener("input", renderHeadings);
studioForm.addEventListener("submit", runStudioTask);
stop.addEventListener("click", () => end("Stopped. Open the extension again to start a new observation."));
chrome.tabs.onUpdated.addListener((tabId, change) => {
  if (target?.tabId === tabId && (change.status === "loading" || change.url !== undefined)) {
    end("The tab changed. Open the extension again to continue.");
  }
});
chrome.tabs.onRemoved.addListener(tabId => {
  if (target?.tabId === tabId) end("The tab closed.");
});
chrome.tabs.onActivated.addListener(({ tabId, windowId }) => {
  if (target?.windowId === windowId && target.tabId !== tabId) end("The active tab changed.");
});
void observe();
