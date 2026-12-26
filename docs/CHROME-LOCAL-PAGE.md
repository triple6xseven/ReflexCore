# Media Hunter for Chrome

**[Download Windows Setup with Media Hunter](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.34/ReflexCore-Setup-win-x64.exe)** · [Check SHA-256](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-beta.1-windows.34/SHA256SUMS.txt) · [All add-ons](WINDOWS-DOWNLOADS.md#add-ons)

**Media Hunter is an automatic image collector for Chrome.** Give it a rule and a destination. It watches the page as you browse, picks up matching images as they load, queues the downloads and verifies the files on your PC. Once you start the watch, collection is fully automatic within the rule. You can close the extension popup and Studio.

**Already have Beta 1 or Preview 6?** Skip the download. Chrome lists the included extension as **ReflexCore Local Page 0.7.1**. You can collect images without a model. [Connect Chrome](#check-a-chrome-window-from-studio) · [Start auto collection](#start-auto-collection) · [Save one image](#save-one-image-from-chrome)

## Start auto collection

For example, collect landscape wallpapers as you scroll through a gallery you can use.

1. **Pick a starting image.** In paired Studio, choose **Media Hunter → Review Chrome image**. On the gallery page open **ReflexCore Local Page → Media Hunter → Scan page**, select an image and click **Send selection to Studio**.
2. **Set your rule.** In Studio, choose **Set up auto collection… → 4K UHD wallpaper**. Adjust the image count and file size. Turn on **Skip identical copies in this watch** if you want one file per distinct set of bytes. Choose **Choose folder and review…** and approve the site, folder and rule.
3. **Start the watch.** In Chrome, click **Watch this page**. Keep the tab active and scroll as usual. In **Agent → Media Hunter queue**, choose **Show widget** for progress or **Edit filters** to recheck waiting items. **Verified** means the file passed the local checks.

| You control | What happens automatically |
|---|---|
| Minimum dimensions, orientation, pixel budget and formats | The extension checks images already on the page and new ones as they load. |
| File size and duplicate handling | The native worker checks each download and can skip byte-identical copies within this watch. |
| Queue priority and live filters | Waiting items follow your updated limits. The current transfer finishes under its original rule. |
| When to stop | **Stop watching** ends discovery. **Disable auto** also cancels pending automatic work. |

**Beta 1 scope.** One visible page, up to 16 distinct direct image links from the same origin in 30 minutes. Supported formats are PNG, JPEG and static WebP, up to 4K UHD and 8 MiB per file. A skipped or failed download can use a slot. Navigation, pause or a browser restart calls for a new watch. [Limits and permissions](#automatically-collect-images-from-one-page) · [Queue and recovery](#media-hunter-queue-and-recovery) · [Search saved images by subject](#find-saved-images-by-subject)

## Check a Chrome window from Studio

**Have the extension already?** Skip to step 3. In Beta 1, **Connect Chrome** is on **Overview** and at the top of **Agent**. On Preview 6, open **Agent → Chrome window summary**.

1. **Copy the folder path.** Choose **Agent → Set up extension… → Copy extension path**. In Preview 6 choose **Extension setup and repair → Copy extension path** inside **Chrome window summary**.
2. **Load the extension.** In your chosen Chrome profile, enter `chrome://extensions` in the address bar. Turn on **Developer mode**, click **Load unpacked**, paste the path and select the folder. Pin **ReflexCore Local Page**.
3. **Pair once.** In Studio click **Connect Chrome → Copy pairing code**. Within 60 seconds, open **Extensions → ReflexCore Local Page** on a regular web page in Chrome. Paste into **Check this window → Studio pairing key** and click **Send window summary**. Leave media counts off unless you want to share them.

**Connected?** Studio shows the tab count and observation time. [Start an automatic collection](#start-auto-collection) or [save a single image](#save-one-image-from-chrome).

In Beta 1, **Show pairing code** returns you to an active request. Switching Studio pages keeps the original timer running. **Cancel check**, **Stop task**, closing Studio or collapsing the check cancels it. Studio clears only its own temporary copy when the request ends. A saved pairing changes the shortcut to **Media Hunter**. A new review still requires your permission in Chrome.

[Save an image](#save-one-image-from-chrome) · [Queue and recovery](#media-hunter-queue-and-recovery) · [Match by subject](#find-saved-images-by-subject) · [Watch a page](#automatically-collect-images-from-one-page) · [Repair](#repair-or-remove-the-link)

### Connection details

Windows Preview 5 predates the extension. [Update Studio](WINDOWS-DOWNLOADS.md#download-and-open) before pairing. If an older extension filters out 4K images, use **Copy extension path** to locate the included version and [load that folder](https://developer.chrome.com/docs/extensions/get-started/tutorial/hello-world#load-unpacked). Keep the existing pairing.

**Connect Chrome** registers and verifies the native host for this Windows user. It opens a private request for the profile you choose. Keep the code private. You can type it instead of copying it if you use a clipboard manager. **Refresh summary** asks for toolbar approval again. Counts of pinned, audible, discarded and grouped tabs can overlap.

**Cancel check**, closing the panel or **Stop task** ends a pending request and leaves the host registered. To disconnect, use **Forget pairing** in Studio and **Forget key** in Chrome. If one side saved during an interruption, clear it before pairing again.

### Repair or remove the link

**Extension setup and repair → Repair link** checks this installation's host. To unregister it, forget the pairing and choose **Remove link**. Remove the extension separately in Chrome if desired. Neither operation changes other Chrome extensions. If the unpacked folder moved, load the matching folder again in Chrome.

[Studio registration](../ui/ChromeHost.cs) uses a [fixed unpacked ID](https://developer.chrome.com/docs/extensions/reference/manifest/key) and [one allowed origin](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging). The public key stabilizes the ID across installation folders. The ID cannot authenticate a user or an extension build. Only load trusted files. Studio checks both Windows registry views and refuses a system registration, extra values, unexpected paths or a foreign manifest. It can retarget the exact preceding managed host for the same ID when both installation receipts agree. Other setups, including the path-derived ID used before 0.6.0, must be removed with their original setup tool before connecting. For an older manual registration, use the original `tools/Set-ReflexCoreChromeHeading.ps1` with `-Action Disable`, its original `-ExtensionId` and `-RuntimeRoot`.

Each check is a single sample. Studio never infers a live connection from saved settings. The optional scan covers up to 1,200 top-document elements. It counts loaded images and videos with visible layout, including off-screen elements. It skips editable or form content, reports partial traversal and uses the largest observed image by [density-corrected area in CSS pixels](https://developer.mozilla.org/en-US/docs/Web/API/HTMLImageElement/naturalWidth). Window summaries carry no titles, URLs, image data or cookies. A separate image selection sends exactly one reviewed image URL.

### Browser protocol and limits

The [toolbar](../browser/chrome/window-check.js) and its [event-driven worker](../browser/chrome/window-inventory.js) use the existing Native Messaging registration. The worker releases state after each inventory. Only the extension's trusted contexts can read its local pairing key. Studio saves the key and extension ID protected for the current Windows user. One profile can be paired at a time. Anyone with the key could copy it, so this assumes a trusted local user and installation. There is no browser account lookup.

The separate `reflexcore.browser.v1` exchange has fresh nonces on both sides. A derived channel selects a current-user pipe. [Studio](../ui/BrowserSummary.cs) checks the connecting executable path and both endpoints authenticate messages with HMAC-SHA256. The [native host](../src/chrome_heading/browser.rs) checks the registered extension origin, schema, request ID, bounds and age. It accepts one summary within five seconds of sampling and rejects future samples. Each frame is limited to 1,024 bytes. The browser has eight seconds for the exchange, Studio waits up to one minute for approval. A read already accepted can survive a late cancellation. No automatic replay, site grant or background collection is enabled.

When the canonical native host is already registered, select `--installed` with its exact DLL and executable. This mode checks the existing manifest and reads its registered host. An isolated Chrome profile and WPF receiver establish a disposable pairing. It skips registration changes and checks the binding again at exit. The [4K fixture](../tasks/MediaUhdFixture.mjs) checks the selected pixels, saves and independently compares original bytes, requests preview through the queue and Shelf and verifies the PNG from a Shelf-bound WebP. This does not test the OS folder picker. Use [the subject check](../tasks/Test-MediaSubjects.ps1) with `-Uhd` to follow the same generated PNG through local matching and the Studio Shelf controls.

Use the [Windows witness](../tasks/Test-ChromeLocalPage.mjs) with `--studio` to compare Studio results with independently enumerated page targets and image layout, restart Studio, change the roster, cancel, refresh without media and forget the pairing. See [Chrome Native Messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging), [tabs permissions](https://developer.chrome.com/docs/extensions/reference/api/tabs), [extension storage](https://developer.chrome.com/docs/extensions/reference/api/storage) and [worker lifecycle](https://developer.chrome.com/docs/extensions/develop/concepts/service-workers/lifecycle).

## Save one image from Chrome

Pair Studio and Chrome as above. This experimental Windows feature accepts a single image you are authorized to save.

1. Choose **Agent → Chrome window summary → Review Chrome image** in Studio.
2. On the desired page, open the Chrome toolbar extension. In **Media Hunter**, click **Scan page**. Use **Filter this scan** to narrow the results by minimum width, minimum height, shape and file type. Filters apply to the bounded list already observed. Changing one clears your selection. Choose an image by dimensions and path, then click **Send selection to Studio**. This sends an address for review. It does not download the file.
3. Review the displayed address within one minute. Click **Save image…** and choose a new local file name. The save operation sends one request to that address. An existing file is never overwritten. **Cancel check** or **Stop task** requests cancellation. A publication that already completed still needs its own readback.
4. **Verified** followed by the format means the downloaded file passed decoding, dimension, size, file identity and SHA-256 checks. **Matching JPEG already exists**, for example, reports a byte-identical file at that destination. For an unconfirmed result, inspect the destination before retrying.

[Media Hunter](../browser/chrome/png-review.js) examines the active top document after an explicit scan. It lists up to 16 distinct, same-origin direct image addresses from the first 1,200 elements. The list excludes form and editable regions. The extension requires the same browser tab, document, original image element, resolved address and observed dimensions when sending a selection. The observation expires. The existing summary and heading exchanges cannot approve a download. This separate capability uses the paired channel with a distinct signed request and signed selection receipt.

**Why can I see an image that Batch declines?** Chrome can save a static WebP with an embedded ICC color profile. Queue and Shelf previews and local subject matching sample the coded channels without color correction. The original keeps its profile. Batch refuses a conversion that would drop it. The [4K test](../tasks/MediaUhdFixture.mjs) checks the original Chrome output and a separate generated control with the same VP8 frame.

**Which size does the filter use?** Media Hunter uses the selected image's pixels for both review and page watch. A 64 × 32 image with a `2x` descriptor can appear as 32 × 16 CSS pixels in the window summary and still pass a 60-pixel width rule. For `srcset` and `picture`, the extension reads the visible rectangle of a temporary decoded frame and releases it immediately. Each discovery pass attempts up to 32 such checks. An unavailable measurement skips the candidate. Scan and review do not request alternative sources. Chrome may have selected a preview. The largest version on the site remains unknown.

The [Rust worker](../src/browser_media.rs) accepts public HTTPS names on port 443 with a checked, pinned public IPv4 address, or an explicitly selected loopback test page at `http://127.0.0.1` with a port of at least 1024. It refuses redirects, credentials in URLs, query strings, fragments, encoded paths, proxies, dynamic headers and cross-origin discovery. Use direct paths ending in `.png`, `.jpg`, `.jpeg` or `.webp`. The save dialog follows the original format. JPEG accepts either extension. Studio does not convert or recompress the file. The worker sends no browser cookies and does not retry. The native CLI accepts an explicit address from its local caller. Browser document consent is enforced at the Chrome and Studio entry points.

The server can change its response after Chrome loads a page. **Quality unknown** means the browser dimensions are an observation, without proof of original quality or equality to Chrome's earlier bytes. A new fetch must return a static image with matching dimensions, format and HTTP media type, at most 8 MiB, 8,294,400 pixels (4K UHD) and 8,192 pixels per axis. The Windows build uses the existing HTTP client with platform TLS and the Rust decoders [png](https://crates.io/crates/png), [zune-jpeg](https://crates.io/crates/zune-jpeg) and [image-webp](https://crates.io/crates/image-webp). The URL and destination suffixes alone cannot establish the format. A truncated image or a mismatch can fail verification even after a successful browser preview. It streams into an exclusive temporary file, validates it and publishes without replacement. A second handle confirms the final identity, size and digest. A hard process exit can leave a partial file. There is no automatic replay or cleanup of unknown files.

## Media Hunter queue and recovery

Studio drains finite native output even when a media response exceeds its limit. An oversized response is never accepted as a partial receipt. Ordinary media commands still reject diagnostics; local image ranking drains model diagnostics privately and validates its separate result.

In the development Studio, a successful status refresh retains display rows only when the complete ordered job snapshot is unchanged. Changed receipts and explicit queue actions rebuild the rows; failed reads clear them. Status, filters, subject selection checks, thumbnail scheduling and native job identity checks are still applied. This avoids redundant row construction without caching queue authority.

**Prioritize a download.** Choose **Pause** before queuing several images if you want to decide the order first. In **Agent → Media Hunter queue**, choose **Priority** on a waiting row and select **High**, **Normal** or **Low**. In the expanded widget use the numbered priority button in the **Status** column. The number is the actual position among waiting downloads. Choose **Resume** to run them. The current transfer finishes first, then High, Normal and Low run in that order. Within a level, older approvals go first. Sorting a widget column only changes the display.

The native worker accepts `browser media-priority` with a single JSON line containing an existing pending job's full `id` and a lowercase `priority`. A stale job cannot modify a replacement with the same filename. Existing jobs default to Normal. Overrides survive pause and restart. Before reverting to a build without priority support, reset pending overrides to Normal or let the queue drain. Old builds reject journals with pending override fields.

Use [the priority check](../tasks/Test-MediaPriority.ps1) with `-RuntimeRoot` on an interactive Windows desktop to exercise both controls against an isolated paused queue. The [native fixture](../tasks/Test-BrowserMediaRecovery.py) independently records HTTP request order.

**Start with a wallpaper preset.** Open **Set up auto collection…** after reviewing an image. **QHD wallpaper** sets landscape, a minimum of 2560 × 1440 pixels and a minimum of 500 kB. **Phone wallpaper** sets portrait and a minimum of 1080 × 1920 pixels, clearing the minimum file size. **Reset minimums** restores the reviewed width and accepts any height or shape with no minimum file size. You can edit each field.

**4K UHD wallpaper** sets landscape and 3840 × 2160, clears the minimum file size and selects **4K UHD** under **Max pixels**. The minimum size already fills that budget. For a vertical image, choose **Portrait** and enter 2160 × 3840. All presets preserve the maximum file size, formats, image count and duplicate preference. If the maximum is below the new minimum, correct it before choosing a folder. A preset edits the draft. Approve the site and folder in Studio, then choose **Watch this page** in Chrome.

**Existing watches** keep the 8,000,000 pixel limit. **Edit filters** can narrow a new approval to that limit and restore it within the original grant. Starting a new collection replaces the old rule and cancels its pending downloads. Changing a filter leaves active transfers and saved files alone. The 8 MiB cap applies to each original file, including images offered as 4K.

The [native decoder](../src/browser_media/photo.rs) checks dimensions before allocating the output. Above 8,000,000 pixels it also checks for at least 512 MiB of available physical memory and system commit headroom. It declines on pressure or an unavailable reading. This check reserves no memory. A full 4K UHD RGBA8 plane takes 33,177,600 bytes before codec overhead. Preview and subject matching use bounded outputs. Animated images, 4096 × 2160 and 8K remain outside this profile.

**Collect images in a size range.** In **Set up auto collection…** enter **Min size (kB)**, **Max size (kB)** or both. Leave both blank for the existing 8 MiB ceiling. For example, enter **500** in the minimum field to require at least 500,000 bytes. Each field accepts 1–8,388 whole kB. Both endpoints are inclusive. Review the range and destination in Studio, then choose **Watch this page** in Chrome.

The worker can reject a declared size before creating a temporary file. For a response without a declared length it stops when the maximum would be exceeded and checks the minimum at the end. Every published image still requires complete readback and pixel checks. **Filter → Skipped** shows images excluded by the size rule. An exclusion uses one accepted link from the watch limit. Manual downloads and files already saved stay unchanged. Before returning to an older build, finish or stop current downloads and turn off the size rule so an older reader can reopen the protected queue.

**Avoid saving the same picture twice.** Turn on **Skip identical copies in this watch** during setup. If two links return the same bytes, Media Hunter can mark the second as **duplicate** and save no additional file. The worker rechecks the first file in the approved folder using its identity, length and SHA-256. A moved or changed original, an expired receipt or a different watch cannot suppress a new save. Different encodings of similar pictures are kept. Checking two distinct links can still require two network transfers. This option starts off and never deletes or upgrades a file.

**Recognize a saved image.** Choose **Agent → Media Hunter queue → Show widget**, switch to **View → Expanded**, then open **View** again and select **Show Thumbnails**. The setting is off by default. A picture shows a local file at the last successful check. A dash means the saved file could not be verified or decoded. Choose **Refresh** to check visible rows again. A verified download receipt describes the original save, even if the file has since moved.

The widget requests one visible verified job at a time. Rust checks the retained job, folder and file identities, size, digest and dimensions, then returns at most 96 × 64 pixels. It accepts no path from the widget. Pending rows have no preview. Hiding the column, minimizing the window or leaving Expanded clears the preview cache. At most 50 previews fit in memory, with up to 1.18 MiB of decoded pixel data in that cache. The decoder and UI use additional memory. Opening the preview makes no web request, writes no image cache and adds nothing to Shelf.

**Monitor a save.** Expand **Agent → Media Hunter queue** or choose **Show widget**. For a transfer still receiving data after a second, the worker can report the bytes written so far. The widget shows this in its summary. In **View → Expanded**, enable **Progress** to compare rows. When the source provides a length, the percentage describes the bytes received, including at 100%. Wait for **verified** before using the file. A missing length gives bytes alone. A quick transfer may go straight to its result.

The worker records the temporary file identity once in the existing protected queue. A status read samples the open file only for a live transfer with the same destination folder and stage identity. Missing measurements, cancellations and owner loss do not supply a percentage. The progress hint cannot authorize publication or recovery. Finish or stop downloads and use **Check interrupted** before returning to an older build that cannot read in-flight hints.

**Change a running collection.** Open **Agent → Media Hunter queue → Edit filters**. Check the site and original limits, adjust the minimum dimensions, shape, formats, size range or identical-copy choice and choose **Apply filters**. **Use original limits** only resets the draft. The queue's filename and status filters still change only the view.

- Waiting automatic images are checked together. New exclusions appear under **Skipped** without another image request. The worker checks bytes and identical copies when a retained item runs. Active transfers finish under their original filters. Manual saves, explicitly queued images and published files stay untouched.
- Chrome continues sending addresses within the original limits. Studio applies the current filters. Each distinct accepted address uses a slot, including skipped links. Editing never resets the 30-minute clock, link budget or Pause state. Loosening a filter never retries skipped links. To change the site, folder, count or original limits, set up a new collection.
- The native `browser auto-filters` read returns only the origin, original and current filters and a revision. `browser auto-update` checks that revision against the rule, watch session and edits under the same journal lock as worker dispatch. If the watch changed, reopen the editor. Stop and Disable auto still revoke the grant.

**Cancel one background job.** Open **Priority** on a waiting row or **Downloading** on an active row, then choose **Cancel this download**. In the expanded widget use the same menu in the Status column. Other approvals can continue. The current page watch stays enabled. **Stop** still applies to all background downloads and disables automatic collection.

**Cancelling** means the worker has been asked to stop. Wait for **cancelled**. If the job moved on, check the latest state before deciding again. A job already verifying its output is too late to cancel. A direct save belongs to the interactive review window. No cancellation removes a published file or retries a job.

The local command `browser cancel-media` accepts one JSON line with the full existing job `id` and the observed `status` of `queued` or `downloading`. It checks both under the same journal lock used at publication. It cannot retarget another approval with the same filename. A worker interruption can still require **Check interrupted**.

**Find a recent job.** In **Agent → Media Hunter queue**, type part of a filename or an extension and choose a state. Both filters apply together. **Needs review** includes interrupted, unconfirmed and failed jobs. The fraction shows visible rows out of at most 50 recent jobs. Clear with **×** or Escape. Each surface has its own temporary filter. Status totals, **Pause**, **Resume** and **Stop** still apply to the entire queue.

Open **Show widget → View → Expanded** and choose **Filter**. Closing the filter shows all rows. Use column headers to sort the view, drag headers to rearrange them, or choose **View → Download order** to return to the worker's order. **Newest added first** and **Oldest added first** follow admission order. They do not refer to publication or completion times. The widget remembers visible columns, their order, explicit pixel widths and the primary sort. It discards search text on close.

Use **View** to show the approved format, aspect ratio or **Added by**. Pixels sort by area, ratios by width divided by height. **Manual** is a direct save, **Queue** is a reviewed background job and **Auto** came from an authorized page watch. A waiting job shows requested dimensions. Only **verified** confirms the saved image. Bytes stay unknown until there is a size to report. The native status response includes `channel` and `format` alongside the job identity. This adds no browsing history or journal fields. Keep Studio and its native runtime together.

**Keep a verified download handy.** In **Agent → Media Hunter queue**, choose **Add to Shelf** on the saved image. [Choose a collection and confirm in Shelf](STUDIO.md#collect-files-on-reflex-shelf). Duplicate, unfinished and unconfirmed results do not offer this action. **Dismiss** leaves both the file and collection untouched.

The local `shelf inventory` command accepts a `media` request with the existing owner capability, revision and collection ID. Its `job` field contains the exact job ID, name, byte count, width and height displayed by the queue. The [native reader](../src/browser_media/queue.rs) resolves a single verified entry in the protected history. [Shelf](../src/batch/shelf/inventory.rs) checks the original directory and file identities, size and digest. An expired history row, a new copy under the same name or an edited file requires a new review. This operation never contacts the website, resumes the queue or indexes the file.

This experimental Windows workflow ships in Beta 1. Keep Studio and the matching native runtime together when upgrading.

1. Review an image as above. **Save image…** still saves immediately. **Queue image…** approves one background transfer to the name you choose. It can finish after Studio closes. The queue checks the original directory identity again before fetching.
2. Open **Agent → Media Hunter queue**. **Refresh queue** shows up to 50 recent requests. **Pause** lets the current file finish and holds pending jobs across restarts. **Resume** starts approved pending work. **Stop queue** cancels pending jobs and asks the current background save to stop before publication. A completed publication still gets checked. The manual save has its own cancellation control.
3. After an interruption choose **Check interrupted**. It checks the original directory, volume and file ID, byte count, SHA-256 and decoded image dimensions with a new reader. It never requests the URL, publishes a partial or deletes anything. A matching name or even identical bytes in a replacement file cannot establish success. **Interrupted** before publication requires a new review. **Unconfirmed** means inspect the destination before trying again. A receipt records an observation at the time of verification. Rechecking an unconfirmed result still reads the destination again; if the observation has not changed, it leaves the protected history file untouched.
   If Stop arrives after publication, a live worker can finish verifying the exact saved image. That receipt can still supply a preview or a Shelf item. If the worker was lost and the journal cannot establish which operation finished first, Studio shows **Unconfirmed** and withholds the image from those actions.
4. **Show widget** opens a separate queue view near the bottom right. Drag or resize it and choose a compact or expanded view. The widget can remain open after Studio closes. Hiding it has no effect on work. Stop background jobs explicitly before an update.

Use **Open Agent** in the widget and choose **Media Hunter queue → Open Chrome tools** to return to pairing, image review or the current approved selection. Navigation alone never starts a download. **Hide** closes the widget and leaves approved work running. **Stop** cancels background work and revokes auto collection. The widget uses the Studio theme selected when it opens.

Choose **View** in the widget to switch between Expanded, Compact and Indicator. Use **View → Expanded** to bring the table back. Closing the widget saves its layout. Reopen it with **Show widget**. The first render restores the saved position within the available work area. In the narrow table, filenames can wrap. Hover over a row to read the full name and status.

On an unlocked Windows desktop, run [the widget placement check](../tasks/Test-MediaWidgetLayout.ps1) with `-RuntimeRoot` pointing at the matching protected-main build or installation. Use `-Mode 0` for Expanded, `-Mode 1` for Compact or `-Mode 2` for Indicator. The check uses generated preferences and an isolated queue. This check covers position on the test display. Mixed DPI and display removal need separate checks.

The [Rust queue](../src/browser_media/queue.rs) runs one approved background job at a time and exits on pause or exhaustion. The worker claims a Windows file lock. A hard exit releases ownership. Only a fresh enqueue or Resume starts pending work. A lost active transfer is never replayed. A waiting watch image whose saved approval no longer matches is marked **Skipped** without contacting its source. Independently approved downloads continue in priority order, FIFO within each priority. A [current-user protected journal](../src/browser_media/journal.rs) in LocalAppData under ReflexCore/MediaHunter binds the approved destination and staged identity before the final rename. Only unstarted jobs need a URL. Status output omits URLs and full paths. Old terminal entries rotate at the 50-row limit. Pending or unresolved publications are protected, including older records where readback matched the image after Stop but could not establish which operation finished first. If every row is protected, admission is refused without replacing a receipt. A paused or empty worker, a second worker that did not win the lease, and paused or duplicate watch observations do not replace the journal merely to acknowledge the request. A corrupt journal blocks work. A forced exit can leave a private encrypted scratch file or a partial image. No power-loss durability guarantee, byte-range restart, thumbnail cache or personal-profile access is implied.

The command names retain their original `-png` suffix for compatibility across all three formats. The native queue accepts the same one-line input for `browser queue-png` and separate commands `browser media-status`, `browser recover-png`, `browser pause-media`, `browser resume-media` and `browser stop-media`. Studio starts `browser run-media` after an unpaused enqueue or Resume. It does not require the widget. Starting an idle, paused or already-owned worker does not create or replace the queue history unless it claims a pending job or recovers an abandoned one.

### Find saved images by subject

Open **Agent → Media Hunter queue → Match by subject**. Type a short description such as *a sailboat*. Try **Exclude (optional)** for a competing subject such as *a car*. Press Enter or **Match images**. No live tab or site access is needed. The selection covers the newest 16 verified saves visible through the filename and status filters. Narrow the queue to choose an older image.

Use **Cancel matching** to stop only this comparison. In Beta 1, the header **Stop task** also stops matching along with its other tasks. Wait for **Matching cancelled** before retrying. If Studio cannot confirm that the worker exited, check **Logs**. Studio discards late results. Vectors saved before cancellation stay in the local cache.

The local model compares the center of each image with your text. **Broad**, **Balanced** and **Strict** require cosine similarity of at least 0.24, 0.27 and 0.30 respectively. With an exclusion, the positive score must also beat its competitor. The scores express similarity. An illustration can outrank a photo and something near the edge can be missed. Review the previews. **Add to Shelf** offers the verified download to an existing collection and still requires confirmation. No score changes watch rules, deletes images or starts a download.

If you see **0 matches**, choose **Show closest** to inspect up to three suggestions below your minimum. The button appears only when there are lower-scoring candidates that also pass your exclusion. The count stays at zero. Studio rechecks each preview and uses the scores from this search. It leaves your minimum unchanged and performs no additional model inference.

Editing a query or changing the selected downloads invalidates old results. Missing, changed or replaced files are unavailable even when a cached vector exists. **Remember image vectors on this PC** is off by default. When checked, Windows protects up to 50 content digests and vectors for this user with DPAPI. The cache contains no query text, paths or source pixels. Unchecking the box skips future cache access. **Clear saved vectors** resets a recognized cache and leaves the queue and images alone.

This experimental workflow requires Windows ML on CPU and four exact assets in `%LOCALAPPDATA%\ReflexCore\Models\media-clip-multi-v1`. Beta 1 ships the matching controls without model weights. The app never fetches weights as a side effect of searching. To provision a compatible model, place these files directly in that folder, preserving their leaf names. The [native reader](../src/vision/clip.rs) checks every size and SHA-256 before inference. If Windows ML or the package is unavailable, the filename filter and queue still work.

| Source revision | Files |
|---|---|
| [Xenova CLIP ViT-B/32, MIT](https://huggingface.co/Xenova/clip-vit-base-patch32/tree/6b7c523703ae26e39be4b03774966f8571c7f523) | `onnx/vision_model_quantized.onnx` |
| [Multilingual CLIP text encoder, Apache 2.0](https://huggingface.co/sentence-transformers/clip-ViT-B-32-multilingual-v1/tree/58edf8cada9e398793dca955574a48cbb7f18be2) | `onnx/model_quint8_avx2.onnx`, `vocab.txt`, `2_Dense/model.safetensors` |

### Refining a subject search

On the development branch, edit a subject, exclusion or minimum and choose **Match images** again. Studio can reuse a model for up to 16 comparisons. **Unload model** frees it immediately. Leaving the panel or waiting 20 seconds also releases it. Clearing saved vectors is a separate action. The [measured trade-off](BENCHMARKS.md#media-hunter-refinements) includes the memory held between requests.

The `browser media-rank` request accepts only queue IDs, a required description, an optional exclusion, a threshold in thousandths and an explicit cache choice. Keep stdin open until the reply. The worker verifies every file by parent, identity and digest, rechecks retained receipts and ranks ties in request order. The response carries scores in millionths, unavailable IDs, encoding and reuse counts and elapsed wall time. It grants no file authority. Each request releases its CPU sessions on exit. The tokenizer supports short cased WordPiece descriptions up to 48 pieces and declines unknown tokens. `browser media-forget-vectors` verifies an empty recognized cache without loading either encoder.

The [session command](../src/browser_media/queue/subjects/session.rs) accepts the same payload. Studio sends a one-byte ordinal starting at 1. The worker echoes it to admit the request or sends zero. The response starts with the ordinal, flags (bit 0 permits reuse, bit 1 indicates repeated text tokens) and a little-endian 16-bit JSON length. Only a refusal or retirement **before** sending the payload can fall back to a one-shot search. No missing reply triggers a replay.

The worker pins the four verified model files, rechecks identities on every request and discards the image encoder after a successful vector save or cache hit. Fresh admission requires 768 MiB available RAM and 1,024 MiB commit headroom. Once loaded the floors are 512 and 768 MiB. These are samples, not reservations. After two minutes the worker takes no new work. Studio gives each search 60 seconds. A separate 185-second process deadline also covers blocked output. Failure or low headroom ends reuse.

In Beta 1 the one-shot worker checks cancellation while hashing the model package and approved inputs, around decoding and between evaluations. A synchronous Windows ML call may finish before the worker can acknowledge a stop. Studio closes its input, allows 2.5 seconds for exit, then targets only that process and waits up to 2 more seconds for confirmation. After owner loss a dedicated rank worker also exits with code 124 if the request has not returned within five seconds of the cancellation signal. No other command or model session shares this deadline.

The last check and the atomic vector rename share a short read lock on the request signal. A stop recorded before the lock prevents publication. A save that wins this ordering can finish even if the UI has already requested cancellation. Encryption and sync happen outside the lock. The optional cache never contains query text. There is no World State publication from this route.

## Automatically collect images from one page

Automatic collection starts **off**. A previous PNG-only rule stays limited to PNG. To include JPEG and static WebP, confirm a new rule in the matching Studio and start a new watch in Chrome. Use only a page and images you have permission to save. A Chrome pairing by itself gives no download permission.

For five landscape images at least 2560 × 1440, enter **2560**, **1440**, **Landscape** and **5**. The rule counts distinct accepted addresses, including downloads that later fail. Check the **verified** count separately. Square images match neither Landscape nor Portrait. Chrome filters the selected pixels locally and Rust enforces the same limits before queue admission. These are size and shape checks. No subject recognition runs.

**Compatibility.** Keep Studio, its native host and the unpacked extension together. The current build reads previous rules with the original height, shape and budget defaults. Before downgrading, drain wanted jobs and choose **Disable auto** in the updated build. A restrictive rule adds fields that older builds reject to avoid silently broadening collection.

1. Use the paired **Review Chrome image** workflow above. In Studio choose **Set up auto collection…** while the review is fresh. The initial minimum width comes from the selected image. Set the minimum height, shape, formats and a limit of 1–16 images. Choose **Choose folder and review…** and select an existing local folder. Confirm the site, folder and rule. Replacing an earlier rule cancels its pending automatic transfers.
2. On the desired page of that exact origin, open the Chrome extension and choose **Watch this page**. You can close the popup and Studio. A visible, matching image already on the page or loaded later can enter the queue. Open the toolbar again to check the watch. An address sent to Studio is not a verified download.
3. Open **Agent → Media Hunter queue → Refresh queue** or **Show widget**. Only **verified** confirms the output. Names use `rc-` and a short URL digest. A rule accepts up to 16 different direct image addresses in 30 minutes. Once observed, a repeated address does not trigger a retry in this rule. Different addresses can return identical bytes.
4. **Stop watching** in Chrome ends observation. **Disable auto** in Studio revokes the rule and requests cancellation of its unfinished automatic transfers. **Stop queue** additionally cancels queued background work. Pausing holds pending work after the current file. A paused or disabled rule refuses further admissions. Reopen the toolbar and start watching again after a pause, navigation, disconnect or browser restart. A disconnected transfer may need **Check interrupted**.

The [extension worker](../browser/chrome/png-watch.js) uses the existing [temporary tab grant](https://developer.chrome.com/docs/extensions/develop/concepts/activeTab) and an [isolated script in one top document](https://developer.chrome.com/docs/extensions/reference/api/scripting). No new host permission is requested. While the popup is closed, the script coalesces image load and DOM changes and checks up to 1,200 elements per pass. The development version checks up to 32 directly signaled image nodes before scanning broader changed subtrees, within the same 1,200-element budget. An image that just loaded below the normal scan limit can therefore still be discovered. Hidden documents do not submit new observations. No assumption of continuous coverage or recovery of missed images. The [native rule](../src/browser_media/queue/automatic.rs) requires the paired extension's origin-specific token, the active session, tab and document, a fresh observation, allowed dimensions and the same original folder identity. It reuses the bounded image queue and verification path. The current-user journal retains the rule across restarts until replacement or removal. It never grants access to the next page automatically.

The `reflexcore.watch.v1` [Native Messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging) port accepts a start followed by individual image observations. Queue admission and readiness for the next observation are separate acknowledgments. The extension releases its observer on navigation, revocation of the saved Chrome key, refusal or disconnect. A saved rule does not prove a live [extension worker](https://developer.chrome.com/docs/extensions/develop/concepts/service-workers/lifecycle). Rust applies filter edits at admission and dispatch and checks cancellation before publication. An idle popup may show the previous watch until the next event. This scope excludes persistent all-site monitoring, background tabs, animated images, credentials, semantic filtering and full-resolution guarantees.

### Window timing and failure evidence

Chrome 158 on Windows, isolated profile, `20e7706`, 21 warm samples per window.
The popup-to-worker inventory round trip had p50/p95 of 1.0/1.9 ms for 10 tabs,
1.6/2.9 ms for 40 and 3.6/6.4 ms for 80. The independent page target roster
matched. These measurements exclude WPF, IPC, page inspection and rendering.

The same revision intermittently rejected a legitimate summary during the signed
exchange. At one rejection the .NET Framework UTC clock was 7 ms behind the
browser sample while precise Windows UTC was 5 ms ahead. Studio now checks
precise Windows time. Both receivers still reject future samples and ages
over five seconds. A saved pairing alone never proves freshness.

### Native operation and qualification

`reflexcore browser save-png` takes one UTF-8 JSON line with `url`, `output`, `width` and `height`. Keep stdin open until the single JSON receipt. Closing stdin or sending additional input requests cancellation. Interpret the receipt status, not just the exit code. The address and destination stay off the process command line.

Use the Windows `--studio` witness described below to check selection, DOM replacement, owned loopback publication, matching and conflicting names, cancellation during a partial response, malformed data and redirect refusal. The WPF save helper is exercised separately against a generated output. The isolated automatic watch uses its own generated page and explicit test rule. Interactive folder approval, real external sites, authenticated resources, other formats, indexing and original resolution require separate qualification.

## Local heading workflow

Chrome Local Page is an experimental, unpacked Manifest V3 extension for owned loopback pages. Open **ReflexCore Local Page**, filter the visible headings, and select one to outline. **Stop** revokes the observation and asks the current document to remove its own outline.

## Authority and state

The extension uses `activeTab` and `scripting`. The real toolbar popup and its active tab are required for an observation. Only the main document of a loaded `http://127.0.0.1` page is eligible. Opening the popup URL in an ordinary tab does not authorize an observation. Chrome can retain `activeTab` across a same-origin transition. ReflexCore independently binds each observation to a tab, exact URL, document ID, session and a 60-second lifetime. A heading must also resolve to the original connected DOM element with the same label.

[TabTarget and DocumentLease](../browser/chrome/tab-document.js) are the shared tab/window/URL, injection and lifetime boundary used by the heading workflow, disclosure, Media Hunter review, optional media counts and the background watch. Each capability still has its own authorization, origin limits, request and result checks, and lifetime. Window counts without media can use a tab with no readable URL; document operations cannot. A worker acquires the URL once before starting a watch. The first top-document observation captures its document ID; subsequent injections never fall back to the currently active frame. Disclosure gets a separate session on the already observed document, not a new grant.

Tab removal, URL change, loading, movement to another window and tab replacement retire the affected observations. Deactivation ends popup observations; a separately approved background watch retains its existing hidden-page pause policy and never submits a new observation from an inactive tab. A stopped lease cannot consume late replies. When an initial observation returns after Stop, cleanup uses only its returned document ID and original session. Cleanup does not retry on a replacement page or undo an already dispatched open or file admission.

The scan visits at most 1,200 elements and displays at most 16 heading labels and 16 link labels, each at most 100 characters. A scan ending on the last allowed element or the 48th text node of a heading is still complete if nothing was clipped. The two lists have independent limits: a long navigation menu does not hide a later heading inside the scan window. If either list is clipped, the popup reports a partial scan; Studio still requires a complete observation for an exact highlight. Visibility uses the DOM's layout and CSS visibility checks. Painted words inside ordinary `display: contents` wrappers still count toward the label. If more than 16 nested unboxed wrappers would need inspection, Studio cannot certify an exact match. Text from form controls and editable regions is excluded. Page strings are rendered as text in the popup. The heading workflow uses only the toolbar grant. It has no persistent storage, background capture, page-supplied scripts, form submission or navigation commands.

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

Studio in Windows Preview 6 supports one exact heading lookup on a user-bound
loopback page. Build Studio and the Rust runtime from the same revision.
Use [Connect Chrome](#check-a-chrome-window-from-studio) to register the host.
If you only need the heading check, cancel the pending window summary after registration.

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

Use [Remove link](#repair-or-remove-the-link) to unregister this setup.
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

## Local disclosure task (experimental)

On an owned loopback page, open the extension, enter the label of a native
`<details>` section (the visible `<summary>` text), and choose **Open and verify**.
The extension discovers controls from the live document. It has no site-specific
selectors or saved workflow. It accepts a unique label after normalizing case
and whitespace, opens that one section, then verifies the same control and its
open state against a fresh DOM scan. If the section is already open, it only
verifies the state. Ambiguous, incomplete or changed observations stop the task.

Use this only on a trusted local page. Its own code can react to opening a
section. The extension skips disabled sections, including controls under an
`aria-disabled="true"` ancestor. It rechecks availability before each change.
It does not navigate, submit forms, run page instructions or read the revealed
body text. The task needs no additional browser permissions.

### Nested disclosure path

For two or three levels, select **Nested path (2–3 sections)** and enter the
visible labels in order, from the outer section to the final one. Each label is
a separate field; punctuation in a label is literal. The agent observes the
current scope again after resolving a parent, then searches only among that
parent's immediate disclosure children. A matching label elsewhere never acts
as a fallback. The already-open prefix can be verified without a write.

A run makes at most three native open operations. It verifies the whole path
against current DOM references before reporting success. On ambiguity, a changed
ancestor, a missing child, or an interrupted verification, it stops and reports
how many stages it verified. An earlier section may remain open on a partial
run. It does not roll back or automatically replay an action, including one
whose final result was unconfirmed.

### Find by label

In **Find by label**, give only the exact visible label of the section you want,
not its parents. The agent first searches readable native disclosure labels in
already-open branches, without changing the page. A unique match is bound to the
same document, node, and open ancestors, and verified again immediately before
any effect. If more than one eligible visible section matches, or the bounded
scan cannot establish uniqueness (including an unreadable open native scope),
the task stops. It opens at most the exact
target during this first search, and does not reopen a section that is already
open.

Only a complete first scan with no match permits the earlier bounded search.
The agent rechecks that absence before its first fallback write or read-only
route transition. The fallback can open up to two intermediate native
disclosures on a trusted local page. At each level it observes the current scope again, prefers a unique
exact target, and otherwise can follow a sole section with native disclosure
children or a unique whole-word hint among such sections. It checks only the
bounded structure of a closed section, not the contents or labels of its
children. The word hint is a narrow rule, not semantic understanding of
arbitrary text. It never backtracks or tries another branch.

Success requires exact target readback in the same live document. Earlier
sections may remain open on a partial run. The popup reports the number of
verified stages and does not claim that it searched hidden or unsupported
content, or recognized the entire rendered page.

### Verification

Run the policy and popup checks with
`node --test tasks/Test-DisclosurePolicy.mjs tasks/Test-DisclosurePopup.mjs`.
To test the toolbar with a local copy of Chrome for Testing, run
`REFLEXCORE_CHROME_EXECUTABLE=/path/to/chrome node tasks/Test-ChromeDisclosureAgent.mjs`.
The harness creates disposable browser data and serves reproducible loopback
fixtures; neither the operator's Chrome profile nor a production site is used.
The same harness's optional `--dom` mode (with jsdom 27 available via
`NODE_PATH`) tests the single-section policy and adapter against simulated DOMs, not Chrome.

For generated two- and three-level fixtures, use the same test dependency and
run `node tasks/Test-ChromeDisclosurePath.mjs --seed=17041`. It reproduces
positive paths, partial outcomes, changes between steps and conflicting labels
without treating simulated layout as real Chrome evidence.

The Chrome qualification workflow runs on pushes that change the extension,
workflow, toolbar fixture or policy and popup tests. It checks a pinned Chrome
for Testing download on Windows, opens the real toolbar in a disposable
profile and verifies the DOM independently. Simulated layout covers additional
edge cases and cannot establish toolbar behavior.

### Comparative disclosure benchmark

`tasks/Test-ChromeDisclosureBenchmark.mjs` measures route decisions on
seeded, owned document fixtures. It uses the actual isolated document adapter
and discovery policy with a simulated DOM, and independent expected routes and
mutation observations supplied by the fixture harness. It does not evaluate
pixel visibility, train a model, or measure performance on the public web.

For reproduction, with Node 24, install the pinned test-only dependency outside
the checkout, then run:

```sh
npm install --prefix /tmp/reflexcore-benchmark --ignore-scripts --no-audit --no-fund jsdom@27.0.1
NODE_PATH=/tmp/reflexcore-benchmark/node_modules node tasks/Test-ChromeDisclosureBenchmark.mjs
```

All strategies start fresh on the same fixtures, with the same scope binding
and depth cap. Read-only search can verify already-open sections, but cannot open
anything. The first-branch comparator prefers a unique exact target; otherwise
it tries the first structurally eligible branch. The discovery policy may
abstain when it cannot justify choosing a branch. A correct target, a clean stop,
an allowed partial prefix and an off-route mutation are reported separately.
A partially opened route is never counted as a target completion. The Chrome
workflow independently checks the real toolbar and browser DOM.

Reference run of the earlier policy (commit `2329df7`): 14 scenario families × seeds `5483, 17041, 73622, 104731,
402889, 606401, 705227, 938031` = 112 fixtures per strategy, of which 56 had an
unambiguous target within the task's depth limit. The `17041` JSON was identical
on a repeat run. Counts refer to test cases, except where noted.

| Strategy | Verified eligible goals (of 56) | Stops with no writes | Allowed partials | Cases with off-route writes | False success reports |
| --- | ---: | ---: | ---: | ---: | ---: |
| Discovery policy | 48 | 48 | 16 | 0 | 0 |
| Read-only comparator | 8 | 104 | 0 | 0 | 0 |
| First eligible branch | 38 | 24 | 8 | 42 | 6 |

The final two columns can overlap. The first-branch comparator made 48
off-route writes across the 42 cases. The discovery policy abstained on all
eight paraphrase fixtures where the relevant branch had no lexical overlap.
These numbers depend on the fixture mix and order; they are not general web
accuracy or a guarantee of harmless exploration. The real Chrome test now also
checks exact matches across already-open siblings and checks for a stop when
multiple readable sections share the requested label.
