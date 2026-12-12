# Chrome Local Page

Chrome Local Page is an experimental, unpacked Manifest V3 extension for owned loopback pages. It supports a single workflow from the Chrome toolbar. Open **ReflexCore Local Page**, filter the visible headings, and select one to outline. **Stop** revokes the observation and asks the current document to remove its own outline.

## Authority and state

The extension uses `activeTab` and `scripting`. The real toolbar popup and its active tab are required for an observation. Only the main document of a loaded `http://127.0.0.1` page is eligible. Opening the popup URL in an ordinary tab does not authorize an observation. Chrome can retain `activeTab` across a same-origin transition. ReflexCore independently binds each observation to a tab, exact URL, document ID, session and a 60-second lifetime. A heading must also resolve to the original connected DOM element with the same label.

The scan visits at most 1,200 elements and displays at most 16 heading labels and 16 link labels, each at most 100 characters. It reports when the scan reaches a limit. Visibility uses the DOM's layout and CSS visibility checks. Text from form controls and editable regions is excluded. Page strings are rendered as text in the popup. There are no site permissions beyond the toolbar grant, storage writes, background capture, page-supplied scripts, form submission or navigation commands.

The sole page effect is a Web Animation that outlines the exact heading for five seconds. A separate injection confirms that the extension's animation is still attached to that element and reads its computed outline. A page style can prevent confirmation. If the popup disappears after dispatch, the already applied outline expires on its own. Tab changes, navigation and Stop end the local observation. Browsing data and the user's ordinary Chrome profile are outside this workflow.

## Owned Windows qualification

Run from the repository with Node 24 and a compatible development build of Chrome. The test selects the per-user Chrome binary by default. To use a different local binary, set `REFLEXCORE_CHROME_EXECUTABLE` for the process.

```powershell
node tasks/Test-ChromeLocalPage.mjs
```

The test creates a dedicated profile under ReflexCore's testing directory and hosts a fixture on an ephemeral loopback port. A pipe-only DevTools client loads the unpacked extension and invokes its normal toolbar action. Chrome's test-only flags stay in that child process. The fixture verifies the rendered DOM's computed style from the page's main world, independently of the extension's success message. The test closes Chrome and removes the profile it created.

On Windows, Chrome 158.0.8127.108 passed the toolbar grant, direct-popup refusal, bounded observation, hidden and editable/form content filtering, heading search, highlight, independent computed-style readback, Stop, node replacement, same-document and same-origin navigation, popup loss, CSS overriding the effect and tab closure. This is a headless browser fixture with a real extension action and popup. Qualification on an ordinary interactive Chrome window and Studio Native Messaging are separate milestones.

[Chrome toolbar grants](https://developer.chrome.com/docs/extensions/develop/concepts/activeTab) · [Document-targeted scripting](https://developer.chrome.com/docs/extensions/reference/api/scripting) · [Test-only extension commands](https://chromedevtools.github.io/devtools-protocol/tot/Extensions/)
