import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { once } from "node:events";
import { constants, createReadStream } from "node:fs";
import { access, copyFile, mkdir, mkdtemp, readFile, readdir, realpath, rm, stat, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import * as zlib from "node:zlib";
import { uhdSailboat } from "./MediaSubjectFixtures.mjs";
import { uhdWebpFixtures, verifyUhdReceipts } from "./MediaUhdFixture.mjs";

const args = process.argv.slice(2);
assert.ok(args.length === 0 || (args.length === 1 && ["--studio", "--installed", "--inventory"].includes(args[0])),
  "Choose --studio for a clean registration, --installed for a verified current host, or --inventory for timing.");
const powershell = join(process.env.SystemRoot, "System32", "WindowsPowerShell", "v1.0", "powershell.exe");
const exec = promisify(execFile);
const installed = args[0] === "--installed";
const exactStudio = installed || args[0] === "--studio" ? {
  dll: await exactArtifact("REFLEXCORE_CHROME_STUDIO_DLL"),
  host: await exactArtifact("REFLEXCORE_CHROME_HOST_EXE"),
} : null;

const localAppData = await realpath(process.env.LOCALAPPDATA);
const chrome = process.env.REFLEXCORE_CHROME_EXECUTABLE || join(localAppData, "Google", "Chrome", "Application", "chrome.exe");
const installedRoot = installed ? dirname(dirname(dirname(exactStudio.host))) : null;
const extensionPath = installed ? join(installedRoot, "browser", "chrome") : fileURLToPath(new URL("../browser/chrome/", import.meta.url));
const manifestKey = JSON.parse(await readFile(join(extensionPath, "manifest.json"), "utf8")).key;
const expectedId = createHash("sha256").update(Buffer.from(manifestKey, "base64")).digest("hex")
  .slice(0, 32).replace(/./g, digit => String.fromCharCode(97 + parseInt(digit, 16)));
const parent = join(localAppData, "ReflexCore", "testing", "chrome-extension");
await access(chrome);
const originalHost = installed ? await verifyInstalledHost() : null;
await mkdir(parent, { recursive: true });
assert.equal(await realpath(parent), parent, "The Chrome test directory was redirected");

const fixture = '<h1 id="overview">Overview</h1><h2 id="restore">Restore <span style="display:contents"><span id="label-word" style="display:contents">procedure</span></span><span hidden>Private fixture text</span><textarea>Fixture form value</textarea><select><option>Fixture selected value</option></select><span contenteditable>Editable fixture value</span></h2>' +
  '<h2 hidden>Hidden heading</h2><a href="#restore">Recovery link</a><a href="#hidden" hidden>Hidden link</a>';
const image = (width, height) => "data:image/svg+xml;base64," + Buffer.from(
  `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><rect width="100%" height="100%" fill="navy"/></svg>`
).toString("base64");
const mediaFixture = fixture + '<img alt="Visible" src="' + image(64, 32) + '"><img hidden alt="Hidden" src="' + image(128, 64) + '">';
const sample = exactStudio ? fixturePng() : null;
const narrow = exactStudio ? fixturePng(56) : null;
const photos = new Map(), photoRequests = [];
const automaticFetches = [];
let imageRequests = 0, redirectRequests = 0, malformedRequests = 0;
let partialResponse;
const heldImages = new Map();
const server = createServer((request, response) => {
  if (sample && /^\/live-(active|worker|manual|drop|keep|large|new|last)\.png$/u.test(request.url)) {
    const body = request.url === "/live-active.png" ? fixturePng(24)
      : ["/live-drop.png", "/live-new.png"].includes(request.url) ? narrow
      : request.url === "/live-large.png" ? fixturePng(256, 128) : sample;
    const native = request.headers.accept === "image/png";
    if (native) automaticFetches.push(request.url);
    response.writeHead(200, { "Content-Type": "image/png", "Content-Length": body.length, "Cache-Control": "no-store" });
    if (native && ["/live-active.png", "/live-worker.png"].includes(request.url)) {
      response.write(body.subarray(0, 40));
      heldImages.set(request.url, () => response.end(body.subarray(40)));
    } else response.end(body);
    return;
  }
  if (photos.has(request.url)) {
    const { type, body } = photos.get(request.url);
    photoRequests.push(request.url);
    if (request.headers.accept === type) automaticFetches.push(request.url);
    response.writeHead(200, { "Content-Type": type, "Content-Length": body.length, "Cache-Control": "no-store" });
    response.end(body);
    return;
  }
  if (sample && ["/dynamic.png", "/narrow.png", "/disabled.png", "/small.png", "/square.png", "/short.png", "/wide.png", "/extra.png"].includes(request.url)) {
    // The Rust writer sends this exact Accept value. Chrome's own image loads are separate.
    if (request.headers.accept === "image/png") automaticFetches.push(request.url);
    const body = request.url === "/narrow.png" ? narrow : request.url === "/small.png" ? fixturePng(24)
      : request.url === "/square.png" ? fixturePng(32) : request.url === "/short.png" ? fixturePng(64, 24) : sample;
    response.writeHead(200, { "Content-Type": "image/png", "Content-Length": body.length, "Cache-Control": "no-store" });
    response.end(body);
    return;
  }
  if (sample && /^\/same-(first|second|changed|different)\.png$/u.test(request.url)) {
    if (request.headers.accept === "image/png") automaticFetches.push(request.url);
    const body = request.url === "/same-different.png" ? fixturePng(56) : sample;
    response.writeHead(200, { "Content-Type": "image/png", "Content-Length": body.length, "Cache-Control": "no-store" });
    response.end(body);
    return;
  }
  if (sample && /^\/limit-(known|stream)-(low|high|exact)\.png$/u.test(request.url)) {
    if (request.headers.accept === "image/png") automaticFetches.push(request.url);
    const body = request.url.endsWith("-low.png") ? fixturePng(24)
      : request.url.endsWith("-high.png") ? fixturePng(256, 128) : sample;
    const headers = { "Content-Type": "image/png", "Cache-Control": "no-store" };
    if (request.url.startsWith("/limit-known-")) headers["Content-Length"] = body.length;
    response.writeHead(200, headers);
    response.write(body.subarray(0, 40));
    response.end(body.subarray(40));
    return;
  }
  if (sample && request.url === "/slow.png") {
    const body = photos.get("/review-uhd.png")?.body ?? sample;
    response.writeHead(200, { "Content-Type": "image/png", "Content-Length": body.length });
    response.write(body.subarray(0, 40));
    partialResponse = response;
    return;
  }
  if (sample && request.url === "/redirect.png") {
    redirectRequests++;
    response.writeHead(302, { Location: "/sample.png" });
    response.end();
    return;
  }
  if (sample && (request.url === "/sample.png" || request.url === "/malformed.png")) {
    if (request.url === "/sample.png") imageRequests++;
    else malformedRequests++;
    const body = request.url === "/sample.png" ? sample : sample.subarray(0, 40);
    response.writeHead(200, { "Content-Type": "image/png", "Content-Length": body.length, "Cache-Control": "no-store" });
    response.end(body);
    return;
  }
  // The head, meta and body are also visited. Only the larger fixture
  // has an element left unexamined at the traversal boundary.
  const page = request.url === "/limit-exact" || request.url === "/limit-plus-one"
    ? '<h2 id="boundary">Boundary</h2>' + '<i></i>'.repeat(request.url === "/limit-exact" ? 1196 : 1197)
    : request.url === "/large" ? "<h1>Overview</h1>" + "<h2>Repeated section</h2>".repeat(40) + '<a href="#overview">Last link</a>'
    : request.url === "/navigation-heavy" ? '<a href="#report">Navigation</a>'.repeat(17) + '<h2 id="report">Report</h2>'
    : request.url === "/media" ? fixture + '<img id="photo" alt="Photo" src="/sample.png">'
    : request.url === "/density" ? fixture + '<img id="photo" alt="Photo" width="16" srcset="/sample.png 2x">'
    : request.url === "/summary" || request.url === "/refresh" ? mediaFixture
    : request.url === "/duplicate" ? fixture + '<h2 id="duplicate">Restore procedure</h2>' : fixture;
  const style = request.url === "/override" ? "<style>#restore{outline:none!important}</style>" : "";
  response.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" });
  response.end("<!doctype html><meta charset=utf-8>" + style + page);
});
const profile = await mkdtemp(join(parent, "owned-"));
const registrationData = join(profile, "registration-data");
console.log("Owned Chrome profile:", profile);

let client;
let browser;
let browserExit;
let temporaryRegistration;
const interrupt = new AbortController();
const cancel = () => interrupt.abort(new Error("Chrome fixture cancelled"));
process.once("SIGINT", cancel);
process.once("SIGTERM", cancel);
try {
  const listening = once(server, "listening", { signal: interrupt.signal });
  server.listen(0, "127.0.0.1");
  await listening;
  const origin = "http://127.0.0.1:" + server.address().port;
  // The host launched by Chrome and the test CLI must read the same isolated
  // current-user journal. Set this before Chrome creates any child process.
  if (exactStudio) await mkdir(join(registrationData, "ReflexCore"), { recursive: true });
  const mediaEnv = { ...process.env, LOCALAPPDATA: registrationData, TEMP: registrationData,
    TMP: registrationData, REFLEXCORE_FILE_INTELLIGENCE_DISABLED: "1" };
  browser = spawn(chrome, [
    "--headless", "--no-first-run", "--no-default-browser-check", "--disable-background-networking",
    "--disable-component-update", "--disable-component-extensions-with-background-pages", "--no-proxy-server",
    "--remote-debugging-pipe", "--enable-unsafe-extension-debugging", "--user-data-dir=" + profile,
    "about:blank",
  ], { env: exactStudio ? mediaEnv : process.env, windowsHide: true, stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] });
  browserExit = once(browser, "exit");
  browserExit.catch(() => {});
  client = connect(browser, interrupt.signal);

  const version = await client.send("Browser.getVersion");
  const { id } = await client.send("Extensions.loadUnpacked", { path: resolve(extensionPath) });
  assert.equal(id, expectedId, "Chrome loaded a different extension identity.");
  const popupUrl = "chrome-extension://" + id + "/popup.html";
  const page = await openPage(origin + "/");

  // The text paints despite its wrapper having no layout box. The positive
  // Studio test below must agree with the heading the user actually sees.
  assert.ok(await page.evaluate(`(() => {
    const wrapper = document.querySelector("#label-word");
    const range = document.createRange();
    range.selectNodeContents(wrapper);
    return !wrapper.checkVisibility() && [...range.getClientRects()].some(rect => rect.width > 0 && rect.height > 0);
  })()`));

  // Opening the extension page as a tab cannot grant the toolbar action.
  const unbound = await openPage(popupUrl);
  await waitFor(() => status(unbound), "Open ReflexCore Local Page from the Chrome toolbar.");
  await client.send("Target.closeTarget", { targetId: unbound.id });

  // Exercise Chrome's normal extension action, including its activeTab grant.
  let popup = await openPopup(page);
  await waitFor(() => status(popup), "Select a heading to highlight it for five seconds.");
  assert.deepEqual(await popup.evaluate("[...document.querySelectorAll('#headings button')].map(button => button.textContent)"),
    ["Overview", "Restore procedure"]);
  assert.deepEqual(await popup.evaluate("[...document.querySelectorAll('#links li')].map(item => item.textContent)"),
    ["Recovery link"]);
  await popup.evaluate("const filter = document.querySelector('#filter'); filter.value = 'restore'; filter.dispatchEvent(new Event('input'))");
  assert.deepEqual(await popup.evaluate("[...document.querySelectorAll('#headings button')].map(button => button.textContent)"),
    ["Restore procedure"]);
  await popup.evaluate("document.querySelector('#headings button').click()");
  await waitFor(() => status(popup), "Heading highlighted.");
  // A separate main-world readback checks the real fixture, not the extension receipt.
  assert.deepEqual(await outline(page, "restore"), ["rgb(11, 109, 238)", "solid", "3px"]);
  assert.equal((await outline(page, "overview"))[1], "none");

  await popup.evaluate("document.querySelector('#stop').click()");
  assert.equal(await popup.evaluate("document.querySelector('#stop').disabled"), true);
  assert.equal(await popup.evaluate("document.querySelector('#browser-form').hidden"), true);
  await waitFor(() => status(popup), "Stopped. Open the extension again to start a new observation.");
  await waitFor(async () => (await outline(page, "restore"))[1], "none");
  assert.equal(await popup.evaluate("document.querySelector('#headings').children.length"), 0);
  await closePopup(popup);

  // The same label on a replacement DOM node does not identify the observed heading.
  popup = await openPopup(page);
  await waitFor(() => status(popup), "Select a heading to highlight it for five seconds.");
  await page.evaluate("const old = document.querySelector('#restore'); old.replaceWith(old.cloneNode(true))");
  await popup.evaluate("document.querySelector('#headings li:last-child button').click()");
  await waitFor(() => status(popup), "The page or heading changed. Open the extension again to continue.");
  assert.equal((await outline(page, "restore"))[1], "none");
  await closePopup(popup);

  // Changing the same document revokes its exact URL and cancels its own animation.
  popup = await openPopup(page);
  await waitFor(() => status(popup), "Select a heading to highlight it for five seconds.");
  await popup.evaluate("document.querySelector('#headings li:last-child button').click()");
  await waitFor(() => status(popup), "Heading highlighted.");
  await page.evaluate("history.pushState(null, '', '#replaced')");
  await waitFor(() => status(popup), "The tab changed. Open the extension again to continue.");
  assert.equal(await popup.evaluate("document.querySelector('#headings').children.length"), 0);
  await waitFor(async () => (await outline(page, "restore"))[1], "none");
  await closePopup(popup);

  // Losing the popup removes its controls. An already dispatched animation expires.
  popup = await openPopup(page);
  await waitFor(() => status(popup), "Select a heading to highlight it for five seconds.");
  await popup.evaluate("document.querySelector('#headings li:last-child button').click()");
  await waitFor(() => status(popup), "Heading highlighted.");
  await closePopup(popup);
  await waitFor(async () => (await outline(page, "restore"))[1], "none");

  // A same-origin navigation revokes our document binding even if Chrome retains activeTab.
  popup = await openPopup(page);
  await waitFor(() => status(popup), "Select a heading to highlight it for five seconds.");
  await client.send("Page.navigate", { url: origin + "/next" }, page.session);
  await waitFor(() => status(popup), "The tab changed. Open the extension again to continue.");
  assert.equal(await popup.evaluate("document.querySelector('#headings').children.length"), 0);
  await waitFor(() => page.evaluate("document.readyState"), "complete");
  assert.equal((await outline(page, "restore"))[1], "none");
  await closePopup(popup);

  const overridden = await openPage(origin + "/override");
  popup = await openPopup(overridden);
  await waitFor(() => status(popup), "Select a heading to highlight it for five seconds.");
  await popup.evaluate("document.querySelector('#headings li:last-child button').click()");
  await waitFor(() => status(popup), "Could not verify a new highlight.");
  assert.equal((await outline(overridden, "restore"))[1], "none");
  await closePopup(popup);

  for (const [route, expected] of [
    ["/limit-exact", "Select a heading to highlight it for five seconds."],
    ["/limit-plus-one", "Page scan reached its limit. Showing the observed headings and links."],
  ]) {
    const boundary = await openPage(origin + route);
    assert.equal(await boundary.evaluate("document.documentElement.querySelectorAll('*').length"),
      route === "/limit-exact" ? 1200 : 1201);
    popup = await openPopup(boundary);
    await waitFor(() => status(popup), expected);
    await closePopup(popup);
    await client.send("Target.closeTarget", { targetId: boundary.id });
  }

  // A full link list must not starve the independent heading list, or vice versa.
  const navigation = await openPage(origin + "/navigation-heavy");
  popup = await openPopup(navigation);
  await waitFor(() => status(popup), "Page scan reached its limit. Showing the observed headings and links.");
  assert.equal(await popup.evaluate("document.querySelectorAll('#links li').length"), 16);
  assert.deepEqual(await popup.evaluate("[...document.querySelectorAll('#headings button')].map(b => b.textContent)"), ["Report"]);
  await popup.evaluate("document.querySelector('#headings button').click()");
  await waitFor(() => status(popup), "Heading highlighted.");
  assert.deepEqual(await outline(navigation, "report"), ["rgb(11, 109, 238)", "solid", "3px"]);
  await closePopup(popup);
  await client.send("Target.closeTarget", { targetId: navigation.id });

  // Closing an observed tab leaves a separate fixture unchanged.
  const large = await openPage(origin + "/large");
  popup = await openPopup(large);
  await waitFor(() => status(popup), "Page scan reached its limit. Showing the observed headings and links.");
  assert.equal(await popup.evaluate("document.querySelector('#headings').children.length"), 16);
  assert.deepEqual(await popup.evaluate("[...document.querySelectorAll('#links li')].map(li => li.textContent)"), ["Last link"]);
  await client.send("Target.closeTarget", { targetId: large.id });
  await waitFor(async () => !(await targets()).some(target => target.targetId === large.id), true);
  await waitFor(async () => !(await targets()).some(target => target.targetId === popup.id), true);
  assert.equal((await outline(page, "restore"))[1], "none");

  console.log(version.product + " verified toolbar grant, bounded visible observation, filtering, highlight, independent readback, Stop, node replacement, same-document and same-origin navigation, popup loss, unverified effect, and tab closure.");

  if (exactStudio) await qualifyStudio();
  if (args[0] === "--inventory") await qualifyInventory();

  async function qualifyInventory() {
    // Sample inside the popup. This excludes fixture setup, CDP and the Studio/native handshake.
    async function sample() {
      const [active] = await chrome.tabs.query({ active: true, currentWindow: true });
      if (!active?.active || active.incognito) throw new Error("Missing owned active tab");
      const request = { operation: "window-counts", window: active.windowId, tab: active.id };
      const start = performance.now();
      const counts = await chrome.runtime.sendMessage(request);
      return { elapsed: performance.now() - start, counts };
    }
    for (const size of [10, 40, 80]) {
      const current = await windowPages(page);
      assert.ok(current.length <= size);
      for (let i = current.length; i < size; i++) {
        await client.send("Target.createTarget", { url: "about:blank", background: true });
      }
      const before = await windowPages(page);
      assert.equal(before.length, size);
      const panel = await openPopup(page);
      await waitFor(() => status(panel), "Select a heading to highlight it for five seconds.");
      const timings = [];
      for (let i = 0; i < 22; i++) {
        const { elapsed, counts } = await panel.evaluate("(" + sample.toString() + ")()", true);
        assert.ok(Number.isFinite(elapsed) && elapsed >= 0);
        assert.equal(counts?.total, before.length);
        assert.deepEqual(Object.keys(counts).sort(), ["audible", "discarded", "grouped", "pinned", "total"]);
        for (const count of Object.values(counts)) assert.ok(Number.isInteger(count) && count >= 0 && count <= size);
        timings.push(elapsed);
      }
      await closePopup(panel);
      assert.deepEqual(await windowPages(page), before);
      const first = timings.shift();
      const sorted = [...timings].sort((a, b) => a - b);
      const percentile = fraction => sorted[Math.ceil(sorted.length * fraction) - 1];
      console.log(JSON.stringify({ operation: "window-counts", browser: version.product, tabs: size,
        boundary: "popup to MV3 worker round trip", first_ms: first, p50_ms: percentile(0.5),
        p95_ms: percentile(0.95), warm_ms: timings }));
    }
  }

  async function qualifyStudio() {
    assert.match(id, /^[a-p]{32}$/);
    const data = registrationData;
    const stored = join(data, "ReflexCore", "browser-window-v1.bin");
    const stagedHost = installed ? exactStudio.host : await stageCleanHost(data);
    if (installed) temporaryRegistration = { id, data, runtime: installedRoot };
    await qualifyConnectedHost(stored, stagedHost);
  }

  async function stageCleanHost(data) {
    const runtime = join(profile, "runtime");
    const release = join(runtime, "target", "release");
    const stagedHost = join(release, "reflexcore.exe");
    await mkdir(release, { recursive: true });
    await copyFile(exactStudio.host, stagedHost, constants.COPYFILE_EXCL);
    assert.equal(await sha256(stagedHost), await sha256(exactStudio.host), "The staged host must match the exact build.");
    const installed = join(runtime, "browser", "chrome");
    await mkdir(installed, { recursive: true });
    for (const file of ["manifest.json", "popup.css", "popup.html", "popup.js", "document.js", "tab-document.js", "window-check.js",
      "window-inventory.js", "png-review.js", "png-watch.js", "disclosure-document.js", "disclosure-policy.js"]) {
      const source = join(extensionPath, file), copy = join(installed, file);
      await copyFile(source, copy, constants.COPYFILE_EXCL);
      assert.equal(await sha256(copy), await sha256(source));
    }

    // The test profile is isolated, but Chrome's native host registration is shared by this Windows user.
    // Refuse existing bindings before touching the name. Only Studio may provision the test host.
    await checkRegistration(false);
    const manifest = join(data, "ReflexCore", "chrome-local-page-host.json");
    temporaryRegistration = { id, data, runtime };
    const marker = JSON.stringify({ fixture: randomUUID() });
    await writeFile(manifest, marker, { flag: "wx" });
    const tabs = (await windowPages(page)).length;
    await runStudio({ tabs, setup: "conflict" });
    await checkRegistration(false);
    assert.equal(await readFile(manifest, "utf8"), marker);
    await rm(manifest);
    await runStudio({ tabs, setup: "register" });
    await checkRegistration(true);
    assert.deepEqual(JSON.parse(await readFile(manifest, "utf8")), {
      name: "com.reflexcore.chrome_local_page", description: "ReflexCore Studio Chrome heading skill",
      path: stagedHost, type: "stdio", allowed_origins: ["chrome-extension://" + id + "/"],
    });
    await assert.rejects(access(stored), { code: "ENOENT" });
    console.log("Verified Studio Connect Chrome, conflicting manifest preservation, exact host and origin, cancellation before pairing.");
    return stagedHost;
  }

  async function qualifyConnectedHost(stored, stagedHost) {
    const studioPage = await openPage(origin + "/studio");
    const taskPopup = await openPopup(studioPage);
    await waitFor(() => status(taskPopup), "Select a heading to highlight it for five seconds.");
    await submitStudioCode(taskPopup, randomUUID().replaceAll("-", ""));
    await waitFor(() => status(taskPopup), "Studio task unavailable. Check the pairing code and connection.");
    await waitFor(() => summaryStatus(taskPopup), "Enter the pairing key from Studio.");
    await taskPopup.evaluate("document.querySelector('#browser-code').value = " +
      JSON.stringify(randomUUID().replaceAll("-", "")) + "; document.querySelector('#browser-send').click()");
    await waitFor(() => summaryStatus(taskPopup), "Studio unavailable. Check the pairing key and start a window check.");
    assert.equal((await outline(studioPage, "restore"))[1], "none");
    await closePopup(taskPopup);

    await runStudio({ page: studioPage, heading: "Restore procedure", scenario: "positive",
      chromeStatus: "Studio task verified. Heading highlighted.", studioStatus: "Chrome confirmed the heading highlight.",
      witness: async () => {
        assert.deepEqual(await outline(studioPage, "restore"), ["rgb(11, 109, 238)", "solid", "3px"]);
        assert.equal((await outline(studioPage, "overview"))[1], "none");
      } });
    await waitFor(async () => (await outline(studioPage, "restore"))[1], "none");

    await runStudio({ page: studioPage, heading: "No such heading", scenario: "absent",
      chromeStatus: "No heading matched the Studio task.", studioStatus: "The heading was not found on the bound page.",
      witness: async () => assert.equal((await outline(studioPage, "restore"))[1], "none") });

    const duplicate = await openPage(origin + "/duplicate");
    await runStudio({ page: duplicate, heading: "restore PROCEDURE", scenario: "ambiguous",
      chromeStatus: "Multiple headings matched the Studio task.", studioStatus: "More than one heading matched. Nothing was highlighted.",
      witness: async () => {
        assert.equal((await outline(duplicate, "restore"))[1], "none");
        assert.equal((await outline(duplicate, "duplicate"))[1], "none");
      } });
    console.log(version.product + " verified Studio pairing, computed browser highlight, Studio receipt, missing pairing, absent heading and ambiguous heading.");

    // Both clients restart their UI. Only their owned profile and local pairing persist.
    await assert.rejects(access(stored), { code: "ENOENT" });
    const first = await openPage(origin + "/summary");
    const before = await inspectWindow(first);
    await runStudio({ page: first, tabs: before });
    await access(stored);
    await qualifySelection();
    await qualifyAutomatic(stagedHost);
    const second = await openPage(origin + "/refresh");
    const after = await inspectWindow(second);
    assert.equal(after, before + 1, "The fixture must change the active window roster before refresh.");
    await runStudio({ page: second, tabs: after, refresh: true });
    await assert.rejects(access(stored), { code: "ENOENT" });
    const forgotten = await openPopup(second);
    await waitFor(() => summaryStatus(forgotten), "Enter the pairing key from Studio.");
    await closePopup(forgotten);
    console.log(version.product + " verified window tabs " + before + " -> " + after +
      ", one visible 64x32 image, hidden exclusion, persisted pairing, cancel, media opt-out and forget.");
    await qualifyDownloads(stagedHost);
  }

  async function qualifySelection() {
    const picture = (media, density = 1) => media.evaluate(`(() => {
      const img = document.querySelector('#photo');
      return img?.complete && img.naturalWidth === 64 / ${density} && img.naturalHeight === 32 / ${density} &&
        img.currentSrc === location.origin + '/sample.png' && img.getClientRects().length > 0;
    })()`);
    const changed = await openPage(origin + "/media");
    await waitFor(() => picture(changed), true);
    const stale = await openPopup(changed);
    await selectPicture(stale);
    await changed.evaluate("const photo = document.querySelector('#photo'); photo.replaceWith(photo.cloneNode(true))");
    await waitFor(() => picture(changed), true);
    await stale.evaluate("document.querySelector('#png-send').click()");
    await waitFor(() => imageStatus(stale), "The image changed. Scan this page again.");
    await closePopup(stale);
    await client.send("Target.closeTarget", { targetId: changed.id });
    await waitFor(async () => !(await targets()).some(target => target.targetId === changed.id), true);
    // The same bytes must reach Studio as 64x32 even if density gives 32x16 and layout gives 16x8.
    for (const [path, density] of [["/media", 1], ["/density", 2]]) {
      const before = imageRequests;
      const media = await openPage(origin + path);
      await waitFor(() => picture(media, density), true);
      assert.equal(imageRequests, before + 1);
      if (density === 2) {
        assert.equal(await media.evaluate("document.querySelector('#photo').width"), 16);
        const panel = await openPopup(media);
        await selectPicture(panel);
        await media.evaluate("document.querySelector('#photo').srcset = '/narrow.png 2x'");
        await waitFor(() => media.evaluate("document.querySelector('#photo').naturalWidth"), 28);
        await panel.evaluate("document.querySelector('#png-send').click()");
        await waitFor(() => imageStatus(panel), "The image changed. Scan this page again.");
        await closePopup(panel);
        await media.evaluate("document.querySelector('#photo').srcset = '/sample.png 2x'");
        await waitFor(() => picture(media, density), true);
      }
      const loaded = imageRequests;
      await runStudio({ page: media, review: true });
      assert.equal(imageRequests, loaded, "Review downloaded an image before Save.");
      assert.equal(await picture(media, density), true);
      await client.send("Target.closeTarget", { targetId: media.id });
      await waitFor(async () => !(await targets()).some(target => target.targetId === media.id), true);
    }
    console.log("Verified 64x32 selected pixels through Studio for plain and 2x srcset PNG with one Chrome request each.");
    console.log("Verified image replacement refusal and Studio selection without fetching or opening Save.");
  }

  async function qualifyAutomatic(host) {
    const folder = join(profile, "approved-pngs");
    await mkdir(folder);
    const command = async (operation, input, expected = "ok") => {
      const request = exec(host, ["browser", operation], { cwd: registrationData, env: mediaEnv,
        windowsHide: true, signal: interrupt.signal, timeout: 10_000, maxBuffer: 128 * 1024 });
      request.child.stdin.end(input ? JSON.stringify(input) + "\n" : "");
      const { stdout } = await request;
      const result = JSON.parse(stdout);
      assert.equal(result.status, expected, "Unexpected private media reply: " + operation);
      return result;
    };
    const watchButton = async (panel, selector, expected) => {
      await waitFor(() => summaryStatus(panel), "Paired. Waiting for your approval.");
      const button = "document.querySelector(" + JSON.stringify(selector) + ")";
      await waitFor(() => panel.evaluate(`!${button}.disabled && ${button}.checkVisibility()`), true);
      await panel.evaluate(button + ".click()");
      await waitFor(async () => {
        const message = await panel.evaluate("document.querySelector('#png-watch-status').textContent");
        return message.startsWith(expected) ? expected : message;
      }, expected, 10_000);
    };
    const page = await openPage(origin + "/watch");
    const insert = async (path, expectedWidth = 64, density = 1, expectedHeight = 32) => {
      // Only the fixture page changes. No extension calls after the popup has closed.
      const observed = await page.evaluate(`(async () => {
        const node = new Image();
        if (${density} === 2) node.srcset = ${JSON.stringify(path)} + " 2x";
        else node.src = ${JSON.stringify(path)};
        document.body.append(node);
        await node.decode();
        return [node.currentSrc, node.naturalWidth, node.naturalHeight,
          node.getClientRects().length > 0, document.visibilityState];
      })()`, true);
      assert.deepEqual(observed, [origin + path, expectedWidth / density, expectedHeight / density, true, "visible"]);
    };

    const baseline = await command("media-status");
    assert.equal(baseline.automatic, "Off");
    assert.equal(baseline.jobs.length, 0);
    // Generate independent, browser-encoded originals in the disposable page.
    const encoded = await page.evaluate(`(() => {
      const canvas = document.createElement("canvas");
      canvas.width = 64;
      canvas.height = 32;
      const context = canvas.getContext("2d");
      context.fillStyle = "teal";
      context.fillRect(0, 0, 64, 32);
      return [canvas.toDataURL("image/jpeg"), canvas.toDataURL("image/webp")];
    })()`);
    for (const [type, value] of [["image/jpeg", encoded[0]], ["image/webp", encoded[1]]]) {
      assert.equal(value.split(",")[0], "data:" + type + ";base64");
      const body = Buffer.from(value.split(",")[1], "base64");
      const suffix = type.split("/")[1];
      photos.set("/sample." + suffix, { type, body });
      photos.set("/truncated." + suffix, { type, body: body.subarray(0, 35) });
      if (suffix === "jpeg") photos.set("/sample.jpg", { type, body });
    }
    for (const imagePath of ["/sample.jpg", "/sample.jpeg", "/sample.webp"]) {
      await page.evaluate("document.querySelectorAll('img').forEach(node => node.remove())");
      await insert(imagePath, 64, imagePath === "/sample.jpg" ? 1 : 2);
      const requests = photoRequests.length;
      await runStudio({ page, review: true, imagePath });
      assert.equal(photoRequests.length, requests, "Studio fetched a photo during selection.");
    }
    console.log("Verified Chrome to Studio review of .jpg, .jpeg and .webp without a second fetch.");
    photos.set("/review-uhd.png", { type: "image/png", body: uhdSailboat() });
    photos.set("/over.png", { type: "image/png", body: fixturePng(3841, 2160) });
    await page.evaluate("document.querySelectorAll('img').forEach(node => node.remove())");
    await insert("/over.png", 3841, 1, 2160);
    await insert("/review-uhd.png", 3840, 2, 2160);
    const observed = photoRequests.length;
    await runStudio({ page, review: true, imagePath: "/review-uhd.png" });
    assert.equal(photoRequests.length, observed, "The review requested a second copy.");
    console.log("Verified 3840x2160 from a 2x source in Studio and excluded 3841x2160 without a second fetch.");
    // Keep both formats visible to challenge the original PNG-only rule.
    await insert("/sample.jpg");
    const panel = await openPopup(page);
    await watchButton(panel, "#png-watch", "Watch unavailable.");
    // Derive only the scoped token inside the generated profile. Neither
    // pairing material nor the token belongs in arguments or diagnostics.
    const token = await panel.evaluate(`(async () => {
      const { studioWindowKey: key } = await chrome.storage.local.get("studioWindowKey");
      if (!/^[a-f0-9]{32}$/u.test(key)) throw new Error("Missing test pairing");
      const data = ["rc-media-v1", key, chrome.runtime.id, ${JSON.stringify(origin)}].join("|");
      const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(data));
      return Array.from(new Uint8Array(hash), byte => byte.toString(16).padStart(2, "0")).join("");
    })()`, true);
    assert.ok(typeof token === "string" && /^[a-f0-9]{64}$/u.test(token));
    const armed = await command("auto-enable", { origin, folder, min_width: 60, extension: id, token });
    assert.ok(armed.automatic.startsWith(origin + " "));
    try {
      await watchButton(panel, "#png-watch", "Watching this page.");
      await closePopup(panel);
      assert.deepEqual(await readdir(folder), []);
      const name = "rc-" + createHash("sha256").update(origin + "/dynamic.png").digest("hex").slice(0, 16) + ".png";
      const file = join(folder, name);
      await insert("/narrow.png", 56);
      await insert("/dynamic.png", 64, 2);
      await eventually(async () => (await readdir(folder)).includes(name), 15_000);
      const verifyOnce = async () => {
        const report = await command("media-status");
        assert.deepEqual(report.jobs.map(job => [job.name, job.status, job.bytes]), [[name, "verified", sample.length]]);
        assert.deepEqual(await readdir(folder), [name]);
        assert.deepEqual(await readFile(file), sample);
        assert.deepEqual(automaticFetches, ["/dynamic.png"]);
        const { dev, ino, mtimeNs } = await stat(file, { bigint: true });
        return [dev, ino, mtimeNs];
      };
      await eventually(async () => {
        const report = await command("media-status");
        if (!report.active && report.jobs[0]?.status === "verified") return true;
        await delay(150);
      }, 8_000);
      const identity = await verifyOnce();
      await insert("/dynamic.png");
      await delay(1500);
      assert.deepEqual(await verifyOnce(), identity, "A repeated address changed the published file.");

      const reopened = await openPopup(page);
      await watchButton(reopened, "#png-unwatch", "Stopped watching.");
      // A new document observer has an empty in-memory set. The native
      // rule must still recognize the address and avoid another download.
      await watchButton(reopened, "#png-watch", "Watching this page.");
      await waitFor(() => reopened.evaluate(
        "document.querySelector('#png-watch-status').textContent.startsWith('Watching this page. 1 sent · 15 slots left')"), true, 10_000);
      assert.deepEqual(await verifyOnce(), identity, "Reopening a watch downloaded the same URL again.");
      await closePopup(reopened);
      assert.equal((await command("auto-disable")).automatic, "Off");
      await insert("/disabled.png");
      const disabled = await openPopup(page);
      await waitFor(() => summaryStatus(disabled), "Paired. Waiting for your approval.");
      await waitFor(() => disabled.evaluate(
        "document.querySelector('#png-watch-status').textContent.startsWith('Watch unavailable.')"), true, 10_000);
      await closePopup(disabled);
      assert.equal((await command("media-status")).automatic, "Off");
      assert.deepEqual(await verifyOnce(), identity, "A disabled rule changed the collection.");
      console.log("Verified private automatic PNG opt-in, popup-independent discovery, minimum width, exact bytes, deduplication, unwatch and rule disable.");

      await page.evaluate("document.querySelectorAll('img').forEach(node => node.remove())");
      await command("auto-enable", { origin, folder, min_width: 60, extension: id, token, include_photos: true });
      const updated = await openPopup(page);
      await watchButton(updated, "#png-watch", "Watching this page.");
      await closePopup(updated);
      for (const [path, suffix] of [["/sample.jpeg", ".jpg"], ["/sample.webp", ".webp"]]) {
        await insert(path);
        const output = "rc-" + createHash("sha256").update(origin + path).digest("hex").slice(0, 16) + suffix;
        const original = photos.get(path).body;
        await eventually(async () => {
          const report = await command("media-status");
          return !report.active && report.jobs.some(job =>
            job.name === output && job.status === "verified" && job.bytes === original.length);
        }, 15_000);
        assert.deepEqual(await readFile(join(folder, output)), original);
      }
      assert.deepEqual(automaticFetches, ["/dynamic.png", "/sample.jpeg", "/sample.webp"]);
      assert.equal((await command("auto-disable")).automatic, "Off");
      console.log("Verified PNG-only rule isolation and explicit JPEG and WebP watch with exact byte readback.");

      await page.evaluate("document.querySelectorAll('img').forEach(node => node.remove())");
      const filter = { min_height: 32, shape: "landscape", max_images: 1 };
      const state = await command("auto-enable", { origin, folder, min_width: 20, extension: id, token, filter });
      assert.ok(state.automatic.includes("landscape") && state.automatic.includes("0/1 accepted"));
      await insert("/small.png", 24);
      await insert("/square.png", 32);
      await insert("/short.png", 64, 1, 24);
      const filtered = await openPopup(page);
      await watchButton(filtered, "#png-watch", "Watching this page.");
      await closePopup(filtered);
      await insert("/wide.png", 64, 2);
      await insert("/extra.png");
      const wide = "rc-" + createHash("sha256").update(origin + "/wide.png").digest("hex").slice(0, 16) + ".png";
      await eventually(async () => {
        const report = await command("media-status");
        return !report.active && report.automatic.startsWith("Expired or complete.") &&
          report.jobs.some(job => job.name === wide && job.status === "verified");
      }, 12_000);
      assert.deepEqual(await readFile(join(folder, wide)), sample);
      assert.deepEqual(automaticFetches, ["/dynamic.png", "/sample.jpeg", "/sample.webp", "/wide.png"]);
      assert.equal((await command("auto-disable")).automatic, "Off");
      console.log("Verified the Studio filter draft, shape, minimum height, 2x width and one-image watch limit.");

      await page.evaluate("document.querySelectorAll('img').forEach(node => node.remove())");
      assert.ok(fixturePng(24).length < sample.length && sample.length < fixturePng(256, 128).length);
      const previousFiles = await readdir(folder);
      const files = { min: sample.length, max: sample.length };
      const limited = await command("auto-enable", { origin, folder, min_width: 1, extension: id, token, files,
        filter: { min_height: 1, shape: "any", max_images: 6 } });
      assert.ok(limited.automatic.includes(sample.length + "–" + sample.length + " bytes"));
      const watching = await openPopup(page);
      await watchButton(watching, "#png-watch", "Watching this page.");
      await closePopup(watching);
      const expectedDownloads = [...previousFiles];
      const expectedRequests = [...automaticFetches];
      for (const delivery of ["known", "stream"]) {
        for (const [kind, w, h] of [["low", 24, 32], ["high", 256, 128], ["exact", 64, 32]]) {
          const route = "/limit-" + delivery + "-" + kind + ".png";
          const output = "rc-" + createHash("sha256").update(origin + route).digest("hex").slice(0, 16) + ".png";
          await insert(route, w, 1, h);
          expectedRequests.push(route);
          let found;
          await eventually(async () => {
            const report = await command("media-status");
            found = report.jobs.find(job => job.name === output);
            return !report.active && found && ["skipped", "failed", "verified"].includes(found.status);
          }, 12000);
          assert.equal(found.channel, "automatic");
          assert.equal(found.status, kind === "exact" ? "verified" : "skipped");
          assert.equal(found.bytes, kind === "exact" ? sample.length : 0);
          if (kind === "exact") {
            expectedDownloads.push(output);
            assert.deepEqual(await readFile(join(folder, output)), sample);
          } else {
            assert.ok(found.reason.includes(kind === "low" ? "minimum" : "maximum"));
          }
          assert.deepEqual((await readdir(folder)).sort(), expectedDownloads.sort());
          assert.deepEqual(automaticFetches, expectedRequests);
        }
      }
      assert.ok((await command("media-status")).automatic.startsWith("Expired or complete."));
      assert.equal((await command("auto-disable")).automatic, "Off");
      console.log("Verified automatic size rules for six exact, short and long PNG responses with and without a declared length.");

      await page.evaluate("document.querySelectorAll('img').forEach(node => node.remove())");
      const unique = await command("auto-enable", { origin, folder, min_width: 1, extension: id, token,
        files: { min: 1, max: 8388608, skip_identical: true },
        filter: { min_height: 1, shape: "any", max_images: 4 } });
      assert.ok(unique.automatic.includes("skip identical copies"));
      const separate = await openPopup(page);
      await watchButton(separate, "#png-watch", "Watching this page.");
      await closePopup(separate);
      const independent = async (label, expected, width = 64) => {
        const path = "/same-" + label + ".png";
        const output = "rc-" + createHash("sha256").update(origin + path).digest("hex").slice(0, 16) + ".png";
        await insert(path, width);
        expectedRequests.push(path);
        let job;
        await eventually(async () => {
          const report = await command("media-status");
          job = report.jobs.find(row => row.name === output);
          return !report.active && job && ["duplicate", "verified", "failed"].includes(job.status);
        }, 12_000);
        assert.equal(job.status, expected);
        if (expected === "verified") {
          expectedDownloads.push(output);
          assert.deepEqual(await readFile(join(folder, output)), fixturePng(width));
        } else {
          assert.ok(job.reason.includes("No additional file"));
        }
        assert.deepEqual(automaticFetches, expectedRequests);
        assert.deepEqual((await readdir(folder)).sort(), expectedDownloads.sort());
        return join(folder, output);
      };
      // Earlier watches contain these exact bytes. They are outside this approval.
      const firstInWatch = await independent("first", "verified");
      const beforeDuplicate = await stat(firstInWatch, { bigint: true });
      await independent("second", "duplicate");
      const afterDuplicate = await stat(firstInWatch, { bigint: true });
      assert.equal(afterDuplicate.ino, beforeDuplicate.ino);
      assert.equal(afterDuplicate.mtimeNs, beforeDuplicate.mtimeNs);
      assert.deepEqual(await readFile(firstInWatch), sample);
      // Same file ID and length, different contents. Never trust a historical receipt alone.
      const changed = Buffer.from(sample);
      changed[changed.length - 1] ^= 1;
      await writeFile(firstInWatch, changed);
      assert.equal((await stat(firstInWatch, { bigint: true })).ino, beforeDuplicate.ino);
      await independent("changed", "verified");
      await independent("different", "verified", 56);
      assert.deepEqual(await readFile(firstInWatch), changed);
      assert.equal((await command("auto-disable")).automatic, "Off");
      console.log("Verified watch-scoped SHA-256 deduplication, separate approvals and fresh readback after a same-size edit.");

      // Keep Chrome on one grant. Hold a real automatic transfer, then
      // occupy the single worker with a separate explicitly queued save.
      await page.evaluate("document.querySelectorAll('img').forEach(node => node.remove())");
      const live = join(profile, "live-filters");
      await mkdir(live);
      await command("auto-enable", { origin, folder: live, min_width: 20, extension: id, token,
        filter: { min_height: 1, shape: "any", max_images: 6 } });
      const editing = await openPopup(page);
      await watchButton(editing, "#png-watch", "Watching this page.");
      await closePopup(editing);
      const path = label => "/live-" + label + ".png";
      const output = label => "rc-" + createHash("sha256").update(origin + path(label)).digest("hex").slice(0, 16) + ".png";
      const row = (report, label) => report.jobs.find(job => job.name === output(label));
      const observe = (label, status) => eventually(async () =>
        row(await command("media-status"), label)?.status === status, 12_000);
      const release = label => {
        const resume = heldImages.get(path(label));
        heldImages.delete(path(label));
        resume?.();
      };
      const beforeEdit = automaticFetches.length;
      const originalRule = await command("auto-filters");
      assert.deepEqual(Object.keys(originalRule).sort(), ["approved", "current", "origin", "revision", "status"]);
      assert.equal(originalRule.origin, origin);
      let worker;
      try {
        await insert(path("active"), 24);
        await eventually(() => heldImages.has(path("active")), 12_000);
        const initial = { revision: originalRule.revision, filters: { ...originalRule.current, min_width: 32 } };
        const first = await command("auto-update", initial);
        assert.equal(row(first, "active").status, "downloading");
        assert.ok(first.automatic.includes("1/6 accepted"));
        release("active");
        await observe("active", "verified");
        await eventually(async () => !(await command("media-status")).active, 10_000);
        await command("auto-update", initial, "failed");
        const current = await command("auto-filters");
        assert.equal(current.current.min_width, 32);
        assert.deepEqual(current.approved, originalRule.approved);
        await command("auto-update", { revision: current.revision, filters: { ...current.current, min_width: 19 } }, "failed");
        const queueOne = label => command("queue-png", { url: origin + path(label),
          output: join(live, label + ".png"), width: 64, height: 32 });
        await queueOne("worker");
        worker = exec(host, ["browser", "run-media"], { cwd: registrationData, env: mediaEnv,
          windowsHide: true, signal: interrupt.signal, timeout: 38_000 });
        worker.catch(() => {});
        worker.child.stdin.end();
        await eventually(() => heldImages.has(path("worker")), 10_000);
        await queueOne("manual");
        for (const [label, width, height] of [["drop", 56, 32], ["keep", 64, 32], ["large", 256, 128]]) {
          await insert(path(label), width, 1, height);
          await observe(label, "queued");
        }
        const filters = { ...current.current, min_width: 60, files: { ...current.current.files, max: sample.length } };
        const edited = await command("auto-update", { revision: current.revision, filters });
        assert.ok(edited.reason.includes("2 waiting") && edited.reason.includes("1 skipped"));
        assert.equal(row(edited, "drop").status, "skipped");
        assert.equal(row(edited, "keep").status, "queued");
        assert.equal(edited.jobs.find(job => job.name === "manual.png").status, "queued");
        assert.ok(edited.automatic.includes("4/6 accepted"));
        await insert(path("new"), 56);
        await observe("new", "skipped");
        release("worker");
        await worker;
        await observe("keep", "verified");
        await observe("large", "skipped");
        await insert(path("last"));
        await observe("last", "verified");
        assert.deepEqual(automaticFetches.slice(beforeEdit), ["active", "worker", "manual", "keep", "large", "last"].map(path));
        assert.deepEqual((await readdir(live)).sort(), ["worker.png", "manual.png", ...["active", "keep", "last"].map(output)].sort());
        assert.deepEqual(await readFile(join(live, output("active"))), fixturePng(24));
        for (const file of ["worker.png", "manual.png", output("keep"), output("last")])
          assert.deepEqual(await readFile(join(live, file)), sample);
        await command("auto-filters", null, "failed");
        await command("auto-disable");
        await command("auto-update", initial, "failed");
        console.log("Verified live filters on one Chrome watch, held transfers, waiting and new skips, preserved saves and unchanged link budget.");
      } finally {
        release("active");
        release("worker");
        await worker?.catch(() => {});
      }

      // The first PNG-only watch above had an eligible 4K PNG in view.
      // Only a new, explicit grant may collect it. Use a separate budget
      // and the same page, session-bound pairing and native host.
      assert.ok(!automaticFetches.includes("/review-uhd.png"));
      await page.evaluate("document.querySelectorAll('img').forEach(node => node.remove())");
      const uhd = join(profile, "approved-uhd");
      await mkdir(uhd);
      const originals = await page.evaluate('["image/jpeg","image/webp"].map((type, i) => {' +
        'const c = document.createElement("canvas"); c.width = i ? 3840 : 2160; c.height = i ? 2160 : 3840;' +
        'const ctx = c.getContext("2d"); ctx.fillStyle = i ? "teal" : "coral";' +
        'ctx.fillRect(0,0,c.width,c.height); return c.toDataURL(type); })');
      for (const [i, ext] of ["jpeg", "webp"].entries()) {
        const type = "image/" + ext;
        const [prefix, payload] = originals[i].split(",");
        assert.equal(prefix, "data:" + type + ";base64");
        const body = Buffer.from(payload, "base64");
        if (ext === "webp") {
          const { plain, tagged } = uhdWebpFixtures(body);
          photos.set("/review-uhd.webp", { type, body: plain });
          if (tagged) photos.set("/review-uhd-icc.webp", { type, body: tagged });
        } else photos.set("/review-uhd." + ext, { type, body });
      }
      const firstRequest = automaticFetches.length;
      const expected = ["/review-uhd.jpeg", "/review-uhd.png", "/review-uhd.webp"];
      if (photos.has("/review-uhd-icc.webp")) expected.push("/review-uhd-icc.webp");
      await command("auto-enable", { origin, folder: uhd, min_width: 2160, extension: id, token, include_photos: true,
        filter: { min_height: 2160, shape: "any", max_images: expected.length, uhd: true } });
      const enabled = await openPopup(page);
      await watchButton(enabled, "#png-watch", "Watching this page.");
      await closePopup(enabled);
      await insert("/over.png", 3841, 1, 2160);
      await insert("/review-uhd.png", 3840, 2, 2160);
      await insert("/review-uhd.jpeg", 2160, 1, 3840);
      await insert("/review-uhd.webp", 3840, 1, 2160);
      if (photos.has("/review-uhd-icc.webp")) await insert("/review-uhd-icc.webp", 3840, 1, 2160);
      const jobs = await eventually(async () => {
        const state = await command("media-status");
        const large = state.jobs.filter(job => job.width * job.height === 3840 * 2160);
        if (!state.active && large.length === expected.length && large.every(job => job.status === "verified")) return large;
        await delay(120);
      }, 25_000);
      assert.deepEqual(automaticFetches.slice(firstRequest).sort(), expected.sort());
      await verifyUhdReceipts(host, mediaEnv, interrupt.signal, uhd, jobs, photos);
      await command("auto-disable");
    } finally {
      if (!interrupt.signal.aborted && (await command("media-status")).automatic !== "Off") await command("auto-disable");
    }
    await client.send("Target.closeTarget", { targetId: page.id });
    await waitFor(async () => !(await targets()).some(target => target.targetId === page.id), true);
  }

  async function qualifyDownloads(host) {
    const data = join(profile, "media-save");
    const companion = join(data, "companion");
    await mkdir(companion, { recursive: true });
    const env = { ...process.env, LOCALAPPDATA: data, TEMP: data, TMP: data,
      REFLEXCORE_COMPANION_DIRECTORY: companion, REFLEXCORE_FILE_INTELLIGENCE_DISABLED: "1",
      REFLEXCORE_CHROME_WITNESS_ROOT: temporaryRegistration.runtime };
    const invoke = async (endpoint, name, expected) => {
      const output = join(data, name);
      const request = exec(host, ["browser", "save-png"], {
        cwd: data, env, windowsHide: true, signal: interrupt.signal, timeout: 38_000, maxBuffer: 16_384,
      });
      // EOF means cancellation. Keep stdin open until the native process has finished.
      request.child.stdin.write(JSON.stringify({ url: origin + endpoint, output, width: 64, height: 32 }) + "\n");
      const { stdout } = await request;
      const result = JSON.parse(stdout);
      assert.equal(result.status, expected);
      return result;
    };
    const saved = join(data, "owned.png");
    const receipt = await invoke("/sample.png", "owned.png", "verified");
    assert.deepEqual(await readFile(saved), sample);
    assert.equal(receipt.bytes, sample.length);
    assert.equal(receipt.sha256.toLowerCase(), await sha256(saved));
    const identity = async () => {
      const { dev, ino, mtimeNs, birthtimeNs } = await stat(saved, { bigint: true });
      return [dev, ino, mtimeNs, birthtimeNs];
    };
    const original = await identity();
    await invoke("/sample.png", "owned.png", "duplicate");
    assert.deepEqual(await identity(), original);
    assert.deepEqual(await readFile(saved), sample);
    const before = (await readdir(data)).sort();
    const requests = imageRequests;
    await invoke("/malformed.png", "malformed.png", "failed");
    await invoke("/redirect.png", "redirect.png", "failed");
    photos.set("/wrong-mime.jpg", { type: "image/png", body: photos.get("/sample.jpg").body });
    photos.set("/wrong-format.webp", { type: "image/webp", body: photos.get("/sample.jpg").body });
    for (const name of ["truncated.jpeg", "truncated.webp", "wrong-mime.jpg", "wrong-format.webp"]) {
      await invoke("/" + name, name, "failed");
      assert.equal(photoRequests.at(-1), "/" + name);
    }
    const photoCount = photoRequests.length;
    await invoke("/sample.webp", "mislabeled.jpg", "failed");
    assert.equal(photoRequests.length, photoCount, "A destination suffix mismatch still issued a request.");
    assert.equal(redirectRequests, 1);
    assert.equal(malformedRequests, 1);
    assert.equal(imageRequests, requests, "The native host followed a redirect.");
    assert.deepEqual((await readdir(data)).sort(), before, "A rejected save left an output or stage.");
    const conflict = join(data, "unrelated.png");
    await writeFile(conflict, "owned collision", { flag: "wx" });
    await invoke("/sample.png", "unrelated.png", "failed");
    assert.equal(await readFile(conflict, "utf8"), "owned collision");
    const untouched = (await readdir(data)).sort();
    const cancelled = exec(host, ["browser", "save-png"], {
      cwd: data, env, windowsHide: true, signal: interrupt.signal, timeout: 38_000, maxBuffer: 16_384,
    });
    cancelled.catch(() => {});
    try {
      cancelled.child.stdin.write(JSON.stringify({
        url: origin + "/slow.png", output: join(data, "stop.png"), width: 3840, height: 2160,
      }) + "\n");
      await eventually(async () => partialResponse &&
        (await readdir(data)).some(name => /^\.reflex-media-.+\.partial$/u.test(name)));
      cancelled.child.stdin.end();
      const { stdout } = await cancelled;
      assert.equal(JSON.parse(stdout).status, "cancelled");
      assert.deepEqual((await readdir(data)).sort(), untouched, "Cancellation left an artifact.");
    } finally {
      cancelled.child.stdin.end();
      partialResponse?.destroy();
      await cancelled.catch(() => {});
    }
    console.log("Verified native PNG bytes, digest, duplicate preservation, malformed response and redirect refusal.");
    console.log("Verified unrelated name collision and cancellation with a partial stage.");

    // Exercise the same WPF save method separately, with a generated target instead of a file dialog.
    const script = fileURLToPath(new URL("./Test-StudioChromeHeading.ps1", import.meta.url));
    const mode = installed ? ["-Installed"] : [];
    const { stdout } = await exec(powershell, ["-NoProfile", "-NonInteractive", "-STA", "-File", script,
      "-Studio", exactStudio.dll, ...mode, "-SaveOwnedPngPort", String(server.address().port)],
    { cwd: data, env, windowsHide: true, signal: interrupt.signal, timeout: 55_000 });
    assert.match(stdout, /Studio save helper verified its generated PNG\./);
    assert.deepEqual(await readFile(join(data, "wpf-owned.png")), sample);
    console.log("Verified the WPF save helper against independent PNG bytes. No file dialog exercised.");
    for (const [suffix, canonical, label] of [["jpeg", "jpg", "JPEG"], ["webp", "webp", "WebP"]]) {
      const saved = await exec(powershell, ["-NoProfile", "-NonInteractive", "-STA", "-File", script,
        "-Studio", exactStudio.dll, ...mode, "-SaveOwnedPngPort", String(server.address().port), "-SaveOwnedFormat", suffix],
      { cwd: data, env, windowsHide: true, signal: interrupt.signal, timeout: 55_000 });
      assert.ok(saved.stdout.includes("Studio save helper verified its generated " + label + "."));
      assert.deepEqual(await readFile(join(data, "wpf-owned." + canonical)), photos.get("/sample." + suffix).body);
    }
    console.log("Verified WPF JPEG and WebP bytes, rejected truncated, wrong MIME, wrong payload and mismatched output suffix.");
  }

  async function windowPages(page) {
    // Witness the roster through Chrome page targets independently of the tabs API.
    const windowId = async targetId => (await client.send("Browser.getWindowForTarget", { targetId })).windowId;
    const active = await windowId(page.id);
    assert.ok(Number.isInteger(active));
    const pages = (await targets()).filter(target => target.type === "page");
    assert.ok(pages.some(target => target.targetId === page.id));
    const windows = await Promise.all(pages.map(target => windowId(target.targetId)));
    return pages.filter((_, index) => windows[index] === active).map(target => target.targetId).sort();
  }

  async function inspectWindow(page) {
    const roster = await windowPages(page);
    await waitFor(() => page.evaluate("document.readyState"), "complete");
    const observed = await page.evaluate(
      "[...document.images].map(img => [img.naturalWidth, img.naturalHeight, img.getClientRects().length > 0])");
    assert.deepEqual(observed, [[64, 32, true], [128, 64, false]]);
    return roster.length;
  }

  async function runStudio({ page, heading, scenario, chromeStatus, studioStatus, witness, tabs,
    refresh = false, review = false, imagePath = "/sample.png", setup = "" }) {
    const data = tabs || review ? temporaryRegistration.data : join(profile, "studio-" + scenario);
    const companion = join(data, "companion");
    await mkdir(companion, { recursive: true });
    const script = fileURLToPath(new URL("./Test-StudioChromeHeading.ps1", import.meta.url));
    const action = review ? ["-ReviewImage"]
      : tabs ? ["-ExpectedTabs", String(tabs), ...(refresh ? ["-RefreshSummary"] : [])]
      : ["-Heading", heading, "-ExpectedStatus", studioStatus];
    const studio = spawn(powershell, ["-NoProfile", "-NonInteractive", "-STA", "-File", script,
      "-Studio", exactStudio.dll, ...(installed && (tabs || review) ? ["-Installed"] : []), ...action], {
      cwd: data,
      env: { ...process.env, LOCALAPPDATA: data, TEMP: data, TMP: data, REFLEXCORE_COMPANION_DIRECTORY: companion,
        REFLEXCORE_CHROME_WITNESS_ROOT: temporaryRegistration.runtime, REFLEXCORE_FILE_INTELLIGENCE_DISABLED: "1",
        REFLEXCORE_EXPECTED_MEDIA_URL: origin + imagePath, REFLEXCORE_CHROME_WITNESS_SETUP: setup },
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true,
    });
    let stdout = "";
    let stderr = "";
    studio.stdout.setEncoding("utf8").on("data", chunk => { stdout = (stdout + chunk).slice(-16_384); });
    studio.stderr.setEncoding("utf8").on("data", chunk => { stderr = (stderr + chunk).slice(-16_384); });
    const studioExit = once(studio, "close");
    studioExit.catch(() => {});
    try {
      if (setup) {
        const [exitCode] = await Promise.race([studioExit, delay(45_000, [], { ref: false })]);
        assert.equal(exitCode, 0, "Studio host check failed: " + setup);
        assert.match(stdout, /Studio completed the host setup check without pairing\./);
        return;
      }
      const code = await eventually(() => {
        interrupt.signal.throwIfAborted();
        const pairing = review ? stdout.includes("Browser image review ready.")
          : refresh ? stdout.includes("Browser refresh ready.")
          : stdout.match(/(?:Chrome|Browser) pairing code: ([a-f0-9]{32})(?:\r?\n|$)/)?.[1];
        if (!pairing && studio.exitCode !== null) throw new Error("Studio exited before starting the Chrome task.");
        return pairing;
      }, 25_000);
      const taskPopup = await openPopup(page);
      await waitFor(() => status(taskPopup), "Select a heading to highlight it for five seconds.");
      if (review) {
        await selectPicture(taskPopup, imagePath === "/review-uhd.png");
        await taskPopup.evaluate("document.querySelector('#png-send').click()");
        await waitFor(() => imageStatus(taskPopup), "Studio received the selection for review.");
      } else if (tabs) {
        await submitSummary(taskPopup, refresh ? null : code);
      } else {
        await submitStudioCode(taskPopup, code);
        await waitFor(() => status(taskPopup), chromeStatus);
        await witness();
      }
      const [exitCode] = await Promise.race([studioExit, delay(8_000, [], { ref: false })]);
      assert.equal(exitCode, 0, "Studio did not retire after verifying the Chrome task.");
      if (review) {
        assert.match(stdout, /Studio verified the image selection without saving\./);
      } else if (tabs) {
        assert.match(stdout, refresh ? /Studio verified refresh and forgot the pairing\./
          : /Studio verified the paired window and opted-in image\./);
      } else {
        assert.match(stdout, scenario === "positive" ? /Studio verified the Chrome heading\./
          : /Studio observed the expected refusal\./);
      }
      await closePopup(taskPopup);
    } catch (error) {
      const diagnostics = (stdout + stderr).replace(/[a-f0-9]{32}/gi, "[redacted pairing code]").trim();
      if (diagnostics) console.error(diagnostics);
      throw error;
    } finally {
      if (studio.exitCode === null && studio.signalCode === null) studio.kill();
      const exited = await Promise.race([studioExit.then(() => true, () => true), delay(3000, false, { ref: false })]);
      assert.ok(exited, "Owned Studio fixture did not exit");
    }
  }

  async function targets() {
    return (await client.send("Target.getTargets", { filter: [{ exclude: false }] })).targetInfos;
  }

  async function attach(id) {
    const { sessionId } = await client.send("Target.attachToTarget", { targetId: id, flatten: true });
    const evaluate = async (expression, awaitPromise = false) => {
      const result = await client.send("Runtime.evaluate", { expression, awaitPromise, returnByValue: true }, sessionId);
      assert.equal(result.exceptionDetails, undefined, "Fixture evaluation failed");
      return result.result.value;
    };
    return { id, session: sessionId, evaluate };
  }

  async function openPage(url) {
    const { targetId } = await client.send("Target.createTarget", { url });
    const page = await attach(targetId);
    await waitFor(() => page.evaluate("document.readyState"), "complete");
    await waitFor(() => page.evaluate("location.href"), new URL(url).href);
    return page;
  }

  async function openPopup(page) {
    await client.send("Target.activateTarget", { targetId: page.id });
    const url = await page.evaluate("location.href");
    const tab = (await targets()).find(target => target.type === "tab" && target.url === url);
    assert.ok(tab, "Chrome did not expose the owned tab target");
    await client.send("Extensions.triggerAction", { id, targetId: tab.targetId });
    const popup = await eventually(async () => (await targets()).find(target => target.url === popupUrl));
    return attach(popup.targetId);
  }

  async function closePopup(popup) {
    await client.send("Target.closeTarget", { targetId: popup.id });
    await waitFor(async () => !(await targets()).some(target => target.targetId === popup.id), true);
  }
} finally {
  server.close();
  process.removeListener("SIGINT", cancel);
  process.removeListener("SIGTERM", cancel);
  if (browser) {
    try {
      await client.send("Browser.close");
    } catch {
      if (browser.exitCode === null) browser.kill();
    }
    const exitedGracefully = await Promise.race([
      browserExit.then(() => true, () => true),
      delay(3000, false, { ref: false }),
    ]);
    if (!exitedGracefully) {
      browser.kill();
      const exited = await Promise.race([
        browserExit.then(() => true, () => true),
        delay(3000, false, { ref: false }),
      ]);
      assert.ok(exited, "Owned Chrome process did not exit");
    }
  }
  if (!installed && temporaryRegistration && await checkRegistration()) {
    await removeTestHost(temporaryRegistration);
    await checkRegistration(false);
  }
  const owned = await realpath(profile);
  assert.equal(owned, profile, "The Chrome test profile was redirected");
  assert.equal(dirname(owned), parent, "The Chrome test profile is outside the owned scratch directory");
  await rm(owned, { recursive: true, maxRetries: 5, retryDelay: 100 });
  console.log("Removed owned Chrome profile.");
  if (installed) {
    assert.deepEqual(await verifyInstalledHost(), originalHost);
    console.log("Verified the installed host, Studio and registration remained unchanged.");
  }
}

