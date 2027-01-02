# Teach Replay in one app and try it in another

Use an unlocked Windows desktop with Windows PowerShell 5.1, the .NET 8 SDK and the .NET Framework 4.8 Developer Pack. From the repository root, run

```powershell
dotnet build ui/ReflexCore.Studio.csproj -c Release
$dll = (Resolve-Path ./ui/bin/Release/net48/ReflexCore.Studio.dll).Path
$scratch = Join-Path $env:TEMP ("ReplayApps-" + [guid]::NewGuid().ToString("N"))
./tests/replay_apps/Test-Apps.ps1 -Assembly $dll -Scratch $scratch -AllowInput -Manual
```

Use a new scratch path for each run. **Manual** opens the Apps panel and two sample notebooks in `showcase` mode. You supply the mouse input. Keep the selected window visible. **Esc** stops an attempt.

## Reuse a verified pair

Start with the [code exercise](#explain-a-code). Before any verified result, expect no **Same log + guide**. After verifying **Dispatched today** from a selected B-43, click **Done**. Start a new **Explain file status** request with Q-75.txt selected in Explorer. Choose **Same log + guide**. The old selection must remain intact until **Show explanation**. Check **Warehouse received** and verify that the log selection stayed put.

Switch the guide to a blank tab. In a new **Explain selected code** request, selecting the pair must stop before offering any selection. Restore the guide tab. Choosing the log as the input must hide the pair. Choosing the original code window instead should offer the pair and find **Dispatched today** again.

## Explain a code

Use the [files and log below](#transfer-a-code-to-explorer). Open a separate Notepad window for this guide.

```text
отправлено сегодня | Dispatched today
Warehouse received | передан на склад
```

In another window select the complete code `B-43`. Ask **Explain selected code**. Choose the code window, log and guide. For duplicate records use **Review status → Teach code order**. After **Ready**, drag across **отправлено сегодня** on line 4 of the log. Wait for **Learned** and choose **Continue to guide**. Review and choose **Show explanation** for **Dispatched today**.

Select `Q-75.txt` in Explorer. Use **New source…** to switch to Explorer. Expect log line 6 and **Warehouse received**. Verify that only the guide selection changes. Try a partial `Q-75` inside `Q-750` as the first selection in a new request. Expect **Check again** with no selection sent. To test a conflict, add `передан на склад | Call warehouse` to the sample guide and try the full Q-75 again. Neither explanation should be selected. Switch to B-43 and recheck in place.

## Transfer a code to Explorer

Use the [exact correction](#correct-an-identifier) below to teach last. Create empty files named `Batch B-43.txt`, `Q-75.txt`, `B-43 Q-75.txt` and `Duplicate B-43.txt` in a separate folder. Open this new log in Notepad.

```text
new | B-43
queued | Q-75
skip | B-430
отправлено сегодня | B-43
ignored | B-43-1
передан на склад | Q-75
```

Select **Batch B-43.txt**. Choose **Tasks → File status**, pick Explorer and then Notepad. Expect the status on line 4. **Show status** should select just the Russian phrase. With the two-code name, **Check again** must leave that selection alone. Correct the name by choosing **Q-75.txt** and check again for line 6. Switch between the two files sharing B-43 before approval and expect a fresh preview with no new selection.

In a clean run start with the ambiguous name. Correct it in place. When both B-43 records appear, use **Teach code order** and demonstrate **new** after **Ready**. Wait for **Learned**. Try Q-75 and expect **queued**, on line 2. Repeat with the last status to check the opposite preference.

## Correct an identifier

In a clean **ManualWindows** run, select **RX-913** in one Notepad window. In the other, put these rows on separate lines.

```text
RX-913 | waiting
RX-913-A | ignore
RX-44 | in review
Returned to stock
RX-913 | shipped
RX-9130 | ignore
rx-913 | ignore
RX-44 | picked up
RX-44_B | ignore
```

In Tasks, ask **Find selection**. Choose the source and the second document. Use **Correct match** and drag over **RX-913** on line 5 after **Ready**. Wait for **Last exact code**. Change the source to **RX-44**. Use **Check again** and **Show match**. Expect line 8, with exactly two matches. A new pair of documents with the code on the right should work too. To reverse the order, demonstrate the first complete code after **Correct match**. Forgetting just this preference should leave an existing text order intact.

## Teach from two examples

### Correct the proposed row

With the sample below, teach **÷ 2** and enter **72**. When **Check next** offers the first **36**, use **Correct match**. After **Ready**, dragging over **Batch** must leave the lesson unchanged. Try again and drag over **36** on line 3. **Check again** with **38** should offer **19** on line 2. Try **72** in a second editor via **New source**. Expect the last **36** on line 3. Approve, wait for **Verified**, then correct it to the first **36**. Change the input before a third correction. Expect no new lesson and an available **Check again**.

### Numeric sample

To try a third input in the **same windows**, prepare a document with these lines in order.

```text
amount 36 | Batch B-00
Batch 501 | amount 19
Batch B-43 | amount 36
Batch Z-2 | amount 360
amount 18 | Batch Q-75
Batch QQ-0 | amount 180
```

In Apps choose the editor. Show **36 → 18** and **360 → 180** with Calculator as input. Save **÷ 2**, enter **72** and use **Check next**. Check that **180** stays selected until **Show match**. The first run with empty lessons should select line 1. Repeat in a clean lab after **Teach match** on the **36** in line 3. Expect line 3 with exactly two matches. Switch to a different tab before **Check again** to check rejection. Return to the original tab and confirm that its text is unchanged.

Use the isolated panel and the [two-window exercise](../../docs/REFLEXREPLAY.md#teach-a-number-rule-with-two-examples). Try the first pair twice. Then try **72 → 18**. Neither can offer Save. Correct the second pair to **72 → 36** and check **÷ 2**. Keep the document with the answers open. In a new journal, include **72**, **172**, **18**, **72.5** and **720** on separate lines. File number **144** should reach only **72**.

After verification choose **New source…** with **36** highlighted inside **360**. Expect no selection. Highlight a standalone **36** in the same source tab and use **Check again**. Confirm that Replay selects **18** in the journal. Switch back to Explorer with a two-number name, correct to **Invoice 144.txt** and repeat. In **Tasks → Paint…**, an even-sized blank canvas should be offered at **50%** without showing a calculation first.

## Transfer a scale

With the same isolated panel, follow [Reuse a scale in Paint](../../docs/REFLEXREPLAY.md#reuse-a-scale-in-paint). Use a blank, unsaved Windows Paint canvas with both sides even. Record the original dimensions. Check them in the status bar after resizing, independently of the Replay message. A zoom change alone must never count.

Teach 50% from the Paint dialog. With a single **Payment 36.txt** selected in Explorer, check an editor containing **amount 180** and **amount 18** on separate lines. The highlight must cover only the second number. Cancel a 200% demonstration and verify that the previous division is still offered. Check a selected region and an inexact reduction separately. Neither may offer **Resize once**. Close the disposable canvas without saving.

## Resize by file code

Start **ManualWindows** with an empty lesson profile, a blank **324 × 162** Paint canvas and one Explorer folder with **Batch B-43.txt**, **Duplicate B-43.txt**, **Q-75.txt** and **RX-913.txt**. Open two different Notepad windows. In the first put `new | B-43` and `sent | B-43` on separate lines. In the second put

```text
Q-750 | 81x40
Q-75 | 648 × 324 px
B-43 | 81 × 40 px
q-75 | 648 × 324 px
162 × 81 px | Q-75
B-43 | 324 × 162 px
RX-913 | ???
```

1. With **Q-75** selected, request **Размер по файлу**, choose Explorer and the second document. No size should be offered until you demonstrate the code order.
2. Select **Batch B-43** and use **File status** in the first document. Choose **Teach code order** and drag over the last status after **Ready**. Verify **Last exact code**. Return to **Q-75** and request **Size by file** with the second document. Expect line 5, **50%**. Confirm once, independently read **162 × 81** in Paint and decline to save the scale.
3. Select **Batch B-43**. Choose **Tasks → Next size**. Expect line 6, **200%**. Change the selection to **Duplicate B-43** before confirming. Verify the canvas stayed at **162 × 81**. Repeat with **RX-913**. Expect a size error on line 7.
4. Return to **Duplicate B-43**. Repeat, confirm the new preview and check **324 × 162**. Do not save an image. Undo both resizes.

**Teach directly in the list.** Use a fresh profile and a **648 × 324** canvas. Choose **Size by file** with **Q-75** selected. Change to **Batch B-43** before clicking **Teach code order**. Expect the changed input to stop the lesson. Request the same task again with **Batch B-43**. Show only **81 × 40** on line 3 without the unit. No order should be saved. Retry with **324 × 162 px** on line 6. Check **Last exact code**. Select **Q-75** before **Preview size**. Expect line 5 and **25%**, without picking windows again. Approve once. Read **162 × 81** independently and choose **Save ÷ 4**. Use **Tasks → Selected number** on **36** in another window to find **9** in a third document. Check the selected range and undo the resize.

### Correct a size in place

Start **ManualWindows** with an empty lesson profile, a blank **162 × 81** Paint canvas and the Explorer names above. Use this Notepad document.

```text
10 x 324x162 px
Box 324x162 px
324x162 px × 10
Q-75 | 648 × 324 px
B-43 | 81 × 40 px
486 × 243 px | Q-75
B-43 | 324 × 162 px
RX-913 | 162 × 81 px
```

1. Select just `324x162 px` on each of the first three lines for **Size from text**. Only line 2 should offer a preview. Cancel it.
2. Use **Size by file** with **Q-75** and teach the size on line 4. Select **Batch B-43** and choose **Preview size**. Line 5 has the wrong aspect ratio. Choose **Correct code order**, wait for **Ready**, then drag over the whole size on line 7. Check **Last exact code** and the unchanged canvas. Preview again and approve once. Expect **324 × 162**. Decline to save the scale.
3. Use **Next size** on **Q-75**. Expect line 6 and **150%**. Choose **Correct code order**. After **Ready** show the same row. The order should stay unchanged and the old approval should be unavailable. Retry with line 4. Check **First exact code** and preview again. Approve **200%** once. Check **648 × 324** independently.
4. With **RX-913** check line 8, **25%** and no correction button. Cancel and undo both changes in Paint.

## Resize from selected text

Use **ManualWindows**, a blank **270 × 135** Paint canvas and two Notepad windows. In the first put **35**. In the other put **324 × 162 px**, **324x161**, **540x270**, **162x81**, **420**, **42.5** and **42** on separate lines.

Start with no saved calculation. Use **Apps → mspaint → Size from text…** on the second line. Expect a proportion warning. Select the first line including its line ending, preview it, then select line 3 before **Resize once**. Verify that Paint stayed at **270 × 135** and no operation was offered. Preview line 1 again, approve once, independently check **324 × 162** in the status bar and choose **Save 120%**. Under **Tasks → Selected number**, use **35** from the first editor and the other document as the destination. Check that the preview left line 1 selected. **Show match** should select exactly **42** on line 7. Undo the resize in Paint.

In a fresh session with the **324 × 162** canvas, select line 4 and ask **Размер из текста** in Tasks. Approve the **50%** preview, check **162 × 81** in Paint and save **÷ 2**. Switch tabs in the same Notepad window. **Tasks → Next size** must stop. Restore the original tab and select line 1. **Next size** must preview **200%** directly. Approve once, independently verify **324 × 162** and cancel the offer to save **× 2**. Check **÷ 2** remains available. Ask **Следующий размер**. No resize should be offered. After **Forget operation** the same prompt must no longer reuse the pair.

## Transfer a percentage

Use separate Notepad windows. Put **12**, **24**, **36**, **35** on separate lines in the first. Put **9**, **18**, **270**, **27**, **540**, **54** on separate lines in the second. Start from the second window in **Apps → Teach from pairs…**. Select **12 → 9**, then **24 → 18**. Check that the first example allows two choices and the second leaves **75%**. Save it. Select **36** and choose **Check next → Show match**. Read back the selection on line 4.

Open a blank **160 × 80** canvas and choose **Tasks → Paint… → Resize once**. Check **120 × 60** in Paint. Now demonstrate **150%** with **Read scale**. After **Ready**, click **OK** in Paint, check **180 × 90** and save the proposed rule. Use **Selected number** with **36** to verify the two-digit match on line 6. Select **35** and choose **Check again**. Confirm that there is no new approval and the old selection stays put. Undo the canvas changes.

Repeat the lookup with a selection that includes exactly one trailing line break. When demonstrating in Paint, also leave the dialog open for more than 30 seconds. Confirm that the countdown continues from **Ready**, click **OK** before it runs out and verify both axes. With a saved operation, let a second observation expire. It must leave the dialog untouched and the previous operation available.

## Follow a pack count

Use three separate Notepad windows. Put the following lines in the journal, history and guide respectively. Use plain text. Prepare four empty files in a folder with the names below.

```text
amount 36 | Batch B-00
Batch 501 | amount 19
Batch B-43 | amount 36
Batch Z-2 | amount 360
amount 18 | Batch Q-75
Batch QQ-0 | amount 180
```

```text
new | B-43
queued | Q-75
skip | B-430
отправлено сегодня | B-43
ignored | B-43-1
передан на склад | Q-75
```

```text
new | Accepted
отправлено сегодня | Dispatched today
Warehouse received | передан на склад
```

1. In a fresh exercise, demonstrate **12 ÷ 2 = 6** as in [Transfer a Calculator operation](#transfer-a-calculator-operation). Save **÷ 2**.
2. Select **Payment 36.txt** in Explorer. Use **Tasks → File Explorer**, choose the folder and journal, wait for **Ready**, then drag over **B-43** on line 3. Let Replay finish without changing focus. **Follow link** to the history. Use **Teach answer** and drag over **отправлено сегодня** on line 4 after **Ready**.
3. Select **Invoice 72.txt**. Choose **Tasks → File number**, Explorer and the journal. Check the difference between the first numeric match on line 1 and **Follow Batch · line 3…**. Follow the latter into history, use **Look up answer…** with the guide, then **Show explanation**. Independently check for **Dispatched today**.
4. Select **Payment 18 ref 36.txt** and click **Check again**. Expect no selection and no previous result action. Within the original minute, select **Payment 36.txt** and check again. Approve only the explanation. Expect **Warehouse received**.
5. Try **Invoice 144.txt**. The journal has no 72. Check again with **Invoice 72.txt**, then switch to **Payment 36.txt** before approving. Expect a new preview and no selection sent.

### Try the same lessons directly

After step 2 above, enable **Go straight to the guide** in Tasks. Start with **File number** and **Payment 36.txt**. Choose the folder, journal, history and guide. Only **Show explanation** should require approval. Verify **Warehouse received**. Enter **36** in Calculator, return to Tasks and choose **Calculator**. Pick the same documents. Verify **Dispatched today**. Check both times that the original journal and history selections remain intact. Press Escape at the history picker on a third attempt. Expect no selection. Clear the option and confirm that **File number** stops at the journal again.

### Transfer to three new windows

1. Complete a direct guide selection above with the journal on the left, history in the middle and guide on the right. Use three separate Notepad windows in a clear row. Choose **Same windows** to confirm the order if you rearranged them. Approve an actual change of selection.
2. Minimize all three. Open three different Notepad windows in the same order with the following texts. Use one window per block. Keep other Notepad windows minimized.

```text
Партия K-11 | сумма 72
Партия K-22 | сумма 172
Партия K-18 | сумма 18
сумма 72 | Партия R-52
Партия K-33 | сумма 72.5
Партия K-44 | сумма 720
```

```text
R-52 | в пути
K-18 | принято
R-52 | можно забирать
R-520 | задержано
```

```text
Ready for pickup | можно забирать
принято | Order accepted
в пути | In transit
задержано | Delayed
```

3. Select **Invoice 144.txt**. Choose **File number**, Explorer and **Use layout**. Expect 144 ÷ 2 → 72 → R-52 → можно забирать. Check that the preview leaves the documents alone. Approve **Show explanation** and verify **Ready for pickup**.
4. Within one minute, select **Payment 36.txt** and **Check again**. Expect **Order accepted** after approval. Restore the first set and minimize the second. Use **Calculator** with 18 and **Use layout**. Expect **Warehouse received**.
5. Add a blank Notepad window. Verify that only manual choices appear. Minimize the guide so the blank window replaces it. The group should still be absent.

## Transfer a Calculator operation

Run **-ManualWindows** with a fresh scratch directory. Open two different Notepad windows. Use one as input with separate lines for **18**, **19** and **36**. In the other put **144** and **72** on successive lines. Select one file named **Packs 18.txt** in File Explorer. The file contents do not matter.

1. Show only a number in Windows Calculator. **Apps → CalculatorApp → Read calculation** should ask for a completed calculation. Finish **7 × 4 =**, repeat the read and accept **Save × 4**.
2. Use **Tasks → File number**. Pick Explorer, expand **Other apps…** and choose the result editor. Approve with **Show match**. Read the actual selected text and check **72** on line 2.
3. Select **36** in the input editor. Use **New source…** to choose that selection. Expect a preview for line 1. Before approval, change the input to **19**. Approve the old preview. Expect no match and no change to the original selection. Restore **36**, use **Check again** and approve. Check **144** on line 1.
4. Use **New source…** to return to Explorer. Check **72** after approval. Start a new **Selected number** task with **36** and use the short list for both editors. Check **144**. Use **Forget operation** and verify that the calculation row disappears and the normal task shortcuts remain.

## Search in Windows Notepad

Use `-ManualWindows` in a fresh scratch folder. Open a spare plain text document in Notepad containing these ten lines.

```text
Phase 1 RETRY
Phase 2 Retry
Phase 3 RETRYING
Phase 4 RETRY
Phase 5 DoNotRETRY
Phase 6 retry
Phase 7 RETRY
Phase 8 RETRY
Phase 9 OK
Phase 10 Retry
```

In **Tasks**, enter **Покажи последнее «RETRY»**. Select Notepad and check the preview. Repeat the same request after each of these individual lessons in **Apps → Teach one action**. Wait for **Ready** before clicking a setting.

| What you show | Expected count | Last line |
| --- | ---: | ---: |
| No lessons | 9 | 10 |
| Enable **Учитывать регистр** in FindWpf | 6 | 8 |
| Enable **Match whole word only** in (dialog) FindForms | 4 | 8 |
| Disable **Учитывать регистр** in FindWpf | 7 | 10 |

Use **Show match** to reveal a result. Verify the five selected characters and line number in Notepad. Repeat the request and expect **Already selected**. The editor should remain unmodified. Keep these exercises separate from your own documents.

### Transfer the match direction

In the exercise above, choose Notepad in **Apps**, click **Teach match** and wait for **Ready**. Drag across `Phase` in the last line. Open a different text document containing several copies of another word. Ask **Show “invoice”** if the new word is `invoice`. Check the last matching line, approve once and check that Notepad reveals the selection. Repeat with **Show first “invoice”** to override the preference once. Changing tabs between preview and approval should cancel the selection. **Forget match** should leave both search options intact.

### Pass a result between apps

Keep the last-match and whole-word lessons. In one Notepad window put each of `72`, `144`, `72`, `720`, `144` on its own line. Leave the caret at the start. In a separate window use `144`, `144A`, `144`. In Calculator compute 36 × 2. Ask **Find calculator result** and choose the first window. Expect line 3. Double the result before clicking **Show match**. Expect a new preview for line 5 and no selection. Approve once. Ask **Count selection** and choose both windows in order. Expect two and no change to the second window. No numbers belong in the request or the saved lessons.

### Learn the lookup rule

Start a fresh `-ManualWindows` exercise. Use the two Notepad windows in the example below. Leave both unselected, with no search options taught. Compute 12 squared. Enter **Teach calculator link**, choose the journal and drag across **RX-913** on the second line after **Ready**. The first 144 belongs to a different batch. A text search from the end would land inside 1440. Only the last whole amount explains the selection.

Choose **Follow link** and the shipment window. Confirm the preview. Expect the first line, since you have given no preference for the destination. Divide by two and use **Check again**. After confirmation expect the fifth line. Check that the input selection in the journal and both files remain unchanged.

### Learn which answer to reveal

For the shipment sample below, use semicolons as shown. After **Follow link**, choose **Teach answer** instead of **Show match**. When Replay is ready, drag across `shipped` on line 2. Change 144 to 72 and use **Check again**. Approve with **Show answer**. Expect only `picked up` on line 5 to be selected. To try the reverse column order, use a fresh destination containing `ready for pickup ; RX-44` and start **Trace calculator result**. Expect only `ready for pickup`. With `ready ; RX-44 ; held`, expect no new selection. Choose **Forget answer** to return to finding codes.

### Switch between Calculator and File Explorer

For a picker check, position three Notepad windows of a single process side by side. Open **Tasks → Selected text** and pick the right window. In the next picker the other two should still read **Left** and **Middle**. Cancel before teaching. Windows with coincident centers should show no position hints.

Use the two sample columns below in separate Notepad windows. In a separate folder create two empty files named `Invoice 144.txt` and `Invoice 72.txt`. Keep one selected in the active Explorer tab.

1. In a fresh exercise select the 144 file. In **Tasks → File Explorer**, choose the folder window and the journal. After **Ready**, select `RX-913` on journal line 2. Choose **Follow link**, then the shipment window. Use **Teach answer** and select `shipped` on line 2 after **Ready**.
2. Leave 144 selected. Display 72 in Calculator. Use **Tasks → Calculator**, choose both editors, then **Show answer**. Expect only `picked up` on line 5.
3. Use **Tasks → File Explorer** with the same editors. Expect line 2. Change the selected file to 72 before approval. The previous request must not select line 2. With both files selected expect a request to choose one. Neither file should open.

### Refine a single answer

Use the same journal and a fresh lesson store. For the shipment log use the lines below. Show the 144 link and its only answer. Select 72 in Explorer and click **Check again**. Expect three exact records and **Teach order**. The previously selected text must remain unchanged. After **Ready**, show `picked up`. Display 15 in Calculator, add `Amount 15 | Batch 819` to the journal and start a fresh request with **Tasks → Calculator**. Approve once. Expect `delivered` alone, even though the answer switched columns.

To try the shortcut, include the 15 row before starting. After the first demonstration of `shipped`, use **New source…** to choose Calculator at 15. Use **Teach order** on `delivered`. Select the 72 item in Explorer and switch back using **New source…**. Expect `picked up` after approval. Try a third Notepad window with 144 selected in a sentence. Pick **New source… → Selected text** and approve. Expect `shipped`. Neither editor should need to be chosen again. Change the journal tab and try the shortcut. Expect no selection and a request to choose the windows again.

```text
RX-913 | shipped
RX-44 | in review
RX-44 | in transit
RX-44-A | skip
picked up | RX-44
819 | queued
819 | delivered
8190 | skip
```

### Interpret the answer in a guide

Use the journal including the 15 row and the shipment log from [Refine a single answer](#refine-a-single-answer). Open this guide in a third Notepad window.

```text
shipped | Handed to carrier
picked up | Collected by recipient
delivered | At destination
```

1. Demonstrate the 144 lookup from Explorer and its only answer. Choose **Look up answer…**, pick the guide and approve **Show explanation**. Verify that only `Handed to carrier` is selected.
2. With 15 in Calculator, choose **New source… → Calculator**. Expect **Review history**, with no change in the guide. Click it, then **Teach order**. After **Ready** drag over `delivered`. Choose **Continue to guide**. No document picker should appear. Verify `At destination` after approval.
3. Enter 72 in Calculator. Use **Check again**. After approval, verify `Collected by recipient`. The history should still have `delivered` selected. A new preview must read its own answer independently of this selection.
4. For a negative case, return to the 144 file via **New source…**. Change the Explorer selection to 72 before clicking **Show explanation**. Expect a fresh check and no selection sent. Changing the history tab must invalidate the route. Two definitions for the same status must never inherit the last-record preference.

### Trace a reference

1. Keep last match and whole word. In a separate example line `Batch 5217`, show **Teach key** by dragging over the four digits. Check that the summary says **Batch**.
2. Open two different Notepad windows. In the first put the left sample below, one entry per line. Put the right sample in the second.

   | Journal | Shipments |
   | --- | --- |
   | Партия K-100 сумма 144 | RX-913 ; waiting |
   | сумма 144 Партия № RX-913 | RX-913 ; shipped |
   | Партия J-8 сумма 1440 | RX-913-A ; ignore |
   | Сумма 38 Партия 414 Партия 704 | rx-913 ; ignore |
   | Сумма 72 Партия RX-44 | RX-44 ; picked up |

3. Compute 12 squared in Calculator. Ask **Trace calculator result** and choose the journal followed by the shipment log. Expect line 2 in both documents. Approve once. Check the selection in the shipment log and the unchanged caret in the journal.
4. Within a minute divide by two in Calculator. Click **Check again**. Expect a new preview for line 5 in both documents. Only after approval should the shipment selection change to RX-44.
5. Switch the journal tab. Click **Check again**. Expect Replay to ask for fresh window choices. Return to the journal and ask **Trace “38”**. Expect an ambiguous reference on line 4. In both cases the shipment selection should stay unchanged.

## Ask for a suggestion

After teaching a single action in one sample window, choose **Tasks** and type **Suggest an app skill**. You can also use **Do what I showed you**, **Подбери навык**, **Сделай как я показывал** or **Сделай как я показывала**. Use these exact phrases. They also work in the Studio Overview composer.

1. Press **Enter**. Check that the previous window is no longer selected. Cancel the picker with **Esc**. Selecting a window normally after cancelling should leave **Apply once** disabled.
2. Enter the command again. Pick the other notebook. Expect a suggestion only after choosing the window. Its match count should still be unchanged.
3. Check the proposal and click **Apply once** or **Apply both** if it fits. If there is no clear choice, select the lesson manually and click **Preview in app**.

## Try Windows Find

Use `-WindowsFindOnly -AllowInput` for the supplied-gesture check. For each filter it checks a complete search, Stop after the checkbox notification, an immediate reversal by the notebook, and replacement of both owner and dialog after preview. A notification alone must not count as a second search. The replacement dialog must receive zero changes and zero searches.

Replace `-Manual` above with `-ManualWindows`. One notebook uses the standard [Windows Find dialog](https://learn.microsoft.com/en-us/windows/win32/dlgbox/find-and-replace-dialog-boxes). The other uses a Russian WPF search panel. The sample query is **fox**. Leave it unchanged.

1. Click **Find Next** in the Windows dialog. The notebook should report **7 of 8** matches. In Replay select **(dialog) FindForms**, not the window displaying the count.
2. Click **Teach one action**. After **Ready**, check **Match case** in the dialog. After **Learned**, click **Find Next** again. Expect **3 of 8**.
3. Choose **FindWpf** in Replay. Click **Suggest**, review **Match case · on**, then **Apply once**. Wait for the check to finish before moving the mouse. The other notebook should go from **70 to 30** matches.
4. With **FindWpf** still selected, teach **Только слово целиком** the same way. Leave the first checkbox alone. Expect **10** matches.
5. Return to **(dialog) FindForms** and request a suggestion. Apply **Whole word · on** once, then use **Find Next**. Expect **1 of 8** with both options on. Preview the lesson again. It should say **Already set**.

The Windows count changes only on **Find Next**. The host reads the flags sent by Windows and counts the sample words independently of Replay. Replay checks the option in the interface. It does not read the count. If the check is interrupted, try **Check result** before doing anything else. This only reads the option and leaves history unchanged. Windows labels must be supported by Replay. Closing the exercise discards the lesson.

### Combine two familiar choices

Start a fresh `-ManualWindows` example. The two apps share two search options. In **FindWpf**, click **Скрыть список** to hide the extra list. The Windows dialog has no results list either.

1. Select **FindWpf**. Use **Teach one action** and wait for **Ready**. Enable **Учитывать регистр**. After **Learned**, start a *new* **Teach one action** lesson and enable **Только слово целиком**. Expect 70 → 30 → 10.
2. Select **(dialog) FindForms** and click **Suggest**. With only one example of each option, the equal counts leave the choice open. Click **Find Next** to check the original 7 of 8.
3. Use **Сбросить фильтры** in the WPF window. Repeat step 1 with the list still hidden. Leave both Windows options off.
4. Choose **(dialog) FindForms** and click **Suggest**. Expect **Match case · on → Whole word · on**. **Preview in app** narrows the plan to the first option. Use **Suggest** again to restore the combined preview.
5. Click **Apply both** and keep the pointer still until both steps have been checked. Use **Find Next** to confirm 1 of 8 matches. No new lesson should appear. Both individual lessons keep two examples and gain one verified use from a suggestion.

To try an interruption instead, press **Esc** after Match case turns on, while Whole word is still off. Choose **Check result** in Replay. Expect **1 of 2 match** and both current values. **Find Next** should give 3 of 8. Checking leaves both counts untouched. If you stopped after the second change, you may see **2 of 2 match** and 1 of 8 instead.

When the first change is visible and the second was never attempted, **Apply step 2** offers just the remaining setting. The button requires a new click. The WPF exercise checks that each option changes exactly once and only Whole word gains a verified use. It also introduces a duplicate option after this preview and checks that neither copy changes. A different list position blocks the offer.

The WPF fixture also scrolls between two interior positions. Both count as the same position for choosing a lesson. Move the list after preview and expect 70 matches with no filter change. Move it after the first filter and expect 30 matches, one Match case change and no Whole word change. Repeat the latter check after stopping and reviewing **Apply step 2**. With no movement, the two filters should leave 10 matches.

For two search filters recorded together with **Teach two steps**, check the same stop in WinForms and WPF. **Check result** should offer **Apply step 2**. Both settings should change once and the interrupted pair should earn no history credit. The `-PairsOnly` check also stops after both settings change and tests an application that immediately reverses the second change. Even though that last view looks like a stop after step one, the result must remain read-only.

The order comes from two independent choices in two visible states. It does not require the two demonstrations to have occurred in the same session. Replay never captures the intervening activity. Use **Teach two steps** if you need to specify a different order.

**ChoicesOnly** also checks a position the examples skip. The harness supplies two separate gestures twice at the top of a WinForms list. Replay should offer no pair halfway down the Russian WPF list. Repeat both choices twice at the bottom in WinForms. Now **Apply both** should change each filter once and leave 10 of the original 70 matches, with the same first visible row. Reload the lessons. Each should have four demonstrations and one verified suggestion. The suggestion adds no independent vote.

To try a destination without a results list, start a fresh example and **keep the list visible** in FindWpf. Show Match case and then Whole word as two individual actions twice with the list halfway down, resetting the filters each time. The Windows dialog should still have no clear preference. Scroll to the top of the list in FindWpf and repeat both examples there twice. Ask for a suggestion in the Windows dialog. Check the order, then choose **Apply both** and click **Find Next**. The expected count is 1 of 8. The list positions are used only to compare choices. Replay does not scroll the destination.

In one Windows run with clicks through Computer Use, the first two demonstrations of each action gave no clear preference in the dialog. After the other two, Replay proposed the ordered pair. The host counted 7 of 8 before and 1 of 8 after **Find Next**. Resetting FindWpf and accepting its suggestion returned 70 matches to 10. The exercise used generated documents and the standard Windows dialog. Replay learned from the observed choices. It did not receive those match counts during selection.

## Teach a preference and correct it

Replace `-Manual` above with `-ManualChoices` in a fresh scratch folder. The English WinForms and Russian WPF examples both start at **70** matching lines. The Russian one adds a third option, **Поиск по кругу**. Leave it off. This exercise starts with empty memory each time.

1. Select **FindForms** in Apps. With the list visible, click **Teach one action**, wait for **Ready**, then click **Whole words only** in the English window. Wait for Replay to confirm and check that the app shows **40**. Click **Reset filters** outside the lesson. Repeat once, including the reset.
2. Click **Hide list**. Teach **Match case** twice the same way, resetting after each lesson. Each change gives **30**.
3. Select **FindWpf** and click **Suggest**. With the list visible, expect **Whole word** even though the last lesson was Match case. Check that the count stays at **70** until **Apply once**. It should then read **40**.
4. Click **Сбросить фильтры**, then **Скрыть список**. Suggest should now offer **Match case**. Apply once and check for **30**.
5. To change the rule, reset the Russian filters and keep the list hidden. Use **Teach one action** to show **Только слово целиком** once, then reset. **Suggest** should report **No clear preference**. Teach the same change again and reset. The next suggestion should give **40** when applied.
6. With the English list still hidden and its filters off, suggest and apply there. The expected count is still **30**.

Replay distinguishes these two views by the controls they expose, including the extra option. Two programs exposing the same supported controls in the same states share a preference. Confirming a suggestion does not give it another vote. The examples count matches independently. In an ordinary app Replay verifies the supported control state only.

## Transfer a tab switch

1. In **Apps**, select **FindForms** and click **Teach one action**. Wait for **Ready**, then click **Preview** at the top of the English notebook. Wait for **Learned**.
2. Select **FindWpf** and the **Open Preview** lesson. Click **Preview in app**. The Russian notebook should still show **Главная**.
3. Click **Apply once** and leave the mouse still. **Предпросмотр** should open at the bottom right and show the Russian notebook's own selected note.

Replay checks the selected tab again about 2.6 seconds after applying the action. The notebook independently records its state in `$scratch/session/FindWpf.json`. On this first switch, expect `tab=1` and `tabChanges=1`. Inspect the note contents visually.

## Open Settings and change an option that starts hidden

Replace `-Manual` with `-ManualPages` in the command above and use a fresh scratch path. Both notebooks start on Home.

1. Select **FindForms** and **Teach two steps**. At the first prompt click **Settings**. At **Ready · Step 2** turn on **Match case**. Wait for **Learned**.
2. Select **FindWpf** and the learned pair. Choose **Preview in app**. The second notebook should still be on **Главная** with 70 matches.
3. Choose **Apply once**. Wait for **Verified**. The notebook should open **Настройки**, enable **Учитывать регистр** and show 30 matches. Check both JSON records for `tabChanges=1`, `caseChanges=1`, `wordsChanges=0` and `matches=30`.

In another run, stop after the page settles and before the checkbox changes. **Check result** must leave 70 matches. If Replay already recognized the control, choose **Apply step 2** and expect 30 matches and one change to each of the tab and checkbox. Stopping while the page is still loading only permits a read of the tab. `-PagesOnly` checks both a taught pair and two separate lessons, including the original expiry clock, unchanged history and read-only outcomes for missing, ambiguous, unrelated or already satisfied options.

To transfer the lesson to a search panel without tabs, use `-ManualDirect` instead of `-ManualPages` in a new scratch folder. Teach the same two steps in FindForms. FindWpf now shows the option immediately. Its preview should say that Replay will skip opening Settings. After approval, expect 30 matches, one case change and no change to whole words. A second preview should say **Already set**.

Use `-AllowInput -PagesOnly` without any manual switch to check both directions, delayed controls, an already open tab, an already satisfied toggle and extending **Open Settings** with **Whole word**. A missing, duplicate or unrelated control must leave both toggles unchanged and earn no verification. The same group checks the direct route in both directions and rejects a duplicate that appears after preview.

## Combine separate lessons

Start a fresh `-AllowInput -ManualDirect` run. Use **Teach one action** twice. Wait for **Ready** before each demonstration and for **Learned** afterwards.

1. In **FindWpf**, turn on **Учитывать регистр**. In **FindForms**, open **Settings** and leave both options off. Click **Home** after learning finishes.
2. Keep **FindForms** selected in Replay, choose **Match case · on** and click **Preview in app**. Check for **Two learned actions**. The Home tab should still show the original list.
3. Click **Apply once**. Wait for **Verified** and check for 30 matches. Only the search option lesson should gain one verified change. There should still be two single lessons.

The `-PagesOnly` check also covers a missing navigation lesson, an option already set, duplicates, an option outside the page and forgetting the route between preview and apply. It checks the notebook's own counters and reloads the lessons and preference history.

## Compare two windows

1. Use the manual Windows exercise. Open Calculator in restored mode near the center and display 72. In another restored window, open a short Notepad document containing 144 and 72 on different lines. Make room for it on one side of Calculator.
2. Select Calculator in **Apps** and click **Remember position**. In **Tasks**, enter **Find calculator result** and choose Notepad. Neither window should move during preview.
3. If the preview offers **Show + move**, approve it. Verify that only 72 is selected and the document occupies the proposed side without covering Calculator. **Undo move** should return the document to its original spot and leave the selection intact.
4. Change 72 to 144 in Calculator. Within the original minute, use **Check again**. Confirm that the proposed line changed. **Show match** highlights 144 without moving anything. **Beside source** and **Move once** still work separately.
5. To test a stale approval, clear the selection and start a fresh preview. Change the number before choosing **Show + move**. Expect a new preview without a selection or move. Change the destination tab instead and expect a stop.

For a repeatable comparison use `-PositionOnly` instead of `-Manual` and click **Run app checks**. Both fixtures report their own bounds. The check compares a plain position transfer with **Keep clear of…**, checks exact undo and closes the fixed window before a second approval. On a small work area it checks for a refusal if neither window can fit beside the other.

## Transfer a position without using tab names

Add `-EdgesOnly` to the manual command above with a new scratch folder. Select **FindForms → Teach tab position**. Wait for **Ready**, then click **Done**. It is the rightmost of three tabs. After **Learned**, select **FindWpf** and preview the lesson. The panel should show **Tab 3 → 5 of 5** while **Лес** is still open. Choose **Apply once**. The Russian window should select **Итоги**. Its independent record uses zero-based indices, so expect `tab=4`, `tabCount=5` and `tabChanges=1`.

The automated `-AllowInput -EdgesOnly` check also goes in the opposite direction. A change to the starting selection invalidates the preview. Two other cases move a tab or temporarily switch away from it. Both must leave the saved verification count unchanged.

The same check minimizes an owned notebook after preview. Applying to the hidden window must discard the approval, leave the selection unchanged and keep the notebook selected in Replay. After restoring the notebook, the next preview must work without another window search.

### Try Windows Calculator

1. Open a blank Calculator in Standard mode. Expand it until **History** and **Memory** are both visible. Start on **History**. Launch the manual `-EdgesOnly` exercise above with a new scratch folder.
2. Select Calculator in **Apps**. Some Windows versions show **CalculatorApp (Windows frame)**. Click **Teach tab position**, wait for **Ready**, then click **Memory**. The lesson should say **Open rightmost tab**.
3. Pick **FindWpf**. The preview should show **Tab 3 → 5 of 5**. After **Apply once**, check for **Итоги** and one verified change.
4. In **FindWpf**, click **Teach tab position**. Wait for **Ready**, then choose **Маршрут**. Preview the new leftmost lesson in Calculator. Expect **Tab 2 → 1 of 2**. Apply once and check that **History** is selected. Preview again and check for **Already set** with no extra credit.

This manual check used an expanded Windows Calculator. A build that hides the row, presents multiple groups or omits UI Automation selection data cannot offer this action. The automated test host never opens Calculator.

## Teach two steps

Return both notebooks to **Home** / **Главная**. Start with both search options off. Choose **FindForms** and **Teach two steps**. At **Ready**, enable **Match case**. Wait for **Ready · Step 2**, then enable **Whole words only**. A supported tab switch or scrolling to the top or bottom can also be the second step.

Preview the pair in **FindWpf** and apply it once. For the two search options, the count should fall from 70 to 10. Check that `caseChanges` and `wordsChanges` each equal 1. Close the Apps panel to end the manual session.

## Add a step after applying a lesson

1. Start a fresh `-Manual` session. In **FindForms**, choose **Teach one action**. Wait for **Ready**, then enable **Match case**.
2. Select **FindWpf** and the learned action. Choose **Preview in app** and **Apply once**. After **Verified**, click **Add a step** within one minute. Wait for **Ready · Step 2**, then click **Предпросмотр** in the same window.
3. After **Learned**, turn **Match case** off in **FindForms**. Preview the new pair there and apply it once. Expect **Preview** to open with 30 matches. The original one-step lesson should still be available.

## Automated checks

Omit both switches to build only. For automated checks, drop `-Manual` and keep `-AllowInput`. Click **Run app checks** and leave the desktop free. See `$scratch/session/checks.log` for results. Use one group switch per run. Both `-PagesOnly` and `-ExtendOnly` require separate runs with empty stores. Other groups include `-TabsOnly`, `-EdgesOnly`, `-PairsOnly`, `-ChoicesOnly`, `-ScrollOnly` and `-PositionOnly`.

Use `-CorrectionOnly` to isolate the correction check from the full suite. A new demonstration in FindWpf changes the second step from **Match case on** to **Match case off**. Expect a new revision with zero verified uses. In FindForms, the corrected pair should yield 40 matches whether **Whole words only** starts on or off. If already on, only the second step should run. The separate **Match case on** lesson should still yield 30.

`-ExtendOnly` runs separately with an empty store. After the new pair returns to FindForms, expect `caseChanges=1`, `tabChanges=1`, `wordsChanges=0` and one verified use per lesson. Stopping at **Ready · Step 2** must leave the single lesson intact. Accepting a suggestion must leave **Add a step** hidden.

**ChoicesOnly** checks both directions with fresh examples. First, teach **Match case** beside a list and **Whole words only** without one. A Russian destination without Wrap search should get no suggestion until both choices repeat with Wrap search off and on. Then check the explanation and 30 matches with the list or 40 without it. Forget both lessons. Teach the opposite preferences in simpler windows, then check four Russian windows starting at 70 matches. Two add **Поиск по кругу**. The destination checks for 40 matches with the list and 30 without it. The extra option must stay off. The full run also exercises earlier lessons and contested choices.

[AppChecks](AppChecks.cs) supplies synthetic gesture samples to Replay and changes the example controls through Windows UI Automation. It applies lessons through the normal Replay path and reads each app’s own state. The interactive modes `-Manual`, `-ManualPages`, `-ManualDirect` and `-ManualChoices` exercise the mouse input hook with your clicks.

## Checking the choice without a desktop

Run `./tests/replay_apps/Test-PreferenceTransfer.ps1 -Assembly $dll` in Windows PowerShell. It runs the built Studio suggestion code in memory. The JSON includes hashes of the test set, DLL, probe and serialized examples before and after the predictions. The same check runs with `tasks/Test-ReflexReplay.ps1`.

Two simulated users have opposite preferences. Each shows two choices with a list present and two without. Both options start unchecked in all cases. Add one previously unseen control to each view, either Preview, Settings, History or Wrap search. This yields 16 cases for the same two choices. The two histories share identical action counts and candidate order.

| Method | Correct on changed views | Incorrect | No suggestion |
| --- | ---: | ---: | ---: |
| No lessons | 0 | 0 | 16 |
| Counts alone, tied | 0 | 0 | 16 |
| Exact control states only | 0 | 0 | 16 |
| Always choose Match case | 8 | 8 | 0 |
| Compare demonstrated preferences | 16 | 0 | 0 |

All four unchanged views matched with either exact lookup or comparison. Replay withheld a suggestion for ten split votes and two conflicting comparisons. The serialized examples had the same digest before and after the run. The set covers a narrow change to known controls. It measures recommendations only. It cannot establish how often Windows exposes the right control or whether an action succeeded in another app.

Two regression sets check how the choice changes as examples accumulate. With a third option or a two-step lesson present, the earlier rule missed eight of nine expectations. With new manual votes, accepted suggestions and forgotten lessons, the next version missed six of eighteen. The revised comparison requires a majority to support a transfer and considers contradictory choices even before they reach a majority. The approved examples retain their own suggestion count. The check expects five recommendations and four abstentions in the first set, then ten recommendations and eight abstentions in the second.

### Missing controls

The same probe omits Wrap search, Regular expressions or History. It varies whether a list is present and whether the destination adds a Preview tab. Some histories give Match case one extra manual verification. The starting memories and scenario definitions are fixed for the three builds below.

| Synthetic choice rule | Expected suggestions returned with the right evidence (36) | Expected abstentions (96) | Missed expectations |
|---|---:|---:|---:|
| Before omission support (`2aeec6eb`) | 0 | 48 | 84 |
| First pass with popularity fallback | 36 | 48 | 48 |
| Repeated comparisons with conflict handling | 36 | 96 | 0 |

The 48 unwanted suggestions came from a global preference when only one state was known, a vote was weak, the choice flipped, or two controls disappeared. A suggestion with the right label but the wrong evidence also fails the probe. The probe checks the ranking code and memory integrity. Only the separate Windows checks exercise the actual controls.
