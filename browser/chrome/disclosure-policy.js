// Plan from the current bounded semantic observation, not selectors or page instructions.
// The caller binds requests to one document. The actuator rechecks the exact
// record and its uniqueness before opening it and independently verifies state.
const cleanLabel = text => typeof text === "string" && text.length <= 120 &&
  !/[\u0000-\u0008\u000e-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u.test(text)
  ? text.trim().replace(/\s+/gu, " ").normalize("NFC").toLowerCase() : "";
const maxStages = 3;
const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/iu;
const weakWords = new Set(
  ("about another click close details here information items menu more open overview page panel section " +
   "select settings show status that this tools view what when where which with your").split(" "),
);

// An exact whole Unicode word (letters, marks or digits) is evidence only
// with at least four code points and at least one letter, excluding weak words.
function meaningfulWords(label) {
  return (label.match(/[\p{L}\p{M}\p{N}]+/gu) ?? []).filter(word =>
    [...word].length >= 4 && /\p{L}/u.test(word) && !weakWords.has(word));
}

async function confirm(request, operation, id) {
  try {
    return await (id === undefined ? request(operation) : request(operation, id)) === true;
  } catch {
    return false;
  }
}

async function verifyVisibleTarget(goal, request) {
  try {
    const visible = await request("locate-visible", undefined, goal);
    if (!visible || typeof visible !== "object" || Array.isArray(visible)) return "unconfirmed";
    const { status, id, open, depth } = visible;
    const fieldCount = Object.keys(visible).length;
    if (status !== "found") {
      // Only a complete, explicit no-match receipt authorizes lexical fallback.
      return fieldCount === 1 && ["absent", "ambiguous", "incomplete"].includes(status) ? status : "unconfirmed";
    }
    if (fieldCount !== 4 || typeof id !== "string" || !uuid.test(id) ||
        typeof open !== "boolean" || !Number.isInteger(depth) || depth < 1 || depth > maxStages) {
      return "unconfirmed";
    }
    if (!open && !await confirm(request, "open-visible", id)) return "unconfirmed";
    if (!await confirm(request, "verify-visible", id)) return "unconfirmed";
    return open ? "already_open" : "opened";
  } catch {
    return "unconfirmed";
  }
}

async function verifyStage(needle, request, { discovery, intermediate, priorIds } = {}) {
  try {
    const view = await request("observe");
    if (view?.complete === false) return { status: "incomplete" };
    if (view?.complete !== true || !Array.isArray(view.controls) || view.controls.length > 32) {
      return { status: "unconfirmed" };
    }

    const ids = new Set();
    const controls = [];
    for (const control of view.controls) {
      const label = cleanLabel(control?.label);
      if (!label || typeof control.id !== "string" || !uuid.test(control.id) ||
          typeof control.open !== "boolean" ||
          (discovery && typeof control.hasChild !== "boolean")) return { status: "unconfirmed" };
      const key = control.id.toLowerCase();
      if (ids.has(key) || priorIds?.has(key)) return { status: "unconfirmed" };
      ids.add(key);
      controls.push({ label, id: control.id, open: control.open, hasChild: discovery && control.hasChild });
    }
    if (priorIds) for (const id of ids) priorIds.add(id);

    let matches = controls.filter(control => control.label === needle);
    const target = matches.length > 0;
    if (!target && intermediate) {
      const branches = controls.filter(control => control.hasChild);
      // A sole structural branch has no rival. Otherwise require precisely one
      // branch with whole-token evidence; a leaf is never an inferred action.
      matches = branches.length === 1 ? branches : branches.filter(control =>
        meaningfulWords(control.label).some(word => intermediate.has(word)));
    }
    if (!matches.length) return { status: "not_found" };
    if (matches.length > 1) return { status: "ambiguous" };

    const { id, open } = matches[0];
    // Exactly one optional mutation. Never replay a possibly applied action.
    if (!open && await request("open", id) !== true) return { status: "unconfirmed" };
    if (await request("verify", id) !== true) return { status: "unconfirmed" };
    return { status: open ? "already_open" : "opened", id, target };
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
  if (!await confirm(request, "begin")) return result("unconfirmed");

  for (const needle of needles) {
    const { status, id } = await verifyStage(needle, request);
    if (status !== "opened" && status !== "already_open") return result(status);
    verified++;
    mutated ||= status === "opened";
    if (verified === total) break;

    // Advance consumes the verified observation and narrows the next observation
    // to descendants. Earlier IDs and text never authorize a later action.
    if (!await confirm(request, "advance", id)) return result("unconfirmed");
  }
  return result(mutated ? "opened" : "already_open");
}

export async function runDisclosureDiscovery({ goal, request }) {
  const needle = cleanLabel(goal);
  let verified = 0;
  let mutated = false;
  const result = (status, targetVerified = false) => ({ status, verified, targetVerified });
  if (!needle) return result("invalid_goal");
  if (!await confirm(request, "begin")) return result("unconfirmed");

  const direct = await verifyVisibleTarget(goal, request);
  if (direct !== "absent") {
    const targetVerified = direct === "opened" || direct === "already_open";
    // A visible preflight confirms one target, not its already-open ancestors.
    verified = targetVerified ? 1 : 0;
    return result(direct, targetVerified);
  }

  const evidence = new Set(meaningfulWords(needle));
  const priorIds = new Set();
  for (let stage = 1; stage <= maxStages; stage++) {
    // At most two intermediate controls; the last observation is exact-only.
    const { status, id, target } = await verifyStage(needle, request, {
      discovery: true, intermediate: stage < maxStages ? evidence : undefined, priorIds,
    });
    if (status !== "opened" && status !== "already_open") return result(status);
    verified++;
    mutated ||= status === "opened";
    if (target) return result(mutated ? "opened" : "already_open", true);
    if (!await confirm(request, "advance", id)) return result("unconfirmed");
  }
  return result("not_found");
}
