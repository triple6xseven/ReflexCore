// Both the CI ordering and the history receipt require real UTC calendar times.
// Date.parse alone silently rolls dates such as April 31 into the next month.
export function parseAttentionTime(value) {
  if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?Z$/u.test(value)) return null;
  const time = new Date(value);
  return Number.isFinite(time.getTime()) && time.toISOString().slice(0, 19) === value.slice(0, 19) ? time : null;
}
