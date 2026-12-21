# Public Wiki maintenance

The main repository owns technical facts. The Wiki presents a shorter index with the [capability catalogue](FEATURES.md), an architecture overview and links to the source documentation. [Page metadata](wiki-pages.json) supplies English titles, summaries and canonical references. The generator populates Implemented Features from the catalogue IDs, names and availability labels.

## Validate and preview

Use Windows PowerShell 5.1 and Git. Select a full source commit that contains the public catalogue and page metadata. The [generator](../tools/Build-PublicWiki.ps1) reads those files from Git and checks source blobs and Markdown heading anchors at that revision. Its report lists each page's SHA-256. Identical inputs produce identical Markdown with no generated timestamps.

```powershell
git fetch origin main
$revision = (git rev-parse origin/main).Trim()
.\tools\Build-PublicWiki.ps1 -Action DryRun -Revision $revision
.\tools\Build-PublicWiki.ps1 -Action Preview -Revision $revision -OutputDirectory .\wiki-preview
```

Choose a new preview folder outside any tracked source tree for normal use. Open its Markdown files in an editor. The navigation uses the public Wiki URLs and the canonical links use immutable source revisions. An unfinished feature catalogue can be previewed explicitly with `-DraftFeatures`. Such builds carry a draft marker, validate against the chosen source commit for other documents, and cannot be synchronized.

## Synchronize and publish explicitly

GitHub requires an initial Wiki page before its separate Git repository can be cloned. Enable the Wiki and initialize it through the authorized GitHub UI if needed. Clone its Git repository separately from the main project. Fetch and select the actual Wiki default branch before synchronization.

```powershell
git clone https://github.com/triple6xseven/ReflexCore.wiki.git
.\tools\Build-PublicWiki.ps1 -Action DryRun -Revision $revision -WikiCheckout .\ReflexCore.wiki
.\tools\Build-PublicWiki.ps1 -Action Sync -Revision $revision -WikiCheckout .\ReflexCore.wiki
git -C .\ReflexCore.wiki status --short
git -C .\ReflexCore.wiki diff
```

Sync requires a clean checkout with the exact public Wiki origin and a source commit reachable from fetched main. It creates missing files and updates previously generated files only when their generated content checksum still matches. Independently authored pages remain in place. A conflicting page, including a hand-written Home or sidebar, stops synchronization before any page is modified. Review the preview and reconcile that page in the Wiki's own history. Preserve its content and links.

On the first synchronization only, pass `-AdoptInitialHome` to DryRun and Sync if the separate Wiki checkout contains the exact GitHub starter text `Welcome to the ReflexCore wiki!`. This explicit option adopts only that Home page. An edited Home or any other conflicting page still stops synchronization. The original starter page remains in Wiki Git history.

Review the listed generated files and their diffs, stage only the intended changes, and commit in the separate Wiki repository. Publication is the explicit normal Git push to its default branch after review. The generator performs no commit, push or remote change. Use the Wiki's Git history to revert a published update. Keep settings, private task prompts, paths and raw measurements out of page metadata. [GitHub Wiki editing and first-page requirements](https://docs.github.com/en/communities/documenting-your-project-with-wikis/adding-or-editing-wiki-pages)
