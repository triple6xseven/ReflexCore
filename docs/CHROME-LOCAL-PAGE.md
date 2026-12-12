# Chrome Local Page

## Check a Chrome window from Studio

The development extension 0.2.0 adds a read-only window check. Preview 5 does not include it. Use [the current-user host setup](#run-the-chrome-heading-skill-from-studio) with the matching Studio folder and unpacked extension. Leave other host registrations intact. A new installation path can change the unpacked extension ID. Disable the old registration with its matching original folder and ID before enabling the new one.

1. In **Agent → Chrome window summary**, choose **Pair Chrome**. Keep the private key local.
2. Open **ReflexCore Local Page** from the toolbar of a normal Chrome window. Paste the key under **Check this window**. Optionally select the media checkbox on an HTTPS or local test page. Click **Send window summary**.
3. Studio shows the sampled tab count, pinned, audible, discarded and grouped counts, and the time. The categories can overlap. **Refresh summary** asks for a fresh toolbar approval without entering the key again.
4. **Cancel check**, closing the panel or **Stop task** ends a pending request. **Forget pairing** in Studio and **Forget key** in the extension clear the saved connection. If a disconnect interrupts setup after one side saves, clear that side and pair again.

Each check is a single sample. Studio never infers a live connection from saved settings. The optional scan covers up to 1,200 top-document elements. It counts loaded images and videos with visible layout, including off-screen elements. It skips editable or form content, reports partial traversal and uses the largest observed image by natural pixel area. This is neither original-file resolution nor a download. No titles, URLs, image data or cookies cross the native bridge.

### Browser protocol and limits

The [toolbar](../browser/chrome/window-check.js) and its [event-driven worker](../browser/chrome/window-inventory.js) use the existing Native Messaging registration. The worker releases state after each inventory. Only the extension's trusted contexts can read its local pairing key. Studio saves the key and extension ID protected for the current Windows user. One profile can be paired at a time. Anyone with the key could copy it, so this assumes a trusted local user and installation. There is no browser account lookup.

The separate `reflexcore.browser.v1` exchange has fresh nonces on both sides. A derived channel selects a current-user pipe. [Studio](../ui/BrowserSummary.cs) checks the connecting executable path and both endpoints authenticate messages with HMAC-SHA256. The [native host](../src/chrome_heading/browser.rs) checks the registered extension origin, schema, request ID, bounds and age. It accepts one summary within five seconds of sampling and rejects future samples. Each frame is limited to 1,024 bytes. The browser has eight seconds for the exchange, Studio waits up to one minute for approval. A read already accepted can survive a late cancellation. No automatic replay, site grant or background collection is enabled.

Use the [Windows witness](../tasks/Test-ChromeLocalPage.mjs) with `--studio` to compare Studio results with independently enumerated page targets and image layout, restart Studio, change the roster, cancel, refresh without media and forget the pairing. See [Chrome Native Messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging), [tabs permissions](https://developer.chrome.com/docs/extensions/reference/api/tabs), [extension storage](https://developer.chrome.com/docs/extensions/reference/api/storage) and [worker lifecycle](https://developer.chrome.com/docs/extensions/develop/concepts/service-workers/lifecycle).

## Local heading workflow

Chrome Local Page is an experimental, unpacked Manifest V3 extension for owned loopback pages. Open **ReflexCore Local Page**, filter the visible headings, and select one to outline. **Stop** revokes the observation and asks the current document to remove its own outline.

## Authority and state

The extension uses `activeTab` and `scripting`. The real toolbar popup and its active tab are required for an observation. Only the main document of a loaded `http://127.0.0.1` page is eligible. Opening the popup URL in an ordinary tab does not authorize an observation. Chrome can retain `activeTab` across a same-origin transition. ReflexCore independently binds each observation to a tab, exact URL, document ID, session and a 60-second lifetime. A heading must also resolve to the original connected DOM element with the same label.

The scan visits at most 1,200 elements and displays at most 16 heading labels and 16 link labels, each at most 100 characters. It reports when the scan reaches a limit. Visibility uses the DOM's layout and CSS visibility checks. Text from form controls and editable regions is excluded. Page strings are rendered as text in the popup. The heading workflow uses only the toolbar grant. It has no persistent storage, background capture, page-supplied scripts, form submission or navigation commands.

The sole page effect is a Web Animation that outlines the exact heading for five seconds. A separate injection confirms that the extension's animation is still attached to that element and reads its computed outline. A page style can prevent confirmation. If the popup disappears after dispatch, the already applied outline expires on its own. Tab changes, navigation and Stop end the local observation. Browsing data and the user's ordinary Chrome profile are outside this workflow.

## Owned Windows qualification

Run from the repository with Node 24 and a compatible development build of Chrome. The test selects the per-user Chrome binary by default. To use a different local binary, set `REFLEXCORE_CHROME_EXECUTABLE` for the process.

```powershell
node tasks/Test-ChromeLocalPage.mjs
```

The test creates a dedicated profile under ReflexCore's testing directory and hosts a fixture on an ephemeral loopback port. A pipe-only DevTools client loads the unpacked extension and invokes its normal toolbar action. Chrome's test-only flags stay in that child process. The fixture verifies the rendered DOM's computed style from the page's main world, independently of the extension's success message. The test closes Chrome and removes the profile it created.

On Windows, Chrome 158.0.8127.108 passed the toolbar grant, direct-popup refusal, bounded observation, hidden and editable/form content filtering, heading search, highlight, independent computed-style readback, Stop, node replacement, same-document and same-origin navigation, popup loss, CSS overriding the effect and tab closure. The fixture uses headless Chrome with the real extension action and popup. The ordinary interactive Chrome profile remains outside this qualification.

[Chrome toolbar grants](https://developer.chrome.com/docs/extensions/develop/concepts/activeTab) · [Document-targeted scripting](https://developer.chrome.com/docs/extensions/reference/api/scripting) · [Test-only extension commands](https://chromedevtools.github.io/devtools-protocol/tot/Extensions/)

## Run the Chrome heading skill from Studio

The development Studio supports one exact heading lookup on a user-bound
loopback page. Build Studio and the Rust runtime from the same revision.
Load `browser/chrome` in an isolated Chrome development profile and note its ID from
**Manage Extensions**. Run the host setup once from PowerShell:

```powershell
.\tools\Set-ReflexCoreChromeHeading.ps1 -Action Enable -ExtensionId <extension-id> -RuntimeRoot .
```

For a quick manual check, start an owned page from a terminal with Node.js.
Open the printed address in the isolated Chrome profile and use
**ReflexCore QA heading** as the task. Stop the page with Ctrl+C afterward.

```powershell
@'
const server = require("node:http").createServer((request, response) => {
    response.setHeader("Content-Type", "text/html; charset=utf-8");
    response.end("<h1>ReflexCore QA heading</h1><h2>Another heading</h2>");
});
server.listen(0, "127.0.0.1", () => console.log("http://127.0.0.1:" + server.address().port));
'@ | node -
```

1. In Studio, open **Agent → Find a heading in Chrome**. Enter the exact
   heading and select **Start Chrome task**.
2. With the local test page active, open the Chrome toolbar extension.
   Expand **Run a Studio task**, paste the pairing code from Studio, and
   select **Run Studio task**.
3. Chrome outlines the sole matching heading for five seconds. Studio
   reports confirmation after the extension checks the document and
   reads the actual outline. An absent, ambiguous, or replaced target
   leaves the task without a confirmed highlight.

Use the same script with **Disable**, the same extension ID and runtime root
to remove that setup. It refuses to modify a different existing registration.
The host is opt-in and registered for the current Windows user. It allows one
exact extension ID. Each run uses a random single-connection pairing code
and a current-user local named pipe with a 60-second lifetime. The extension
requests a separate authorization immediately before the action. Closing the
popup, navigating, cancelling or losing the connection ends the task without
a success claim. An outline already authorized may briefly appear while
cancellation is in flight. Its effect expires within five seconds. The
extension receives the requested heading and returns a typed outcome. Page
text stays in Chrome.

Reproduce the WPF and Chrome verification together with
`node tasks/Test-ChromeLocalPage.mjs --studio`. Set the test Studio DLL and native executable paths with
`REFLEXCORE_CHROME_STUDIO_DLL` and `REFLEXCORE_CHROME_HOST_EXE`. The witness verifies the exact
page style independently of the extension receipt, waits for Studio's
confirmation, checks invalid pairing, absent and ambiguous headings, and
removes its owned Chrome profile and temporary registration.
[Chrome Native Messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging)