function connect(browser, signal) {
  let input = "";
  let nextId = 0;
  const pending = new Map();
  browser.stdio[4].setEncoding("utf8").on("data", chunk => {
    input += chunk;
    for (let end; (end = input.indexOf("\0")) !== -1;) {
      const reply = JSON.parse(input.slice(0, end));
      input = input.slice(end + 1);
      const receive = pending.get(reply.id);
      pending.delete(reply.id);
      if (receive) receive(reply);
    }
  });
  return {
    send(method, params = {}, sessionId) {
      if (method !== "Browser.close") signal.throwIfAborted();
      const id = ++nextId;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          pending.delete(id);
          reject(new Error(method + " timed out"));
        }, 5000);
        pending.set(id, reply => {
          clearTimeout(timer);
          if (reply.error) reject(new Error(method + " failed: " + reply.error.message));
          else resolve(reply.result);
        });
        browser.stdio[3].write(JSON.stringify({ id, method, params, sessionId }) + "\0", error => {
          if (!error) return;
          pending.delete(id);
          clearTimeout(timer);
          reject(error);
        });
      });
    },
  };
}

async function eventually(read, timeout = 6000) {
  const deadline = Date.now() + timeout;
  do {
    const result = await read();
    if (result) return result;
    await delay(50);
  } while (Date.now() < deadline);
  throw new Error("Browser fixture did not reach the expected state");
}

