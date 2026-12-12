import { pageRequest } from "./document.js";

const status = document.getElementById("status");
const results = document.getElementById("results");
const headings = document.getElementById("headings");
const links = document.getElementById("links");
const filter = document.getElementById("filter");
const stop = document.getElementById("stop");

let target;
let inspection;
let active = true;
let pending = false;
let expiry;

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
    ? Array.isArray(result?.headings) && Array.isArray(result.links) && typeof result.complete === "boolean"
    : typeof result === "boolean";
  if (extra || reply?.frameId !== 0 || !reply.documentId || !validResult ||
      (target.documentId && target.documentId !== reply.documentId)) {
    throw new Error("Document binding unavailable");
  }
  return reply;
}

function end(message) {
  if (!active) return;
  active = false;
  clearTimeout(expiry);
  results.hidden = true;
  headings.replaceChildren();
  links.replaceChildren();
  filter.value = "";
  inspection = undefined;
  stop.disabled = true;
  status.textContent = message;
  if (target?.documentId) execute(target, "stop").catch(() => {});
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

async function highlight(index) {
  if (!active || pending) return;
  pending = true;
  renderHeadings();
  try {
    const tab = await chrome.tabs.get(target.tabId);
    if (!active) return;
    if (!tab.active || tab.status !== "complete" || tab.pendingUrl || tab.url !== target.url) {
      end("The tab changed. Open the extension again to continue.");
      return;
    }
    const effect = await execute(target, "highlight", index);
    if (!active) return;
    const verified = effect.result === true && (await execute(target, "verify", index)).result === true;
    if (active) {
      status.textContent = verified ? "Heading highlighted." : "Could not verify a new highlight.";
    }
  } catch {
    end("The page or heading changed. Open the extension again to continue.");
  } finally {
    pending = false;
    if (active) renderHeadings();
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
    const url = tab?.url && new URL(tab.url);
    if (!url || tab.incognito || url.protocol !== "http:" || url.hostname !== "127.0.0.1" ||
        tab.status !== "complete" || tab.pendingUrl || !Number.isInteger(tab.id)) {
      end("Choose a loaded test page on http://127.0.0.1 and open the extension again.");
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
    inspection = reply.result;
    links.replaceChildren(...inspection.links.map(label => {
      const row = document.createElement("li");
      row.textContent = label;
      return row;
    }));
    document.getElementById("links-panel").hidden = inspection.links.length === 0;
    status.textContent = inspection.complete ? "Select a heading to highlight it for five seconds."
      : "Page scan reached its limit. Showing the observed headings and links.";
    results.hidden = false;
    renderHeadings();
    expiry = setTimeout(() => end("The observation expired. Open the extension again to continue."), 60_000);
  } catch {
    end("Could not read the selected page. Open the extension again to retry.");
  }
}

filter.addEventListener("input", renderHeadings);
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
