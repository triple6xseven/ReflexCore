import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { once } from "node:events";
import { constants, createReadStream } from "node:fs";
import { access, copyFile, mkdir, mkdtemp, realpath, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const args = process.argv.slice(2);
assert.ok(args.length === 0 || (args.length === 1 && args[0] === "--studio"), "Use --studio to test exact Studio and native-host artifacts.");
const powershell = join(process.env.SystemRoot, "System32", "WindowsPowerShell", "v1.0", "powershell.exe");
const exec = promisify(execFile);
const exactStudio = args.length === 1 ? {
  dll: await exactArtifact("REFLEXCORE_CHROME_STUDIO_DLL"),
  host: await exactArtifact("REFLEXCORE_CHROME_HOST_EXE"),
} : null;

const localAppData = await realpath(process.env.LOCALAPPDATA);
const chrome = process.env.REFLEXCORE_CHROME_EXECUTABLE || join(localAppData, "Google", "Chrome", "Application", "chrome.exe");
const extensionPath = fileURLToPath(new URL("../browser/chrome/", import.meta.url));
const parent = join(localAppData, "ReflexCore", "testing", "chrome-extension");
await access(chrome);
await mkdir(parent, { recursive: true });
assert.equal(await realpath(parent), parent, "The Chrome test directory was redirected");

const fixture = '<h1 id="overview">Overview</h1><h2 id="restore">Restore procedure<span hidden>Private fixture text</span><textarea>Fixture form value</textarea><select><option>Fixture selected value</option></select><span contenteditable>Editable fixture value</span></h2>' +
  '<h2 hidden>Hidden heading</h2><a href="#restore">Recovery link</a><a href="#hidden" hidden>Hidden link</a>';
const server = createServer((request, response) => {
  const page = request.url === "/large" ? "<h1>Overview</h1>" + "<h2>Repeated section</h2>".repeat(40)
    : request.url === "/duplicate" ? fixture + '<h2 id="duplicate">Restore procedure</h2>' : fixture;
  const style = request.url === "/override" ? "<style>#restore{outline:none!important}</style>" : "";
  response.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" });
  response.end("<!doctype html><meta charset=utf-8>" + style + page);
});
const profile = await mkdtemp(join(parent, "owned-"));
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
  browser = spawn(chrome, [
    "--headless", "--no-first-run", "--no-default-browser-check", "--disable-background-networking",
    "--disable-component-update", "--disable-component-extensions-with-background-pages", "--no-proxy-server",
    "--remote-debugging-pipe", "--enable-unsafe-extension-debugging", "--user-data-dir=" + profile,
    "about:blank",
  ], { windowsHide: true, stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] });
  browserExit = once(browser, "exit");
  browserExit.catch(() => {});
  client = connect(browser, interrupt.signal);

  const version = await client.send("Browser.getVersion");
  const { id } = await client.send("Extensions.loadUnpacked", { path: resolve(extensionPath) });
  const popupUrl = "chrome-extension://" + id + "/popup.html";
  const page = await openPage(origin + "/");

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

  // Closing an observed tab leaves a separate fixture unchanged.
  const large = await openPage(origin + "/large");
  popup = await openPopup(large);
  await waitFor(() => status(popup), "Page scan reached its limit. Showing the observed headings and links.");
  assert.equal(await popup.evaluate("document.querySelector('#headings').children.length"), 16);
  await client.send("Target.closeTarget", { targetId: large.id });
  await waitFor(async () => !(await targets()).some(target => target.targetId === large.id), true);
  await waitFor(async () => !(await targets()).some(target => target.targetId === popup.id), true);
  assert.equal((await outline(page, "restore"))[1], "none");

  console.log(version.product + " verified toolbar grant, bounded visible observation, filtering, highlight, independent readback, Stop, node replacement, same-document and same-origin navigation, popup loss, unverified effect, and tab closure.");

  if (exactStudio) await qualifyStudio();

  async function qualifyStudio() {
    assert.match(id, /^[a-p]{32}$/);
    const data = join(profile, "registration-data");
    const runtime = join(profile, "runtime");
    const release = join(runtime, "target", "release");
    const stagedHost = join(release, "reflexcore.exe");
    await mkdir(join(data, "ReflexCore"), { recursive: true });
    await mkdir(release, { recursive: true });
    await copyFile(exactStudio.host, stagedHost, constants.COPYFILE_EXCL);
    assert.equal(await sha256(stagedHost), await sha256(exactStudio.host), "The staged host must match the exact build.");
    temporaryRegistration = { id, data, runtime };
    await nativeRegistration("Enable", temporaryRegistration);

    const studioPage = await openPage(origin + "/studio");
    const taskPopup = await openPopup(studioPage);
    await waitFor(() => status(taskPopup), "Select a heading to highlight it for five seconds.");
    await submitStudioCode(taskPopup, randomUUID().replaceAll("-", ""));
    await waitFor(() => status(taskPopup), "Studio task unavailable. Check the pairing code and connection.");
    assert.equal((await outline(studioPage, "restore"))[1], "none");
    await closePopup(taskPopup);

    await runStudioHeading({ page: studioPage, heading: "Restore procedure", scenario: "positive",
      chromeStatus: "Studio task verified. Heading highlighted.", studioStatus: "Chrome confirmed the heading highlight.",
      witness: async () => {
        assert.deepEqual(await outline(studioPage, "restore"), ["rgb(11, 109, 238)", "solid", "3px"]);
        assert.equal((await outline(studioPage, "overview"))[1], "none");
      } });
    await waitFor(async () => (await outline(studioPage, "restore"))[1], "none");

    await runStudioHeading({ page: studioPage, heading: "No such heading", scenario: "absent",
      chromeStatus: "No heading matched the Studio task.", studioStatus: "The heading was not found on the bound page.",
      witness: async () => assert.equal((await outline(studioPage, "restore"))[1], "none") });

    const duplicate = await openPage(origin + "/duplicate");
    await runStudioHeading({ page: duplicate, heading: "restore PROCEDURE", scenario: "ambiguous",
      chromeStatus: "Multiple headings matched the Studio task.", studioStatus: "More than one heading matched. Nothing was highlighted.",
      witness: async () => {
        assert.equal((await outline(duplicate, "restore"))[1], "none");
        assert.equal((await outline(duplicate, "duplicate"))[1], "none");
      } });
    console.log(version.product + " verified Studio pairing, computed browser highlight, Studio receipt, missing pairing, absent heading and ambiguous heading.");
  }

  async function runStudioHeading({ page, heading, scenario, chromeStatus, studioStatus, witness }) {
    const data = join(profile, "studio-" + scenario);
    const companion = join(data, "companion");
    await mkdir(companion, { recursive: true });
    const script = fileURLToPath(new URL("./Test-StudioChromeHeading.ps1", import.meta.url));
    const studio = spawn(powershell, ["-NoProfile", "-NonInteractive", "-STA", "-File", script,
      "-Studio", exactStudio.dll, "-Heading", heading, "-ExpectedStatus", studioStatus], {
      cwd: data,
      env: { ...process.env, LOCALAPPDATA: data, TEMP: data, TMP: data, REFLEXCORE_COMPANION_DIRECTORY: companion },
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
      const code = await eventually(() => {
        interrupt.signal.throwIfAborted();
        const pairing = stdout.match(/Chrome pairing code: ([a-f0-9]{32})(?:\r?\n|$)/)?.[1];
        if (!pairing && studio.exitCode !== null) throw new Error("Studio exited before creating a pairing code.");
        return pairing;
      }, 25_000);
      const taskPopup = await openPopup(page);
      await waitFor(() => status(taskPopup), "Select a heading to highlight it for five seconds.");
      await submitStudioCode(taskPopup, code);
      await waitFor(() => status(taskPopup), chromeStatus);
      await witness();
      const [exitCode] = await Promise.race([studioExit, delay(8_000, [], { ref: false })]);
      assert.equal(exitCode, 0, "Studio did not retire after verifying the heading.");
      assert.match(stdout, scenario === "positive" ? /Studio verified the Chrome heading\./
        : /Studio observed the expected refusal\./);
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
    const evaluate = async expression => {
      const result = await client.send("Runtime.evaluate", { expression, returnByValue: true }, sessionId);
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
  if (temporaryRegistration) await nativeRegistration("Disable", temporaryRegistration);
  const owned = await realpath(profile);
  assert.equal(owned, profile, "The Chrome test profile was redirected");
  assert.equal(dirname(owned), parent, "The Chrome test profile is outside the owned scratch directory");
  await rm(owned, { recursive: true, maxRetries: 5, retryDelay: 100 });
  console.log("Removed owned Chrome profile.");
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

async function nativeRegistration(action, { id, data, runtime }) {
  const script = fileURLToPath(new URL("../tools/Set-ReflexCoreChromeHeading.ps1", import.meta.url));
  const { stdout } = await exec(powershell, ["-NoProfile", "-NonInteractive", "-File", script,
    "-Action", action, "-ExtensionId", id, "-RuntimeRoot", runtime], {
    env: { ...process.env, LOCALAPPDATA: data }, timeout: 15_000, windowsHide: true,
  });
  assert.deepEqual(JSON.parse(stdout.trim()), {
    host: "com.reflexcore.chrome_local_page", enabled: action === "Enable", extension_id: id,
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

async function waitFor(read, expected) {
  let actual;
  try {
    await eventually(async () => {
      actual = await read();
      return actual === expected;
    });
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
