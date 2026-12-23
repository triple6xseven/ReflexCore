// Exercise exactly the isolated function Chrome serializes, with counted walkers.
// Chrome toolbar coverage for the DOM and popup lives in Test-ChromeLocalPage.mjs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { runInNewContext } from "node:vm";
import { pageRequest } from "../browser/chrome/document.js";

function fixture(elementCount, chunks, parents = []) {
  const url = "http://127.0.0.1:8123/", window = new EventTarget();
  window.top = window;
  let elementsRead = 0;
  const heading = {
    tagName: "H1", isConnected: true, getClientRects: () => [1],
    checkVisibility: () => true, closest: () => null,
  };
  const filler = { get tagName() { elementsRead++; return "I"; } };
  const nodes = [heading, ...Array(elementCount - 1).fill(filler)];
  const text = chunks.map((chunk, index) => ({ parentElement: parents[index]?.(heading) ?? heading, get nodeValue() {
    assert.ok(index < 48, "overflow text must not be read"); assert.notEqual(chunk, null, "excluded text must not be read"); return chunk;
  } }));
  const document = { documentElement: {}, visibilityState: "visible", createTreeWalker(_, mask) {
    const sequence = mask === 1 ? nodes : text;
    let i = 0;
    return { nextNode: () => sequence[i++] ?? null };
  } };
  const execute = runInNewContext("(" + pageRequest.toString() + ")", {
    window, document, location: new URL(url), NodeFilter: { SHOW_ELEMENT: 1, SHOW_TEXT: 4 },
    setTimeout: () => 1, clearTimeout() {}, performance, getComputedStyle: element => element.css,
  });
  const call = operation => execute({ operation, session: "owned", url, heading: 0 });
  const observed = call("observe");
  return { observed, elementsRead, exact: call("check-exact") };
}

test("complete observations at the element limit stay exact; overflow is never examined", () => {
  for (const n of [1199, 1200, 1201]) {
    const { observed, elementsRead, exact } = fixture(n, ["Test"]);
    assert.equal(observed.complete, n <= 1200, "elements: " + n);
    assert.equal(elementsRead, Math.min(n, 1200) - 1);
    assert.equal(exact, n <= 1200);
  }
});

test("48 whole text nodes fit exactly; extra nodes and clipped text are not exact", () => {
  for (const n of [47, 48, 49]) {
    const { observed, exact } = fixture(1, Array(n).fill("a"));
    assert.equal(observed.headings[0], "a".repeat(Math.min(n, 48)));
    assert.equal(observed.exactHeadings, n <= 48, "text nodes: " + n);
    assert.equal(exact, n <= 48);
  }
  assert.equal(fixture(1, ["a".repeat(100)]).exact, true);
  assert.equal(fixture(1, ["a".repeat(101)]).exact, false);
});

function wrapped(count, { hidden = false, form = false } = {}) {
  return heading => {
    let parent = heading;
    for (let i = 0; i < count; i++) {
      parent = { parentElement: parent, checkVisibility: () => false,
        closest: () => form ? {} : null,
        css: { display: "contents", visibility: hidden ? "hidden" : "visible", opacity: "1" } };
    }
    return parent;
  };
}

test("unboxed wrappers keep painted words, never editable or CSS-hidden words", () => {
  const { observed, exact } = fixture(1, ["Restore ", "procedure", null, null],
    [null, wrapped(2), wrapped(1, { hidden: true }), wrapped(1, { form: true })]);
  assert.equal(observed.headings[0], "Restore procedure");
  assert.equal(exact, true);
});

test("unresolved wrapper depth cannot certify a partial heading as exact", () => {
  assert.equal(fixture(1, ["Restore", " procedure"], [null, wrapped(16)]).observed.headings[0], "Restore procedure");
  const { observed, exact } = fixture(1, ["Restore", null], [null, wrapped(17)]);
  assert.equal(observed.headings[0], "Restore");
  assert.equal(observed.exactHeadings, false);
  assert.equal(exact, false);
});
