// One authority for the browser identity boundary, not for grants. Each
// feature creates its own lease after its own toolbar/rule/protocol checks.
// Chrome serializes injected functions, so their in-document guards remain.
const unavailable = () => new Error("Document binding unavailable");
export class TabChanged extends Error {}

export class TabTarget {
  #id;
  #windowId;
  #url;
  #acquireUrl;

  constructor({ id, windowId, url }, { acquireUrl = false } = {}) {
    if (!Number.isInteger(id) || id < 0 || !Number.isInteger(windowId) || windowId < 0) throw unavailable();
    this.#id = id;
    this.#windowId = windowId;
    this.#url = url;
    this.#acquireUrl = acquireUrl;
  }
  get id() { return this.#id; }
  get windowId() { return this.#windowId; }
  get url() { return this.#url; }

  accepts(tab) {
    return tab?.id === this.#id && tab.windowId === this.#windowId && tab.active && !tab.incognito &&
      tab.status === "complete" && !tab.pendingUrl && (this.#acquireUrl ? Boolean(tab.url) : tab.url === this.#url);
  }

  async check(signal) {
    signal?.throwIfAborted();
    const tab = await chrome.tabs.get(this.#id);
    signal?.throwIfAborted();
    if (!this.accepts(tab)) throw new TabChanged("The tab changed");
    // Only the worker acquires a URL once from the toolbar's tab/window
    // IDs. Counts-only popup grants can intentionally have no readable URL.
    if (this.#acquireUrl) {
      this.#url = tab.url;
      this.#acquireUrl = false;
    }
    return tab;
  }

  onLoss(callback, { keepOnDeactivation = false } = {}) {
    const listeners = [
      [chrome.tabs.onUpdated, (id, change) => {
        if (id === this.#id && (change.status === "loading" || change.url !== undefined)) lost("changed");
      }],
      [chrome.tabs.onRemoved, id => { if (id === this.#id) lost("closed"); }],
      [chrome.tabs.onDetached, id => { if (id === this.#id) lost("changed"); }],
      [chrome.tabs.onReplaced, (_, id) => { if (id === this.#id) lost("changed"); }],
    ];
    // Background watches pause collection when hidden but remain bound;
    // a popup observation, in contrast, ends on loss of the active tab.
    if (!keepOnDeactivation) listeners.push([chrome.tabs.onActivated, ({ tabId, windowId }) => {
      if (windowId === this.#windowId && tabId !== this.#id) lost("deactivated");
    }]);
    let disposed = false;
    function dispose() {
      if (disposed) return;
      disposed = true;
      for (const [event, listener] of listeners) event.removeListener(listener);
    }
    function lost(reason) {
      if (disposed) return;
      dispose();
      callback(reason);
    }
    for (const [event, listener] of listeners) event.addListener(listener);
    return dispose;
  }

  document(cleanup) {
    if (!this.#url) throw unavailable();
    return new DocumentLease(this, cleanup);
  }
}

class DocumentLease {
  #tab;
  #documentId;
  #opening = false;
  #controller = new AbortController();
  #cleanup;
  #released = false;

  constructor(tab, cleanup, documentId) {
    this.#tab = tab;
    this.#cleanup = cleanup;
    this.#documentId = documentId;
  }
  get documentId() { return this.#documentId; }
  get signal() { return this.#controller.signal; }

  // Separate operation/session, same document. Never inherit authorization.
  fork(cleanup) {
    this.signal.throwIfAborted();
    if (!this.#documentId) throw unavailable();
    return new DocumentLease(this.#tab, cleanup, this.#documentId);
  }
  #target() {
    return this.#documentId ? { tabId: this.#tab.id, documentIds: [this.#documentId] } :
      { tabId: this.#tab.id, frameIds: [0] };
  }
  #release() {
    if (this.#released || !this.#documentId || !this.#cleanup) return;
    this.#released = true;
    // Release only the already bound document/session, even after expiry.
    // Never fall back to the currently active frame to perform cleanup.
    const { func, args } = this.#cleanup;
    try {
      void chrome.scripting.executeScript({ target: this.#target(), world: "ISOLATED", func, args }).catch(() => {});
    } catch { /* The owning document may already be gone. */ }
  }
  close() {
    this.#controller.abort();
    this.#release();
  }

  async request(func, args = [], { valid = () => true, signal } = {}) {
    this.signal.throwIfAborted();
    signal?.throwIfAborted();
    if (this.#opening) throw unavailable();
    const opening = !this.#documentId;
    if (opening) this.#opening = true;
    try {
      const replies = await chrome.scripting.executeScript({ target: this.#target(), world: "ISOLATED", func, args });
      const reply = replies?.[0];
      if (replies?.length !== 1 || reply?.frameId !== 0 ||
          typeof reply.documentId !== "string" || !reply.documentId ||
          (this.#documentId && this.#documentId !== reply.documentId)) throw unavailable();
      this.#documentId = reply.documentId;
      // Bind even a late reply only for exact-session cleanup. Never use
      // its result to start work on a closed lease or to perform a write.
      if (this.signal.aborted) this.#release();
      this.signal.throwIfAborted();
      signal?.throwIfAborted();
      if (!valid(reply.result)) throw unavailable();
      return reply.result;
    } finally {
      if (opening) this.#opening = false;
    }
  }

  matchesSender(sender) {
    return !this.signal.aborted && Boolean(this.#documentId) && sender.frameId === 0 &&
      sender.documentId === this.#documentId && sender.documentLifecycle === "active" &&
      sender.url === this.#tab.url && sender.tab?.id === this.#tab.id &&
      sender.tab.windowId === this.#tab.windowId && !sender.tab.incognito && sender.tab.active;
  }
}
