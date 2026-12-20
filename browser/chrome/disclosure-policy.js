// Plan from the current bounded semantic observation, not selectors or page instructions.
// The caller binds requests to one document. The actuator rechecks the exact
// record and its uniqueness before opening it and independently verifies state.
const cleanLabel = text => typeof text === "string" && text.length <= 120 &&
  !/[\u0000-\u0008\u000e-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u.test(text)
  ? text.trim().replace(/\s+/gu, " ").normalize("NFC").toLowerCase() : "";
const maxStages = 3;

async function verifyStage(needle, request) {
  try {
    const view = await request("observe");
    if (view?.complete === false) return { status: "incomplete" };
    if (view?.complete !== true || !Array.isArray(view.controls) || view.controls.length > 32) {
      return { status: "unconfirmed" };
    }

    const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/iu;
    const ids = new Set();
    const matches = [];
    for (const control of view.controls) {
      const label = cleanLabel(control?.label);
      if (!label || typeof control.id !== "string" || !uuid.test(control.id) ||
          typeof control.open !== "boolean" || ids.has(control.id)) return { status: "unconfirmed" };
      ids.add(control.id);
      if (label === needle) matches.push(control);
    }
    if (!matches.length) return { status: "not_found" };
    if (matches.length > 1) return { status: "ambiguous" };

    const { id, open } = matches[0];
    // Exactly one optional mutation. Never replay a possibly applied action.
    if (!open && await request("open", id) !== true) return { status: "unconfirmed" };
    if (await request("verify", id) !== true) return { status: "unconfirmed" };
    return { status: open ? "already_open" : "opened", id };
  } catch {
    // Includes cancellation, tab navigation, stale observations and transport loss.
    return { status: "unconfirmed" };
  }
}

export async function runDisclosureGoal({ goal, request }) {
  const needle = cleanLabel(goal);
  if (!needle) return { status: "invalid_goal" };
  const { status } = await verifyStage(needle, request);
  return { status };
}

export async function runDisclosurePath({ segments, request }) {
  const total = Array.isArray(segments) ? segments.length : 0;
  let verified = 0;
  let mutated = false;
  const result = status => ({ status, verified, total });
  if (total < 2 || total > maxStages) return result("invalid_goal");

  // Validate the entire operator path before reading or mutating the document.
  const needles = Array.from(segments, cleanLabel);
  if (needles.some(needle => !needle)) return result("invalid_goal");

  // Admit exactly one path on this document. An expired or replaced session
  // cannot implicitly start again at the page root on a later observation.
  try {
    if (await request("begin") !== true) return result("unconfirmed");
  } catch {
    return result("unconfirmed");
  }

  for (const needle of needles) {
    const { status, id } = await verifyStage(needle, request);
    if (status !== "opened" && status !== "already_open") return result(status);
    verified++;
    mutated ||= status === "opened";
    if (verified === total) break;

    // Advance consumes the verified observation and narrows the next observation
    // to descendants. Earlier IDs and text never authorize a later action.
    try {
      if (await request("advance", id) !== true) return result("unconfirmed");
    } catch {
      return result("unconfirmed");
    }
  }
  return result(mutated ? "opened" : "already_open");
}