async function exactArtifact(variable) {
  assert.ok(process.env[variable], variable + " must identify the exact tested artifact.");
  return realpath(process.env[variable]);
}

async function verifyInstalledHost() {
  const home = join(localAppData, "ReflexCore");
  const manifest = join(home, "chrome-local-page-host.json");
  await checkRegistration(true, manifest);
  const current = JSON.parse((await readFile(join(home, "studio", "current.json"), "utf8")).replace(/^\uFEFF/u, ""));
  assert.match(current.Revision, /^[0-9a-f]{40}$/u);
  assert.equal(installedRoot, join(home, "studio", current.Revision));
  assert.equal(installedRoot, current.RuntimeRoot);
  assert.equal(exactStudio.dll, join(installedRoot, "ui", "bin", "Release", "net48", "ReflexCore.Studio.dll"));
  assert.equal(exactStudio.host, join(installedRoot, "target", "release", "reflexcore.exe"));
  assert.equal(await realpath(manifest), manifest);
  assert.equal(expectedId, "fkkilknmgniacnnomimlpdjakoekaklg");
  const binding = JSON.parse(await readFile(manifest, "utf8"));
  assert.deepEqual(binding, {
    name: "com.reflexcore.chrome_local_page", description: "ReflexCore Studio Chrome heading skill",
    path: exactStudio.host, type: "stdio", allowed_origins: ["chrome-extension://" + expectedId + "/"],
  });
  return Promise.all([manifest, exactStudio.dll, exactStudio.host].map(sha256));
}

