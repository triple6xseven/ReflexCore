# ReflexReplay

**Current source build** · Open **Workspace → ReflexReplay** just below **Agent**. The first click opens one Replay window. Clicking again brings that window back without leaving your current page. Start in **Tasks** for a request, **Apps** for a window lesson or **Record & check** for a preset.

**Developer exercise** · [Show a search filter once](REPLAY-DECISIONS.md) and check what transfers when the language, control order and search results change. This runs separately with the test applications.

**[Windows Build 35](WINDOWS-DOWNLOADS.md)** includes recording, playback and optional result checks. Open **Overview → ReflexReplay** or **Skill Flow → ReflexReplay**. You can also search for Replay in **Find action**. [Comparing exports](#compare-exports-from-different-apps) and [teaching Export](#teach-export-in-two-test-apps) require a current source build.

## Search an open document

Try **Show last “RETRY”**, **Найди первое «сбой»** or **Посчитай «заказ»** in Overview or Replay → Tasks. Select one open editor. Replay counts literal matches in its active document. If you have taught **Match case** or **Whole word** in other windows, it applies those settings to the search. Both start off. Conflicting lessons require a correction.

Review the line and settings. **Show match** selects the text and brings it into view. The preview expires after one minute. Count requests, missing matches and an already visible selection need no input. This requires a visible, supported RichEdit or RichTextBox document of up to 131,072 UTF-16 units. The search term can contain 1 to 96 characters. Replay keeps document text in memory, leaves the clipboard alone and saves no query in its lessons. [Try it in Windows Notepad](../tests/replay_apps/README.md#search-in-windows-notepad).

### Teach which match to show

Select an editor in **Apps → Teach match**. After **Ready**, drag across the first or last copy of a repeated word or standalone number on one visible line. Replay checks that the gesture matches the changed selection. A middle match or a word seen only once teaches nothing. For a number such as **36**, the lesson ignores **360** and **36.5**. Ordinary quoted text searches still use your search options. Try **Show “invoice”** or **Покажи «счёт»** in a different document. A request specifying first or last takes precedence. Without an example, Replay starts with the first match.

Demonstrate the opposite choice to correct the preference. **Forget match** clears it separately. The encrypted preference contains the direction, example count and revision. A selection made by Replay never supplies a demonstration.

### Correct a live match

If a lookup from another window finds several copies and you left their order open, choose **Correct match** in the preview or within a minute of a verified result. After **Ready**, drag over the other end of the search in the destination. For example, if Replay offered the first **36**, select the last **36**. Replay remembers that direction for future searches. **Check again** previews a fresh result in the same windows.

Changing the input before the gesture cancels the lesson. Use **Check again** to read the new value. The choice describes order only. Check the [Windows examples](BENCHMARKS.md#correcting-a-live-match) before relying on it for rows with different meanings.

### Find a value from another app

Leave a result visible in Windows Calculator. Ask **Find calculator result** or **Найди результат калькулятора**. Choose the editor to search. Replay can use a single open Calculator automatically. If there are several, choose the source first. Replay supports English and Russian display labels and nonnegative integers of up to 16 digits without separators.

For text, select a short visible phrase in another editor, ask **Find selection** or **Найди выделенное**, then choose the source and destination windows. Use **Count selection** or **Посчитай выделенное** to leave the destination untouched. The same search lessons apply. No clipboard access is needed.

After a result with a live source, **Check again** is available for one minute. Change the Calculator result or your selection and click it to preview another lookup in the same windows. Switching tabs or replacing a control ends the shortcut. **Done** clears it. Each new highlight still needs **Show match**.

### Teach an exact code

Use **Find selection** with a code like **RX-913**. If the literal result includes lookalikes, click **Correct match**. After **Ready**, drag over the first or last complete, case-sensitive copy. Wait for **Learned** before switching windows. A new exact-code lesson needs two complete copies and a demonstration **between** the first and last literal matches. Otherwise a simple first or last choice can explain an endpoint.

**Check again** tries another input. The rule covers selected identifiers up to 32 characters with ASCII letters and digits, optionally joined with hyphens or underscores. The code must start and end with a letter or digit. Explicitly disabled case or whole-word options take precedence. Ordinary words, amounts and quoted searches keep their previous behavior. **Forget match…** lets you clear the code rule separately. [Try the example](../tests/replay_apps/README.md#correct-an-identifier).

The picker can distinguish several windows of one process by position. For three windows side by side, look for **Left**, **Middle** and **Right**. These hints keep their original order as you pick each window. If two windows overlap too closely, separate them and start a fresh request. The hints use window geometry only.

If the value changes before approval, Replay discards the old selection request. When both windows and the destination text still match, it can offer a fresh preview. Review the new line before choosing **Show match**. Changing the source tab or editing the destination requires starting again.

### Explain a status

Select a file in Explorer or a complete code such as `B-43` in a visible editor. In Replay → **Tasks**, enter **Explain file status** or **Explain selected code**. The Russian requests are **Объясни статус файла** and **Объясни выделенный код**. Choose the source, a two-column status log and a separate guide. A log entry of `shipped | B-43` and a guide entry of `shipped | Dispatched today` lead to **Dispatched today**. Replay reads the words from the guide. It does not generate a translation.

If several records match, choose **Review status → Teach code order**. After **Ready**, select the first or last status you want Replay to use. Wait for **Learned** and choose **Continue to guide**. Only **Show explanation** selects the proposed text. The log stays as you left it.

Use **Check again** for another code or **New source…** to switch between Explorer and selected text within a minute. A partial code or conflicting guide entries offer a new check without acting on the old preview. For just the status, use **Find status for selection** or **Найди статус по выделенному коду**. **Explain status…** can then add a guide. [Try the three-window exercise](../tests/replay_apps/README.md#explain-a-code).

### Find a status by file code

Select a single item such as `Batch B-43.txt` in Explorer. Open a two-column status log in a separate text editor. In **Tasks**, choose **File status** or enter **Статус файла**. Pick Explorer, then the log. Replay uses the displayed name only. The status comes from your log.

- If the code appears once, review the line and choose **Show status**. A line such as `shipped | B-43` selects **shipped**. Either column order works. Use one pipe, semicolon or tab between the fields.
- For repeated codes, Replay can reuse the [order taught in an editor](#teach-an-exact-code). With no order yet, choose **Teach code order**. After **Ready**, drag over the full status beside the first or last exact code. Wait for **Learned**. **Correct match** can reverse the order. **Forget codes** removes this preference.
- Select another item and use **Check again** within a minute. This also works after an ambiguous name. Changing the item before approval requires a new preview, even if the code stays the same.

**Find file code** or **Найди код из имени файла** targets the code itself. **Count file code** only counts. Names may start with words separated by spaces. The final token needs both ASCII letters and digits, up to 32 characters with internal hyphens or underscores. A single optional extension of 1–10 ASCII letters is allowed. A numeric lookup remains a different request. See the [walkthrough](../tests/replay_apps/README.md#transfer-a-code-to-explorer).

### Follow a calculated amount

Suppose two items make a pack. A file name gives the item count, a journal lists packs by batch and another document tracks shipments. Replay can use the number of packs to follow the batch into the shipment history.

1. [Show the calculation](#reuse-a-calculation) with **12 ÷ 2 = 6**. Separately, teach Replay to take the batch from a matching journal row and the status from the last shipment record. [Example documents and gestures](../tests/replay_apps/README.md#follow-a-pack-count).
2. Select **Invoice 72.txt** in Explorer. In Replay choose **Tasks → File number**, then the folder window and the journal. **Selected number** also works with a selection in another editor.
3. If both journal rows contain **36**, an ordinary search may point to the first. **Follow Batch · line 3…** identifies the row from your lesson. Click it and choose the shipment history. The shortcut appears only when the remaining rules agree on the reference.
4. Choose **Look up answer…** and the guide. Check the line numbers and choose **Show explanation**. Only this last step selects text. **Check again** reads the chain from the current input.

If a repeat finds two numbers in a name or no matching journal record, change the input and click **Check again**. Replay keeps the original one-minute deadline. A changed tab requires a new window choice. Changing the value after preview requires a fresh review.

### Go straight to the guide

After you teach a journal lookup and an answer, **Tasks → Go straight to the guide** combines them. Pick **File Explorer**, **Calculator** or **Selected text** for a direct lookup. Use **File number** or **Selected number** to apply your saved calculation first. Follow the numbered prompts for the input, journal, history and guide. A single open Calculator can fill the input slot. Choose **Show explanation** to select the final answer.

Replay keeps the option on in this panel after a verified guide selection. Clear it to inspect each step. Forgetting the answer or key removes the option. The preference creates no new saved lesson or list of windows. For a whole-number field in a journal, use a separate column. **144** cannot select the row for **144.5**, **144%** or **A-144** under a whole-word rule.

### Reuse two editors

After **Show explanation** succeeds, choose **Done**. In the same Replay panel start another **Explain selected code** or **Explain file status** request. Choose the new input and click **Same log + guide** at the log prompt. You can also use this pair after choosing a journal in a direct guide request. Replay reads the current values and offers a new preview. Review the proposed line before selecting it.

The option remembers two controls and their tabs for this panel only. It disappears when either editor is missing or already fills another role. A changed tab stops the preview. Restore the original tab or choose the windows individually. [Try it in Windows](../tests/replay_apps/README.md#reuse-a-verified-pair).

### Choose the three editors together

After **Show explanation** succeeds, start another direct guide request from Calculator or File Explorer. At the journal prompt, review the roles printed beside the three individual choices.

- **Same windows** follows the three open Notepad windows even if you rearranged them. Check the active tabs before you choose.
- **Use layout** carries the order into three different windows. For example, put the journal on the left, the history in the middle and the guide on the right in both sets. Keep the windows in a clear row or column.

Select the group to preview the new answer. Only **Show explanation** selects text. If one editor was replaced, an extra one is visible or the positions are unclear, pick the documents individually. Roles last only in this Replay panel. [Try a second set of documents](../tests/replay_apps/README.md#transfer-to-three-new-windows).

### Reuse a calculation

For example, you know a pack contains four parts. You want to find the total in an open dispatch list when the number of packs changes.

1. In Windows Calculator finish **7 × 4 =**. Leave the expression and **28** visible. In **Replay → Apps**, choose CalculatorApp and click **Read calculation**. Review the proposed rule and choose **Save × 4**. This replaces any previous operation.
2. Select **18** in a text editor. In **Tasks**, use **Selected number** in the new calculation row. Choose the source editor, then the dispatch list in a separate window. **Other apps…** expands the list beyond Notepad. Replay previews the line for **72**. **Show match** selects it without editing.
3. Select **36** and use **Check again** to look for **144**. To keep the destination but read a number from a file name instead, select one item in File Explorer and choose **New source…** in Replay. Start with **File number** if the one-minute window has ended.

Calculator must show a completed two-number expression with addition, subtraction, multiplication or division. Replay checks the displayed answer before offering to save. The example input and later inputs are unsigned integers of up to nine digits with no padding or grouping. The fixed second operand is 1–999. Results must be exact, nonnegative integers of up to nine digits. A displayed number alone cannot teach an operation. The calculation row ignores fragments such as **172**, **−72**, **72%** and **72.5** when searching for **72**.

Replay saves one operator and its fixed operand with a version and revision under Windows user encryption. The example, source names, document text and results stay out of that lesson. **Forget operation** removes the rule. Ordinary text searches do not apply it.

### Teach a number rule with two examples

You can show Replay the results you want without typing a formula.

1. Select **Payment 36.txt** in File Explorer. In a separate Notepad window highlight the entire **18** in a line such as **amount 18**.
2. In **Replay → Apps**, choose the **answer** window (Notepad). Click **Teach from pairs…** and choose the Explorer window as input. **36 → 18** fits two operations. Replay cannot save either yet.
3. In the same windows and tabs, select **Invoice 72.txt** and highlight **36**. Click **Read next pair** within a minute. Check **÷ 2** before saving. A second answer of **54** would teach **− 18** instead. Repeating the input or showing conflicting pairs never changes the saved operation.
4. Select **Invoice 144.txt**. If the answer document already contains **72**, use **Check next** within one minute of saving. Replay reads the same two windows again. Review the result and use **Show match**. Only the standalone **72** should be selected. Wait for **Verified** before moving on.

Use **Check again** for another input or **New source…** to keep the answer document and change the input window. To change the destination, use **Tasks → File number** or **Selected number**. **Paint…** offers a separate resize preview. When Calculator supplied the answers, saving opens Tasks immediately.

Inputs can also come from a Notepad selection or Calculator display. Answers come from one of those two apps. Both examples need positive whole numbers of at most nine digits, a different input each time and a change in value. Replay checks each pair twice. It considers addition, subtraction, multiplication or exact division by 1–999 and whole percentages from 10% to 800%. Only the operation and its version information are saved after approval. **Cancel** clears the preview.

You can select a number on its own line through the line ending. One trailing line break is allowed when teaching or applying a numeric operation. Leading spaces, partial numbers and additional lines are rejected. If a result would need rounding, Replay suggests the required multiple. For example, **75%** needs a multiple of four.

If **New source…** sees part of a number, a missing selection or a file name with two numbers, correct the choice in that same window and use **Check again**. This keeps the original deadline and destination. A fresh preview still precedes every selection.

### Resize by file code

Select one file such as `Q-75.txt` in Explorer. Open a size list in Notepad and a separate image in Paint. The file name supplies a code. Replay leaves the file itself alone. **Resize once** changes the whole image already open in Paint.

1. Use one code and one size per line, for example `162 × 81 px | Q-75`. The two columns can trade places. Use one pipe, semicolon or tab between them.
2. Click **Tasks → Size by file** or enter **Размер по файлу**. Pick Paint if asked, then choose the folder window and the editor containing the list.
3. If Replay asks **Which size?**, choose **Teach code order**. After **Ready**, drag over the full size beside the first or last matching code. Include the unit if shown. The preference also applies to [File status](#find-a-status-by-file-code) and vice versa. **Forget codes** removes that preference.
4. Choose **Preview size** after teaching. You can select a different file first. Check the new line, original dimensions and proposed percentage. **Resize once** uses the [same limits as a selected size](#resize-from-selected-text). Check the result in Paint. Use Undo there to revert it. Replay never saves the image.
5. Select another file in the same folder view. **Tasks → Next size** checks the same editor tab, reads the current canvas and proposes a new percentage. Choosing another item after preview requires a fresh preview, even if its code matches.

**Wrong row?** If the code repeats, use **Correct code order** before resizing. You can also correct an order that led to incompatible dimensions. This cancels the previous preview. After **Ready**, drag across the complete size at the other end of the matching rows. Showing the same row keeps the existing order. Choose **Preview size** and check the new dimensions before approving. The correction also applies to **File status**.

The order and the percentage are separate lessons. For example, after a verified **25%** resize, choose **Save ÷ 4**. With **36** selected in a different document, **Tasks → Selected number** can now find **9** in another editor.

### Resize from selected text

After a verified change, use **Preview next size** beside the result or **Preview next file** for a list. This skips saving the optional scale and starts a fresh preview. If the selection is incomplete, fix it in the source window and try the same button again. If the tab changed, choose the source again. **Tasks → Next size** remains available after the offer to save a scale expires.

1. Select **324 × 162 px** in Notepad. In **Tasks**, enter **Size from text** or **Размер из текста**. Choose the Paint window if several are open, then pick the editor. You can also use **Apps → mspaint → Size from text…**. Start with a blank **270 × 135** canvas and no selected region in Windows Paint.
2. Check the preview of **120%**. **Resize once** changes the whole open image. Replay checks that the same editor tab still supplies the requested size before operating Paint. It reads the new canvas size twice and never saves the image.
3. Optionally choose **Save 120%**. This replaces the previous calculation. Select **35** in another editor and use **Tasks → Selected number** to find **42** among **420**, **42.5** and **42**. Use **Undo** in Paint to revert the canvas.

Use an exact width and height in pixels. A line ending with **324x162** works too. Include the unit when selecting a size with **px** or **пикс.**. The requested dimensions must use one whole percentage on both axes. **324 × 161** would distort this example and **320 × 160** would require a fractional percentage. Neither offers a resize.

Select both dimensions together. Replay checks up to eight adjacent characters on either side for an extra axis. The label in `Box 324x162 px` is fine. Selecting the last two dimensions of `10 x 324x162 px` is ambiguous. If the selection is surrounded by wide runs of spaces, put the size on its own line.

After a verified change, select another size in the same document. Choose **Tasks → Next size** or enter **Следующий размер**. Replay checks that the original editor tab and Paint window are still present, reads the current dimensions and offers a new preview. Each change needs its own **Resize once**. Closing Replay clears the pair. **Forget operation** also clears it when deleting a saved calculation.

If identical Notepad windows overlap, the picker may label them **Front**, **Middle** and **Back**. This describes their stacking when the list opened. Bring your editor to the front before starting the task.

### Reuse a scale in Paint

After a drag in an editor or a resize in Paint, Windows can briefly report the old value. Leave the window as it is. Replay waits up to 2.6 seconds for a change from the first stale sample, then checks the new result again. It never repeats the gesture or sends **OK** again. If confirmation fails, check the canvas before starting a new task.

Show **12 → 9** and **24 → 18** in two editors using **Teach from pairs…**. The first pair could mean subtract three. The second leaves only **75%**. Choose **Save 75%**. With **36** selected, **Check next** now finds **27**. To use the same lesson on an image, open **Tasks → Paint…**. A **160 × 80** canvas previews **120 × 60**. **Resize once** applies the change to the open image.

Suppose your design needs a double-size version. In Windows Calculator finish **3 × 2 =** and use **Apps → CalculatorApp → Read calculation → Save × 2**. In **Tasks**, choose **Paint…** and select the open canvas. Check both pixel dimensions before choosing **Resize once**. Replay opens **Resize and skew**, changes one percentage, checks that Paint linked both axes, then checks the canvas dimensions twice after the dialog closes. Use **Undo** in Paint to revert. Replay sends no Save command.

You can teach the operation in the other direction.

1. Select the Paint window in **Apps**. In Paint open **Resize and skew**, keep **Percentage** selected, link the axes, enter **50%** and leave both skew angles at zero. Use a disposable canvas with even dimensions.
2. With the dialog still open, choose **Read scale** in Replay. Wait for **Ready**, then click **OK** in Paint within 90 seconds. The countdown starts once Replay recognizes the settings. Cancelling or letting the countdown expire leaves the previous lesson intact. If the dialog is still open, start another observation with **Read scale**.
3. Check the result and choose **Save ÷ 2** to replace the saved operation. Now **Tasks → File number** can use a selection called **Payment 36.txt** in Explorer to find a standalone **18** in a separate editor. **Check again** reads a fresh value from the same source.

Use the packaged Windows Paint with an expanded ribbon, visible pixel dimensions and no selected region. Use a whole percentage from 10% through 800%, excluding 100%. Each side must be a whole number from 1 to 8,192 pixels. Neither image can exceed 16 million pixels. Leave the selected canvas unchanged between preview and approval.

**After an interruption**, choose **Check size** within one minute. Replay reads the same Paint status bar twice. If a dialog is open, decide what to do in Paint and use **Check size** again within the original minute. Replay reports the requested, original or another stable size. It never clicks OK, repeats a resize or learns a scale from this check. Changing the selected window or starting a new task clears the offer.

This checks dimensions only. Two documents with identical captions in a reused Paint window can look the same. The result cannot prove who changed the image or whether it was saved. Inspect the canvas before starting another resize.

### Use a number from File Explorer

Select one visible item such as `Invoice 036.txt`. Ask **Find Explorer number** or **Найди номер из Проводника** and pick the folder window, then an editor. **Count Explorer number** only counts matches. Replay reads the displayed name in the active tab. It keeps leading zeros and leaves the file closed. Use a simple name with one number of up to 16 digits. Extra numbers, paths and multiple selections are unsupported.

For a linked lookup, open **Tasks** and choose **File Explorer**, **Calculator** or **Selected text**. The first time, show Replay the reference in your journal. With a saved key, these buttons use it on the new input. You can also ask **Teach Explorer link** or **Покажу связь с Проводником** to give another example, and **Trace Explorer number** or **Свяжи номер из Проводника** to apply it.

Review the line in each document. Changing the selected item invalidates the previous approval. **Check again** can reuse the same view for a minute. [Try the same lesson in another app](../tests/replay_apps/README.md#switch-between-calculator-and-file-explorer).

### Keep the documents and change the input

After you teach or reveal an answer, use **New source…** next to **Check again**. Pick a different Calculator, File Explorer or Notepad window. In Notepad, first select the phrase to look up. Replay reads the new input and checks both original editors. Review the new lines before selecting **Show answer**. No need to pick the journal and history again.

The menu is available for one minute. **Done**, a change of task or an expired request closes it. If you change a document tab, start a fresh request from **Tasks**. Your saved lesson is still available.

### Use an answer in a guide

Suppose your shipment history says `picked up`. A separate guide explains what that means for the customer. Once you have [taught the answer](#show-the-answer-beside-a-key), use **Look up answer…** on a live lookup. Choose the guide in another editor. You can do this before highlighting the status. Review the line numbers and choose **Show explanation** to select only the explanation.

Use one pair per line, such as `picked up | Collected by recipient`. A tab or semicolon also works. The exact status can appear on either side. Capitalization matters. Replay needs one matching cell and one plain explanation of up to 96 characters. An ambiguous entry gives no selection.

If a new input turns up several records after a single example, choose **Review history → Teach order**. Drag across the first or last answer, then choose **Continue to guide**. The order applies only to the history. **Check again** reads all four windows for a new preview. After one minute, choose the windows again. [Try the four-window exercise](../tests/replay_apps/README.md#interpret-the-answer-in-a-guide).

### Teach a link by showing one record

Open Calculator and two text editors. In Tasks, enter **Teach calculator link** or **Покажу связь с калькулятором** and pick the journal. After **Ready**, drag over the reference code on the payment line you would use. For example, with 144 on the display and a line containing **144 | Batch TX-9**, select only **TX-9**. Choose **Follow link**, then the other editor. Review the proposed line and select **Show match**. Change the amount and use **Check again** to try another payment.

Replay compares the first and last text matches and the first and last whole words. If the example fits several rules, the next lookup must lead to the same field on the same line under every remaining rule. Show a more informative example to narrow them down. A conflicting demonstration keeps the previous lesson. **Forget key** clears the field and the rules. A **Teach match** lesson can independently select the first or last copy of the exact key in the destination.

You can also teach from a selection in another editor with **Teach selection link** or **Покажу связь с выделенным**. For a one-off value use **Teach link “144”** or **Покажу связь «144»**. Only live sources offer **Follow link**. For a new task after teaching, use **Trace calculator result**, **Trace selection** or **Trace “72”**. [Try the example](../tests/replay_apps/README.md#learn-the-lookup-rule).

### Show the answer beside a key

When a linked search previews a shipment code, choose **Teach answer** before revealing it. After **Ready**, drag over the full status in a row such as `RX-913 | shipped`. If there are multiple records for that code, use the first or the last.

An example with only one record leaves the order undecided. If a later key has multiple records, Replay keeps the selection unchanged. Choose **Teach order** and highlight the entire answer beside the first or last exact key. Replay keeps your journal rule and applies the new preference to the next lookup. A middle row or a partial selection teaches nothing. To reverse an established order, use **Forget answer** first.

Change the live source and click **Check again**, or start a new **Trace** request. Review the proposed line and choose **Show answer**. Replay selects just the other cell, even if the next document puts the status first. Both cells must be on one line, separated by a single pipe, tab or semicolon. The key must fill one cell and the answer must be a plain phrase of up to 96 characters. Replay ignores partial selections and cannot choose between two answer columns.

**Forget answer** preserves the link and search settings. **Forget key** clears the link and its answer together. The encrypted lesson records the choice of first, last or only record. It contains no example text.

### Follow a reference across documents

Suppose one journal lists payments with batch numbers and another lists shipments by batch. In **Apps**, choose a journal and click **Teach key**. After **Ready**, drag across just the number in a line such as **Batch 5217**. Replay remembers the Batch field. You can show a different field later or click **Forget key**. This leaves your first or last match preference intact.

Ask **Trace calculator result** or **Свяжи результат калькулятора**. Choose the payment journal, then the shipment log in another editor window. Replay reads the amount in Calculator, uses your search options to find a payment, takes the batch code from that line and looks for the exact code in the shipment log. It shows the two line numbers. **Show match** selects only the final code. You can also start with **Trace “paid”** or **Проследи выделенное**.

Replay recognises ID, Order, Ticket, Batch, Invoice and Build with common Russian equivalents. Codes have 1–32 ASCII letters, digits, hyphens or underscores, contain a digit and start and end with a letter or digit. Put references on one line of up to 1,024 characters. Separate fields with spaces, tabs, pipes or semicolons. Missing or repeated labels stop the lookup. The final code is case sensitive. [Try the three-window exercise](../tests/replay_apps/README.md#trace-a-reference).

## Keep a result beside its source

Put Windows Calculator where you like to work. In **Apps**, select it and click **Remember position**. That gives Replay a preferred spot for other windows, even if they are larger.

Try **Find calculator result** in Tasks and choose a Notepad document. The preview names the matching line and, when there is room, the proposed side of Calculator. Choose **Show + move** to highlight the result and place the document there with one approval. Replay checks the selection before moving, then checks the selection and both windows again. A new number requires a new approval.

**Show match** highlights text in place. You can still choose **Beside source** afterwards and approve the move separately with **Move once**. Use **Undo move** within one minute and before starting another action to restore the position. Undo leaves the text selected. **Check again** still uses the original search deadline.

For two other applications, choose the window to move and the saved position in **Apps**. Select **Keep clear of…** and choose the window that should stay put. Replay checks these two windows only. Both must fit on the same monitor in restored mode. If there is no space, make one window smaller or move it closer to an edge and preview again. [Try the exercise](../tests/replay_apps/README.md#compare-two-windows).

## Teach an action in one app and use it in another

In **ReflexReplay → Apps**, show Replay what you want to change in a window. For example, two editors can both search for whole words even if the option is in a different place and uses another language. [Try two sample notebooks](../tests/replay_apps/README.md) with local test data.

Already taught Replay a skill? Enter **Suggest an app skill** or **Подбери навык** in Overview or Replay → Tasks. Select a window to preview a suggestion. The request starts with no selected window, even if you just used one. Press **Esc** to cancel. A preview never changes the app. [Try the command](../tests/replay_apps/README.md#ask-for-a-suggestion).

1. Open a search panel. In **Apps**, choose that window and click **Teach one action**. Wait for **Ready**, then turn on **Whole words only**. Wait for **Learned**.
2. Pick the other window. Use **Suggest** or select the lesson and click **Preview in app**. Review the change. A preview expires after one minute.
3. Click **Apply once**. Replay rechecks the target, asks Windows to change the control and checks the resulting state over several readings. Moving the mouse stops application. **Esc** stops the current run. A change already made can remain.

After a stop, use **Check result** within one minute to read the original search controls twice. Replay reports **Already set** or **Not set** for one option. For two visible options it shows both values and how many match. If Replay only opened Settings before you stopped it, the check reports whether the tab is open. Once Replay has identified the option on that page, it checks that specific option. The check also works when the other app shows the option directly.

The check never clicks or updates history, even when both options match. A missing, replaced or ambiguous option cannot confirm a result. Changing the window or lesson clears the check.

If you stopped after the first search setting changed, choose **Check result**. For a pair you taught together or a pair Replay suggested, **Apply step 2** appears only when the second change was never attempted and the original controls still match the expected view. The original one-minute deadline still applies. Review the second setting before clicking. A suggested pair credits only the second lesson. A pair taught together keeps its earlier count. If the application accepted and reversed the second change, the check stays read-only even when the screen looks ready to continue.

In the window list, **(dialog)** identifies a standard Windows dialog separately from the program that opened it. [Try transferring a lesson between Windows Find and a WPF notebook](../tests/replay_apps/README.md#try-windows-find).

**Teach two steps** can start with a visible search option. Wait for the second prompt, then change another search option, switch tabs or scroll to the top or bottom. For this sequence, Windows must expose both controls from the start. Replay skips steps that are already satisfied. If step one fails its check, step two stays untouched.

**If the option is inside Settings**, teach Replay to open the **Settings** tab first. Wait for **Ready · Step 2**, then change an option that appeared on that page. In the next app, choose this lesson explicitly. The preview names both steps and leaves the page closed. **Apply once** opens Settings if necessary and checks the new page for one matching option. A missing, ambiguous or unrelated control stops the attempt. Settings may stay open.

If you stop after Settings opens, choose **Check result**. Replay offers **Apply step 2** only if it identified the option on a stable page before you stopped, the same page and lessons still match, and it never tried to change the option. This also works when you taught the two actions separately. The original minute still applies. Finishing the option leaves both lesson counts unchanged. If you stopped earlier, the check only reports the tab state.

**If the next app already shows the option and has no Settings tab**, the preview shows just the option and explains that Replay will skip navigation. One approval changes that control. If it already has the desired value, Replay leaves it alone. If a separate Settings tab and a matching option outside it are both present, choose a single-action lesson instead.

**Two visible search options.** If you repeatedly choose Match case, then choose Whole word when Match case is on, **Suggest** can offer both changes together. Review the order before clicking **Apply both**. Choose **Preview in app** for the first option alone. Replay checks the first change and the expected controls before continuing. If the view changes unexpectedly it stops, leaving the first change in place. [Try it in Windows Find](../tests/replay_apps/README.md#combine-two-familiar-choices).

The other app can lack one search option or a scrollable list. Replay can still offer both steps if you repeated each choice at least twice in each of two states of that extra control. For example, try the same choices with Wrap search on and off. A conflicting choice blocks the inferred pair. Accepting a suggestion does not teach Replay to suggest it again. A choice already recorded in the smaller view takes priority.

If you repeat both choices twice at the top and twice at the bottom of a list, Replay can suggest the pair partway down a different list. It keeps your place. The other options must match. Examples from the top and middle alone cannot predict what you want at the bottom.

Keep the list still after reviewing two search filters. If the reported scroll position changes, even from one middle row to another, Replay skips any remaining change. Use **Check result** to see which filter changed, then preview the new view. The precise scroll position stays in memory during the check and is never saved as a preference.

**A hidden search option.** Select the search option and click **Preview in app**. When the option is hidden and one closed Settings tab is available, Replay can propose **Open Settings → Match case · on** using your two lessons. **Apply once** opens Settings and checks for the option on that page. It can leave the tab open. If the setting already matches, neither lesson earns a change. Replay keeps the lessons separate. **Suggest** never adds a step to reach a hidden option. [Try the two examples](../tests/replay_apps/README.md#combine-separate-lessons).

**Add a step** lets you build on a single action. Teach **Match case** or select that lesson yourself and apply it. Within a minute, click **Add a step** in the same window. Wait for **Ready · Step 2** and open the **Preview** tab. You can also extend **Open Settings** with a newly visible search option. Replay saves the two steps as a separate lesson. Your original shortcut and its history stay available. The button appears only when there is a second supported control. Accepting a suggestion does not start a new lesson.

To correct a pair, demonstrate the same actions in the same order with the outcome you want. Replay names the replaced lesson and resets its history. A different pair, the reverse order and single actions retain their history.

Supported search options include match case, whole word, wrap and regular expressions. Supported tab names include Preview, Settings and History. The reader recognizes specific English and Russian labels through Windows UI Automation. A scroll lesson remembers which end of the list you reached. **Remember position** separately learns a window’s relative placement. Applying it keeps the target’s size and monitor, with **Undo move** available for a minute.

**Teach tab position** learns which end of a tab row you chose. For example, show Replay the rightmost tab in a three-tab planner. In a five-tab notebook, previewing the same lesson picks the fifth tab. Names can change. Select this lesson explicitly and check the position before applying it. Windows must expose one horizontal row of 2–16 fully visible tabs. If the selection changes after preview, preview again. Replay checks the selected tab, without inferring that the page finished loading.

Try [Windows Calculator with a notebook](../tests/replay_apps/README.md#try-windows-calculator). Widen Calculator until **History** and **Memory** are visible. If Windows hosts the app in a separate frame, look for its process name followed by **(Windows frame)**. Replay moves the prompt away from the tab headers when there is room. A compact view can hide the row. Expand it and preview again. If you minimized the window after preview, restore it and get a fresh preview.

**Suggest** first looks for a recent habit. Two choices out of the last three in the same control state take priority. For a new layout, Replay can also compare two views where only one control differs. If you consistently choose different search options in those views, Replay can suggest the matching one even when the new app adds a setting or tab. The preview tells you whether it used recent choices or similar windows. [See the comparison and its limits](../tests/replay_apps/README.md#checking-the-choice-without-a-desktop).

An app can also have **one fewer control**. Suppose you use Match case beside a results list and Whole word without the list. If you have shown both preferences with Wrap search on **and** off, Replay can suggest the same choices in a window without Wrap search. The preview explains which control varied. If you have only shown one state, choose the action yourself. You still decide whether to apply it.

[Teach and correct a preference in two apps](../tests/replay_apps/README.md#teach-a-preference-and-correct-it). A first conflicting example can make Replay withdraw a suggestion. Show the new choice again in the same view to teach a majority. Views with the same supported controls and states share their history, even across programs. Suggest checks that the controls have settled before comparing your choices. If a button covers an option and changes it indirectly, Replay declines to learn the option click.

When there is no comparable habit, Replay ranks compatible lessons by verified manual uses and then demonstrations. A tie, conflicting comparisons or insufficient evidence about a missing control require your choice. Accepting a suggestion adds to the verified count without reinforcing the preference. Switching windows cancels the previous approval. Returning to the original window and previewing the same suggestion still counts it as a suggestion. Closing the target preserves the lesson.

One lesson per action or ordered pair is stored locally, encrypted for your Windows user, along with counts and up to three recent choices for each of twelve control configurations. Teaching a different outcome for the same action replaces that preference. **Forget action** removes the lesson and its votes. App lessons do not store search text, screenshots, window names or cursor paths.

Windows needs to expose a unique supported control. Custom canvases, duplicate labels and hidden tabs can prevent a match. Verification covers the control state, not the contents of a document or the quality of search results.

## Tasks (preview)

**Source build only.** Type a request in **Overview** or **Agent** and press **Enter**. In the isolated preview, use **ReflexReplay → Tasks**. It opens first if there are no recordings. Switch to **Record & check** for the recorder and export rules.

| Try this | What you can do next |
|---|---|
| `Найди все .ipa в загрузках` | Select a match to show its folder. Choose the copy button with the file count or type `скопируй их на рабочий стол`. Only the files shown by that search are eligible. |
| `Найди 2 последних файла .ipa в загрузках` or `Find largest 3 .zip in Downloads` | See the top matches before choosing a destination. **Copy 2 to…** or **Copy 3 to…** keeps that exact list. **Repeat** scans again with the same limit. |
| `Copy .ipa from Downloads to Desktop` | Review files and total size. Deselect anything you want to keep out. Confirm **Copy**. After a successful run, try `same for .pdf` or `теперь для .pdf`. |
| `Скопируй 2 последних файла .ipa из загрузок на рабочий стол` | Preview the two most recently modified matches. After a search, `скопируй 2 самых больших из них на рабочий стол` picks from just those results. |
| `теперь из документов` or `now from Documents` | Change the source of a completed search or copy. Change only the copy destination with `теперь на рабочий стол` or `now to Desktop`. Review the fresh scan before copying. |
| `Перемести .zip из загрузок в документы` | Review the list. Moves rename files on the same volume and check their new identity. A cross-volume move requires a separate copy. |
| `Measure Temp` or `сколько занимает кэш шейдеров` | Inspect total logical file size and the largest 20 files. If old candidates exist, choose **Review**. All start unchecked. |
| `Найди мне фото котиков` | Check the search phrase and destination. **Search Openverse** loads up to three CC0 photo previews. Choose pictures and **Save** to download the originals from Flickr using Media Hunter. |
| `Draft Reddit Hello world` | Review the title locally. The separate browser button places the title in a Reddit URL, which can enter browser history. Verify the signed-in account, community and title in your browser. You submit the post yourself. |

### Learn from your choices

Turn on **Learn from my choices** in **Tasks** to keep examples on this PC. It starts off. You can teach Replay with work you have already done, even if the recorder was closed.

1. Find the originals, for example `Find .csv in Downloads`. Choose **Teach selection…**, click the rows you would keep, then click **Teach 2** if you selected two files. You can also use **Choose originals…** or drop those files on **Teach selection…**. Replay checks the versions of all the results and compares file sizes and modification times. The files stay in place.
2. Try a new search, such as `Find .tsv in Documents`. If your previous selection uniquely matched the two most recently modified reports, **Use newest 2** appears alongside the reason. Inspect the selection or choose **Undo suggestion**.
3. Ask to `copy them to Desktop`. Only the displayed selection is carried over. Confirm the copy separately. **Repeat** scans again.

If the newest file was also the largest, Replay keeps both explanations open. On a fresh set where those rules would select different files, Replay can ask you to show which one to keep. Choose the newer, smaller file to teach **Use newest file**. A conflicting choice pauses the suggestion. Replay compares the last two independent examples per group.

You can also teach in a copy preview. Uncheck the files you would leave out, then confirm **Copy**. Replay learns from a fully verified selection. Accepting a suggestion unchanged adds no new evidence.

The rule can travel between related formats such as IPA and APK. A group with no examples can borrow a rule only when at least two other groups agree and none conflict. Checked reports are separate. A match describes your past selections, not why you made them.

Use a complete unranked search with 3–500 originals. Pick 1–100 files and leave at least one out. Selecting rows works even when two folders contain the same filename.

Already made your copies? Under **Teach selection…**, enter their folder and choose **Learn**, or drop the folder on the button. This option needs unique original filenames and a separate folder of unchanged copies totalling at most 512 MiB. Replay checks names and contents without writing to either folder. It cannot tell which app made the copies.

You can teach a column check in either panel. With learning on, teach three correct CSV or TSV reports and verify a separate report by copying it in **Tasks** or checking it in **Record & check**. Replay keeps up to three checks for different column counts, so you can switch between a two-column price list and a four-column build report without teaching them again.

- In **Tasks**, start a CSV or TSV copy and choose **Reuse check…**.
- In **Record & check → Compare exports**, choose **Reuse column check…**. This switches to **Stable columns**. With that mode already selected, the button reads **Reuse check…**. Finish or clear an open comparison first.

Choose one correct reference for the new task. Replay uses its column count to find a check, then shows which columns must stay fixed and which can change. If the width is unknown or a value fails, choose another reference or start a fresh task to teach three examples. A new lesson of the same width replaces that check. A fourth width retires the oldest.

For example, the first column can hold product codes in one task and cities in the next. The new reference supplies the expected names. The second column can allow changing prices or order counts. Review the meaning and order before choosing **Use rule**. Two tables with different meanings can have the same structure. [What a column rule can verify](#reuse-a-report-check-with-one-new-example).

Replay also keeps file preferences separate for different ordered roles. You can pick the largest price list and the newest build report without mixing the two choices. An older checked selection with no recorded roles needs a fresh example. Other file preferences still work.

Hover over **Learn from my choices** for a summary. **Forget choices** clears the lessons and leaves learning on. Switching learning off clears them too. Both discard pending suggestions based on forgotten checks. An approved comparison can finish and the current selection stays intact.

The Windows user account protects the local memory with DPAPI. It holds up to 20 selection examples with group, count, possible rules, ordered roles for checked reports and a salted batch fingerprint, plus up to three reusable column checks. No paths, report values, names or screenshots go into this memory. It runs only when you use these controls.

### Save a task for another PC

After a successful **Find** or verified **Copy**, choose **Save task…**. Drop the text file on **Ask Reflex** in Overview or Agent, or paste its text and press **Enter**. In Replay, you can also use **Open task…**. All three paths open the same review. Check the folders, then choose **Preview** to scan the current files.

**Save how you picked the files.** Suppose a search shows three builds and you copy the two most recent ones. If the same choice cannot also be explained by size, Replay offers **Save newest 2…**. Use **Save all matches…** to keep just the file type and any report checks. The saved rule ranks current matches at the next preview. It contains no file names or timestamps.

Replay can pick the newest files by modification time or the largest by size. It also checks whether you picked one winner per folder, with competing files in at least two folders. A suggestion requires a complete list of at least three eligible files with no skipped entries or conflicts. A single ambiguous example cannot determine a rule. Picking all files and failed copies teach nothing.

Use `Copy largest 3 .zip from Downloads to Desktop` for a fixed number from 1 to 100. That search scans all accessible matches and keeps one extra candidate to detect ties. Use `Find newest per folder .apk in Downloads` for one per folder. This requires fewer than 5,000 matches and at most 100 matching folders. A tie at the cutoff stops the ranked preview. A name conflict or failed report check never brings in a substitute. **Copy to…** preserves the skipped count. You can narrow a fixed count with the same ordering, for example `copy newest 1 of them to Desktop`. Start another search to change the order or increase the limit. Ranked moves are unsupported.

**One folder for repeated work.** If the saved copy asks you to choose both folders, put the text file beside two local folders named `In` and `Out`. Put your new files in `In`. For a checked copy, add one correct `Reference.csv` or `Reference.tsv` beside the task. When you open the file, one button offers those inputs. Replay reads the reference only after you choose that button. Review the rule before the scan. With two references, missing folders or pasted text, choose the inputs manually.

Each task describes one operation with one extension. For example, the following file asks each PC for the local Downloads and Desktop locations.

```text
ReflexReplay 1
Copy .ipa from Downloads to Desktop
```

The other supported form is `Find .ipa in Downloads` on the second line. Use Desktop, Downloads, Documents, Pictures or Choose. Custom paths and whole-drive searches become Choose. Use the folder fields or drag local folders onto them. Check the folders and press **Preview**. The receiving PC builds a new list. A second confirmation is required to copy files.

The UTF-8 file contains no personal paths, selections, clicks, file contents or approvals. Move, cleanup, network requests and scripts are outside this format.

### Reuse a report check with one new example

1. In **Tasks**, enter `Copy .csv` or `Copy .tsv`. Choose the source and destination. Use a source with up to 12 reports.
2. Select **Teach with 3 reports…** or drop three correct reports onto that button. Review which columns stay fixed and which can change. Select **Use rule & preview**. Review the eligible files, then select **Copy**.
3. After a verified copy, choose **Save task…**. In the next session open the saved text, set both folders and choose or drop **one** correct local report on **Choose reference…**. Check the proposed rule before copying.

For example, a price list with a fixed identifier and a variable amount produces this template.

```text
ReflexReplay 2
Copy .csv from Choose to Choose
Check columns fixed number-dot
```

The new report supplies the headers, row count and exact values of fixed columns. Check the column order before approving. The template knows positions only. It cannot tell whether an amount represents a price or a quantity. A second application can supply a TSV reference for CSV copies.

Each column uses one of `fixed`, `number-dot`, `number-comma` or `nonblank`. At least one fixed column needs a value in every row. At least one column must be allowed to change. Numbers are checked for format only. A missing, unreadable or incompatible reference blocks that task. No unfiltered copy is substituted.

### Continue in the same session

“Copy them” and “move them” refer to the current **Find** results. Changing the source folder or starting a new search clears the previous list immediately. If the new search is empty, fails or stops, run **Find** again before referring to its results.

After a verified CSV copy, type `теперь для .tsv` or `same for .tsv`. Replay checks the TSV files against the same approved reference. You can point it at another folder with `now from Downloads`. A checked task can switch between CSV and TSV only. To change the expected rows or column names, choose **Change reference** and review a new example.

**Repeat** scans again. A limit you accepted with **Save newest 2…** or **Save largest 2…** also applies to Repeat and follow-ups. A suggestion by itself never changes the next task. Each preview needs its own confirmation. Opening a saved task starts a separate review, even in the same session.

### Transfer an export check to a copy

1. In **Record & check → Compare exports**, teach **Stable columns** using three accepted examples. Review the proposed rule and choose **Use rule**.
2. Switch to **Tasks** and try `Copy .csv from Downloads to Desktop`. Choose a source with up to 12 reports. Turn on **Only copy reports that pass my approved rule**.
3. Review the new list. For example, a changed price can pass while a missing leading zero in an identifier blocks that row's file. Confirm the selected copies. If a checked report changes after review, its old approval cannot publish the new bytes.

The check can move between applications through their CSV or TSV output. Closing the panel clears the local reference, examples and previous request. **Save task** keeps only the folder roles and comparison instructions for a new review. A repeat builds a fresh list. A follow-up referring to “them” uses the previous search result instead. No task grants permission to repeat a write automatically.

### What a task can change

- File commands use a small set of phrases. Use Downloads, Desktop, Documents, Pictures, Temp, a double-quoted absolute local folder or explicit `everywhere` / `везде` to search fixed local drives. If a folder is missing, choose **Browse**. The word `сюда` asks for a destination.
- Searches include subfolders. Inaccessible items, links and cloud-only placeholders may be skipped. Lists without a ranking stop at 5,000 matches and label the partial scan. Copies and moves use one destination folder. **Clear selection** lets you choose a small subset. If two inputs share a name, Copy previews numbered names and Move skips conflicts. Existing names stay in place. Copies compare SHA-256 digests. Stop leaves completed actions in place.
- Cleanup offers up to 100 of the largest eligible files with creation, modification and access timestamps older than 14 days. Candidates are top-level `.tmp` files in the current Temp directory or `.dxcache` files under the DirectX shader cache. An arbitrary folder can be measured. **Delete permanently** removes only checked, unchanged files it can lock exclusively. This bypasses the Recycle Bin. Storage settings are available for other cleanup. File size does not establish freed disk space.
- Photo search sends the displayed phrase and requests thumbnails from Openverse after an explicit click. Saving uses the public Flickr image URLs selected in the preview. Service availability, license metadata, image size and format can limit results. Review source rights for your intended use. The task never signs in or posts to Reddit.

## Make your first recording

For a safe first target, open the [offline exercise](diagrams/reflex-replay.html). On GitHub choose **Download raw file**, save the HTML file and open it locally in a separate browser window. Try **Clicks** first. After recording the three clicks, save in Studio and use **Reset** on the page. A successful replay shows **Matched** and the elapsed time. The page checks the result independently and has no access to the Studio library.

1. Pick a numbered preset and give it a name. Choose the app window from the list. Use a disposable document or a local test page for your first run.
2. Select **Record** and switch to that window within ten seconds. Wait for the notice with your preset name and **Recording**. Click, drag with the left button or scroll vertically. A complete take can last up to two minutes or 1,600 pointer events.
3. Return to Studio to save the complete gestures. Press **Esc** while recording to discard the take. **Undo replace** exchanges the latest two recordings in that slot.
4. Choose **Preview** or drag the timeline to inspect the steps. This draws the path inside Studio without controlling another window.
5. Restore the original app view and choose **Play once**. Switch to the selected window and release the mouse buttons and modifier keys. **Esc**, **Stop task** or manual pointer input stops playback.

**Recording starts on request.** ReflexReplay cannot reconstruct earlier activity. It stores no typed text, screenshots, window titles, clipboard data or idle mouse paths. It captures positions and timing inside the selected client, including where you click. Avoid accounts, purchases and irreversible actions.

## Check a result after playback

Use **Play + check** to catch regressions in a repeatable desktop task, such as exporting a fixed report. **Play once** and its shortcut keep their existing behaviour.

1. Record the steps. Leave the correct result visible and still in the selected window. Choose **Remember view**, switch to that window and wait for three readings.
2. For a repeatable export, choose **Check file…** and select the correct sample. Move the sample aside yourself so the next run can create the same filename. Replay only reads the chosen path. It will stop before input if the path is occupied.
3. Reset the application to a visibly different starting state. Select **Play + check**, then switch to the same window. Replay checks the starting view and sends the take once. Watch the frame age and the countdown. A visual match needs at least three fresh matching frames spanning 1.25 seconds. A changed view or a gap starts the count over. An uncertain result never triggers another click.
4. Read the visual and file results separately. An app can display the right confirmation while writing an incomplete file. A file can match even when a clock, animation or focus highlight changes the window. **Worked** and **Missed** remain your decisions.

**In current source builds**, Replay watches for 5.5 seconds after playback even when you only check the screen. A brief success banner can disappear before that deadline. Replay reports the latest stable view if it still has a fresh sample. A stopped capture or missing frame can leave the result unverified. If you also select a file, Replay checks it during the same window. Build 35 can report two matches that occurred at different times.

| What Replay reports | What you can conclude |
| --- | --- |
| Screen matched between matching file reads | A matching frame fell between two stable reads of the expected bytes. The writer is unknown. |
| Screen no longer matches | An earlier view matched, then the window showed a different result. Check the report number. |
| File no longer matches | The file initially matched and later readings differed. Check the saved contents. |
| No joint result | The checks could not establish the timing or one of them failed. An unverified channel means there was insufficient evidence. |

Use a nonempty, deterministic file on a fixed local drive, up to 4 MiB. Linked files, cloud placeholders and changing paths are unsuitable. Replay compares the file identity, last write time and contents across two reads at least 1.25 seconds apart. A match establishes byte equality at the selected path during those reads. Replay cannot identify which program wrote the file or predict later changes.

The visual check compares quantized pixels in the client at up to 320 pixels wide. Use static views with a clear change. A countdown, blinking caret or an elapsed time such as the one in the offline exercise can prevent a match. If the last click landed on a recognized small pushbutton, Studio explicitly excludes that button's area to ignore hover. Use a separate result indicator. A screen match alone cannot verify disk state.

The playback reference lives only in this open panel. **Forget view**, changing the preset or window, replacing the recording, or closing the panel discards the visual fingerprints and the attached file reference. These checks do not save screenshots, upload data, or teach a model automatically.

**Keep the layout fixed for ordinary playback.** Replay follows positions and control classes. Two buttons of the same class can swap places. If the interface changed, inspect it and record again. Checking the result after a click cannot prevent a misplaced click.

## Compare exports from different apps

*Source preview.* Use this read-only check when you receive the same report every week, or when you want to compare two tools that produce the same file. You can use it without recording a gesture or giving Replay control of a window.

1. Expand **Compare exports** and choose a rule from the table below.
2. Select **Use example…** for one known-good file. For **Stable columns**, select **Choose 3 files…**, pick three correct reports together and check the proposed rule. Column numbers start at 1. Select **Use rule** only if it describes what you want to check.
3. Select **Check exports…** and choose up to 12 other local files. Read the result beside each name. **Stop check** cancels the outstanding work. **Forget** clears the open comparison. Use **Tasks → Forget choices** to clear saved lessons. The active comparison can finish without adding its forgotten rule back to memory.

Replay reads one file at a time and uses the wait between reads to check other files. Each file gets its own 5.5-second limit once its check starts. Results stay in selection order. A match for one file says nothing about when the other reports were saved.

| Rule | When to use it | Required match |
| --- | --- | --- |
| **Exact file** | Verify a backup copy | File bytes, regardless of the name |
| **CSV / TSV columns** | Check a recurring weekly report | Ordered headers and complete records. Values and row count can change. |
| **CSV / TSV data** | Check a migration between two tools | Ordered headers, cell text and row order. Separators, optional quoting, BOM and record line endings can differ. |
| **Stable columns** | Check a price update against three correct lists | Same ordered headers, row count and fixed columns. Changing columns must follow the rule you reviewed. |

For example, export `id,total` as CSV in one app and as a tab-separated file in another. If `001,23` becomes ID `1` or total `230`, the columns still match. **CSV / TSV data** catches either change. Values are text, including leading zeros, spaces and embedded line breaks. There is no formula evaluation or numeric conversion.

Replay points to a changed column, an incomplete record or the first record with different values when the row counts match. Record 1 is the header. A quoted newline stays inside its record. The data rule keeps a 32-byte fingerprint per record in memory (under 2 MiB per example). Cell text stays out of the results.

Use nonempty files on a local fixed drive, up to 4 MiB each. Each comparison requires two stable reads at least 1.25 seconds apart. A locked or changing file can remain unresolved. The table reader accepts UTF-8 with an optional BOM, quoted fields and embedded newlines. It uses commas for `.csv` and tabs for `.tsv`. It checks every record against a header of unique, nonblank names in the same order and case. It requires a data row and allows at most 256 columns, 65,536 records including the header and 65,536 characters per field.

Replay keeps fingerprints and local file identities in memory. It rejects each original sample as its own test. Changing the comparison mode or closing the panel clears the examples. There is no folder watch, upload or write to the files.

### Learn which columns can change

Choose three price lists with the same products in the same order and three different sets of prices. For columns `sku,name,price`, the proposal should keep columns 1 and 2 fixed and allow numbers in column 3. A TSV from a different tool can now pass even with new prices. A missing leading zero, a missing item or a blank price fails. [Try it with sample files](../tests/replay_export/README.md#check-a-price-update).

- A column stays fixed when its complete sequence of values matches across all three reports. At least one fixed column must have a value in every row.
- A changing column needs three distinct sequences with no blank cells. If two agree and one differs, Replay asks for clearer examples. If everything agrees, choose **CSV / TSV data**.
- Numeric columns accept digits with an optional leading minus. Decimal fractions need digits on both sides of the separator. Use the same decimal separator across examples. Whole numbers alone imply a dot. If every report has some text in a changing column, the proposal allows any nonblank value there. A switch between numeric-only and mixed or text examples requires review with new examples.

When the layout and row count agree, Replay checks the complete columns. To help locate a difference, it indexes the first 4,096 data cells in record order. Within that span it reports the first affected record and column, including changes to fixed text or the wrong number format. An error beyond the index still fails the check with a column number. Record 1 is the header.

The same feature works for a build report. Choose three successful runs with the same step numbers, names and outcomes, but different durations. Check that the proposal keeps the first three columns fixed. A later report with a failed step will then differ even if every step is still listed.

These are deterministic checks of structure and format. A valid number can still be the wrong price. Swapping two prices between products can pass. The rule cannot infer units or appropriate ranges. Submitting a new set of examples discards the previous rule, even if the new check stops. Cancelling the file picker leaves it intact. No model is trained and no actions are recorded.

### Teach from a file you just exported

1. Use **Play + check** with a file check. Inspect the new report yourself. A different price may be correct even if the exact byte check failed.
2. In **Compare exports**, choose **Stable columns** and select **Add as correct example**. Repeat with two other correct reports. Move each output aside before playing again. You can use the same output name each time.
3. Review the fixed and changing columns. Select **Use rule** to accept. Try **Check last playback file** on a fourth export, or **Check exports** on reports from another tool.

The three examples must have different contents. Replay rereads the file and rejects changes since playback, including replacement with an identical copy. It keeps only fingerprints and rule data for this session. A screen match, a rating or an unfinished file read cannot add an example. The comparison never rewrites the original playback result.

## Teach Export in two test apps

*Developer lab.* The [Windows exercise](../tests/replay_export/README.md) opens a disposable Replay library and two independently implemented test apps. Show one click on **Export** for report 042. Each new window and layout needs its own expected result and a fresh **Preview target**. The preview locates the button without sending input. If it says **Ready**, choose **Export once** and return to the test app. **Esc**, **Stop** and manual takeover remain available.

The panel shows where you taught the action and where the result is bound. The lesson identifies one teaching attempt and its app type. It carries no coordinates, window handle, file path or authority to act. Replacing the result or teaching again invalidates the preview. A missing or ambiguous control, changed start view or occupied output stops the attempt. Only the two pinned test binaries can receive this command. **Forget skill** clears the lesson.

The adapters already know the meaning of the Export button and the expected report. A demonstration selects this operation. It does not teach Replay to discover unfamiliar commands or infer their effects.

The lab checks both channels for 5.5 seconds after one dispatch. A joint observation requires a matching frame between stable, matching file reads and fresh evidence at the end. A transient banner followed by a late export can leave the result unestablished.

The two test apps also announce the revision they wrote on the selected window. A copy with identical bytes and a different file identity cannot supply a matching read. This cooperation applies only to these test apps. It cannot authenticate a hostile process. The [separate lab assessment](SKILL-TRANSFER.md#owned-desktop-study) still checks which app accepted the action and what it published. Ordinary **Play + check** has no publisher information.

## Optional shortcuts

Turn on **Global shortcuts** and select **Apply**. Use **Customize** to change the function keys or assign a shortcut to select each of the five presets. F1 through F11 are available where Windows allows them. An assigned preset key only changes the selection.

| Default | Operation |
| --- | --- |
| Ctrl + Shift + F6 | Start recording in the focused app or finish and save |
| Ctrl + Shift + F7 | Play the selected take once or stop it |
| Ctrl + Shift + F8 | Select the next preset |
| Esc | Cancel the current recording or playback |

Studio must be running. When you reopen Studio, select the target again before playback. The window handle only lives in memory. An executable and window class signature helps catch a different app. It cannot recognize a document, web page or account.

## How it adapts

**Worked** and **Missed** are your ratings. Each completed dispatch can be rated once. Adaptive playback starts at 100%. It compares ratings for the same recording at 75%, 100% and 125%. A failure can suggest a slower replay. The faster speed needs at least two successful ratings at that speed. You can choose a fixed speed per preset.

Skill Flow shows counts from this private library. A rating does not certify an outcome, grant a capability or train model weights. A verified skill still needs its own preconditions and independent evidence of the result.

The [library](../ui/ReplayLibrary.cs) is protected for the current Windows user in `%LOCALAPPDATA%\ReflexCore\replay`. The current file and one previous generation stay on this PC. An app update can invalidate its window signature. If the aspect ratio changes by more than about 2%, restore the old shape or record a new take. Relative positions adjust to proportional resizing. A different layout can still put a different action under a point.

## Troubleshoot with Codex

When you choose to [share Studio activity](MCP.md#read-current-studio-activity), Codex can read recent event codes for recording, playback, stops and ratings. Sending every gesture only produces `ReplayDispatched`. Rate the outcome in Studio. The activity reader cannot retrieve your recordings, control playback or edit a preset.

## Implementation

- [Selection rules](../ui/ReplaySelection.cs) compare the eligible files with the chosen subset. [Verified copies](../ui/ReplayCopyLesson.cs) and confirmed tasks feed the same [local memory](../ui/ReplayChoiceMemory.cs). The [panel](../ui/ReplayChoicePanel.cs) binds a suggestion to one preview.

- The [request parser](../ui/ReplayRequest.cs) describes the change to a task. The [task panel](../ui/ReplayTasks.cs) keeps the last approved reference in memory. The [file plan](../ui/ReplayFilePlan.cs) verifies the new inputs and destination before copying. A [saved task](../ui/ReplayTaskFile.cs) never contains the local reference.
- [Replay transport](../ui/ReflexReplay.cs) owns the shortcut registrations, elapsed clock, cancellation and one playback at a time.
- [Windows target](../ui/ReplayTarget.cs) verifies the foreground client and control class. It releases a pending button on exit.
- [Visual check](../ui/ReplayCheckpoint.cs) applies a bounded [pending-effect policy](SKILL-TRANSFER.md#desktop-result-checks) to fresh window frames. The optional [output check](../ui/ReplayOutput.cs) reads only the operator-selected file.
- [Panel](../ui/ReplayPanel.cs) draws a rehearsal and reports the active preset through the same notice window as the Codex limit note.
- [Storage checks](../tasks/Test-ReflexReplay.ps1) exercise the local library. Studio's UI smoke opens an isolated preview. Neither test sends input to a third-party app.
