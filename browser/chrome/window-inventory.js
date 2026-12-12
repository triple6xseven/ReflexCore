import "./png-watch.js";

// Window counts are independent from a separately authorized document watch.
chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (sender.id !== chrome.runtime.id || sender.tab || sender.url !== chrome.runtime.getURL("popup.html") ||
      message?.operation !== "window-counts" || Object.keys(message).length !== 3 ||
      !Number.isInteger(message.window) || message.window < 0 ||
      !Number.isInteger(message.tab) || message.tab < 0) return false;

  chrome.tabs.query({ windowId: message.window, windowType: "normal" }).then(tabs => {
    if (tabs.length < 1 || tabs.length > 10_000 ||
        !tabs.some(tab => tab.active && tab.id === message.tab) ||
        tabs.some(tab => tab.incognito || tab.windowId !== message.window)) {
      reply(null);
      return;
    }
    const counts = { total: tabs.length, pinned: 0, audible: 0, discarded: 0, grouped: 0 };
    for (const tab of tabs) {
      if (tab.pinned) counts.pinned++;
      if (tab.audible) counts.audible++;
      if (tab.discarded) counts.discarded++;
      if (tab.groupId >= 0) counts.grouped++;
    }
    reply(counts);
  }, () => reply(null));
  return true;
});