async function checkRegistration(expected, path = join(registrationData, "ReflexCore", "chrome-local-page-host.json")) {
  const command = String.raw`
    $ErrorActionPreference = 'Stop'
    $name = 'Software\Google\Chrome\NativeMessagingHosts\com.reflexcore.chrome_local_page'
    $found = $false
    foreach ($hive in 'LocalMachine','CurrentUser') {
      foreach ($view in 'Registry32','Registry64') {
        $root = [Microsoft.Win32.RegistryKey]::OpenBaseKey($hive, $view)
        try {
          $key = $root.OpenSubKey($name)
          if (!$key) { continue }
          try {
            if ($hive -ne 'CurrentUser' -or $key.ValueCount -ne 1 -or $key.SubKeyCount -or
                $key.GetValue('') -cne $env:REFLEXCORE_EXPECTED_HOST -or $key.GetValueKind('') -ne 'String') {
              throw 'The Chrome host name is already in use. Leave the existing setup intact.'
            }
            if ($view -eq 'Registry64') { $found = $true }
          } finally { $key.Dispose() }
        } finally { $root.Dispose() }
      }
    }
    $found | ConvertTo-Json`;
  const { stdout } = await exec(powershell, ["-NoProfile", "-NonInteractive", "-Command", command], {
    env: { ...process.env, REFLEXCORE_EXPECTED_HOST: path },
    timeout: 15_000, windowsHide: true,
  });
  const found = JSON.parse(stdout.trim());
  if (expected !== undefined) assert.equal(found, expected, "Unexpected current-user host registration.");
  return found;
}

