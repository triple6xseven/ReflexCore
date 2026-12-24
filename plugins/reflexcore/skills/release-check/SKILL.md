---
name: release-check
description: Through the configured ReflexCore MCP server, check an enrolled project's release folder, monitor an existing folder check, or interpret its verified receipt (including when the operator asks to use ReflexCore for a release check).
---

For a new requested release check, use `list_projects` to resolve the exact enrolled project and its available saved presets. Choose the requested preset, normally `release`. If the project is unavailable or choices are ambiguous, report the blocker or ask which to use. Use `submit_saved_handoff` once and retain the returned task ID. A request to inspect an existing task is not permission to submit another check; use `get_task_result` for its exact ID.

If the submission reply is lost before the task ID is recorded, stop. Ask the operator to inspect the pending or historical task in Studio and identify the correct task and ID, reviewing the exact inputs and matching request if possible. Do not select a task by time, guess an ID, claim recovery from the MCP server without evidence, or submit the check again. Leave an ambiguous or missing receipt unresolved.

When `next_action` is `approve_in_studio`, tell the operator which project, preset and task ID await their local review and approval. Do not approve the job on their behalf. Keep the ID for `get_task_result` after approval. During a running task use bounded, spaced checks of that same ID. An absent, unavailable or uncertain receipt is not a reason to submit again. Request cancellation once only when the operator asks, then read the terminal receipt: an accepted cancellation request is not yet a cancelled task, and cancellation does not undo a verified effect.

Report task verification and folder readiness separately. Call a check verified only when its receipt says verified. A verified receipt can still report missing files. Counts are available in the receipt. The detailed report stays local and is opened in Studio.

The plugin uses the single installed `reflexcore` MCP connection, not computer control. If the required tool or connection is unavailable, report the blocker; the operator can enable MCP locally in Studio or reconnect the matching client. Do not create a second server, change settings, bypass an approval, or fall back to another control method for a blocked ReflexCore check. A saved check requires a preset; a request with explicit file inputs can instead use `submit_handoff_check` with paths relative to the selected project, with the same submission, approval and receipt boundaries.
