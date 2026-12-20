// Plan from the current bounded semantic observation, not selectors or page instructions.
// The caller binds requests to one document. The actuator rechecks the exact
// record and its uniqueness before opening it and independently verifies state.
export async function runDisclosureGoal({ goal, request }) {
  const cleanLabel = text => typeof text === "string" && text.length <= 120 &&
    !/[\u0000-\u0008\u000e-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u.test(text)
    ? text.trim().replace(/\s+/gu, " ").normalize("NFC").toLowerCase() : "";
  const needle = cleanLabel(goal);
  if (!needle) return { status: "invalid_goal" };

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
    return { status: open ? "already_open" : "opened" };
  } catch {
    // Includes cancellation, tab navigation, stale observations and transport loss.
    return { status: "unconfirmed" };
  }
}