async function removeTestHost({ id, data, runtime }) {
  const script = fileURLToPath(new URL("../tools/Set-ReflexCoreChromeHeading.ps1", import.meta.url));
  const { stdout } = await exec(powershell, ["-NoProfile", "-NonInteractive", "-File", script,
    "-Action", "Disable", "-ExtensionId", id, "-RuntimeRoot", runtime], {
    env: { ...process.env, LOCALAPPDATA: data }, timeout: 15_000, windowsHide: true,
  });
  assert.deepEqual(JSON.parse(stdout.trim()), {
    host: "com.reflexcore.chrome_local_page", enabled: false, extension_id: id,
  });
}

async function sha256(file) {
  const digest = createHash("sha256");
  for await (const chunk of createReadStream(file)) digest.update(chunk);
  return digest.digest("hex");
}

function submitStudioCode(popup, code) {
  return popup.evaluate(`(() => {
    document.querySelector('#studio-form').parentElement.open = true;
    document.querySelector('#pairing-code').value = ${JSON.stringify(code)};
    document.querySelector('#studio-run').click();
  })()`);
}

function summaryStatus(popup) {
  return popup.evaluate("document.querySelector('#browser-status')?.textContent");
}

function fixturePng(width = 64, height = 32) {
  const u32 = number => {
    const bytes = Buffer.alloc(4);
    bytes.writeUInt32BE(number);
    return bytes;
  };
  const chunk = (type, bytes) => {
    const record = Buffer.concat([Buffer.from(type), bytes]);
    return Buffer.concat([u32(bytes.length), record, u32(zlib.crc32(record))]);
  };
  const header = Buffer.concat([u32(width), u32(height), Buffer.from([8, 2, 0, 0, 0])]);
  // RGB, one filter byte at the start of each row.
  const pixels = Buffer.alloc((1 + width * 3) * height);
  for (let row = 0; row < height; row++) pixels[row * (1 + width * 3) + 1] = 255;
  return Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"), chunk("IHDR", header),
    chunk("IDAT", zlib.deflateSync(pixels)), chunk("IEND", Buffer.alloc(0))]);
}

