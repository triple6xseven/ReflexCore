import { summarizeAttentionNext } from "./github-attention-next.mjs";
import {
  diffAttentionSnapshots, projectAttentionSnapshot, validateAttentionSnapshot,
} from "./github-attention-history.mjs";

function unverified(next, reason, previous) {
  return {
    next,
    delta: {
      status: "unverified", reason, previousAsOf: previous?.asOf ?? null, asOf: null,
      newlySampled: [], noLongerSampled: [], changed: [],
    },
    snapshot: null,
  };
}

// Compose both views from the same observation. This module owns no clock,
// network, or state file; the caller must commit only the returned snapshot.
export function buildAttentionBrief(report, previous, selectedScope, { asOf = report?.asOf } = {}) {
  const next = summarizeAttentionNext(report);
  if (typeof selectedScope?.repo !== "string" || selectedScope.repo.toLowerCase() !== next.repo.toLowerCase() ||
      selectedScope.prNumber !== next.scope.prNumber || selectedScope.limit !== next.scope.limit) {
    throw new TypeError("Attention report belongs to another scope");
  }

  let baseline = null;
  let invalidBaseline = false;
  if (previous !== null) {
    try { baseline = validateAttentionSnapshot(previous, selectedScope); }
    catch { invalidBaseline = true; }
  }

  // Partial evidence can still support individual next steps, but never a
  // comparison that asserts unchanged state or advances the daily baseline.
  if (next.sourceState !== "ok") return unverified(next, "source-incomplete", baseline);
  if (invalidBaseline) return unverified(next, "invalid-baseline", null);

  let snapshot;
  try { snapshot = projectAttentionSnapshot(report, selectedScope, { asOf }); }
  catch { return unverified(next, "invalid-sample", baseline); }
  if (!snapshot) return unverified(next, "source-incomplete", baseline);

  try {
    return { next, delta: diffAttentionSnapshots(baseline, snapshot), snapshot };
  } catch {
    // Refuse to replace newer evidence or reconcile contradictory same-time snapshots.
    return unverified(next, "invalid-chronology", baseline);
  }
}