function imageStatus(popup) {
  return popup.evaluate("document.querySelector('#png-status')?.textContent");
}

async function selectPicture(popup, uhd = false) {
  await waitFor(() => summaryStatus(popup), "Paired. Waiting for your approval.");
  await waitFor(() => imageStatus(popup), "Review an image from this page.");
  await popup.evaluate("document.querySelector('#png-scan').click()");
  await waitFor(() => imageStatus(popup), "Choose an image to send for review.");
  assert.equal(await popup.evaluate("document.querySelectorAll('#png-results input[type=radio]').length"), 1);
  assert.match(await popup.evaluate("document.querySelector('#png-results label').textContent"),
    uhd ? / · 3840 × 2160 · /u : / · 64 × 32 · /u);
  assert.equal(await popup.evaluate("document.querySelector('#png-send').disabled"), true);
  await popup.evaluate("document.querySelector('#png-results input[type=radio]').click()");
  assert.equal(await popup.evaluate("document.querySelector('#png-send').disabled"), false);
  if (uhd) return;
  const checked = await popup.evaluate(`(() => {
    const result = () => document.querySelectorAll("#png-results input").length;
    const apply = (id, value) => {
      const field = document.getElementById(id);
      field.value = value;
      field.dispatchEvent(new Event("input", { bubbles: true }));
      return result();
    };
    const counts = [apply("png-shape", "portrait"), apply("png-shape", "landscape"),
      apply("png-height", "33"), apply("png-height", "32"), apply("png-size", "65")];
    document.getElementById("png-clear").click();
    return [...counts, result(), document.getElementById("png-send").disabled];
  })()`);
  assert.deepEqual(checked, [0, 1, 0, 1, 0, 1, true], "Filtering must clear a stale selection.");
  await popup.evaluate("document.querySelector('#png-results input[type=radio]').click()");
}

async function submitSummary(popup, code) {
  await waitFor(() => summaryStatus(popup), code ? "Enter the pairing key from Studio." : "Paired. Waiting for your approval.");
  assert.equal(await popup.evaluate("document.querySelector('#browser-media').checked"), false);
  if (code) {
    await popup.evaluate("document.querySelector('#browser-code').value = " + JSON.stringify(code) +
      "; document.querySelector('#browser-media').click()");
    assert.equal(await popup.evaluate("document.querySelector('#browser-media').checked"), true);
  } else {
    assert.equal(await popup.evaluate("document.querySelector('#browser-code').value === ''"), true);
  }
  await popup.evaluate("document.querySelector('#browser-send').click()");
  await waitFor(() => summaryStatus(popup), "Window summary verified by Studio.", 9_000);
  if (!code) {
    await popup.evaluate("document.querySelector('#browser-forget').click()");
    await waitFor(() => summaryStatus(popup), "Enter the pairing key from Studio.");
  }
}

async function waitFor(read, expected, timeout) {
  let actual;
  try {
    await eventually(async () => {
      actual = await read();
      return actual === expected;
    }, timeout);
  } catch (error) {
    if (actual === undefined) throw error;
    assert.equal(actual, expected);
    throw error;
  }
}

function status(popup) {
  return popup.evaluate("document.querySelector('#status')?.textContent");
}

function outline(page, id) {
  return page.evaluate("(() => { const style = getComputedStyle(document.getElementById(" + JSON.stringify(id) + "));" +
    "return [style.outlineColor, style.outlineStyle, style.outlineWidth]; })()");
}
