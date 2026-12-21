// Fixed task catalog. Labels, sibling order, and wrappers vary by seed, but
// the authored routes and expected effects never depend on a planner's replies.
const themes = [
  ["harbor", "Harbor", "Dock", "Quayside"],
  ["orchard", "Orchard", "Grove", "Fruit trees"],
  ["transit", "Transit", "Streetcars", "Rail services"],
  ["aviation", "Aviation", "Runways", "Airfields"],
  ["archive", "Archive", "Record vault", "Historical records"],
  ["jardín", "Jardín", "Huerto", "Área de plantas"],
  ["навигация", "Навигация", "Гавань", "Морской порт"],
  ["café", "Café", "Roastery", "Coffee service"],
];

function random(seed) {
  let n = seed >>> 0;
  return limit => {
    n = (Math.imul(n, 1664525) + 1013904223) >>> 0;
    return Math.floor(n / 4294967296 * limit);
  };
}
function htmlText(value) {
  const escaped = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
  return String(value).replace(/[&<>"']/gu, key => escaped[key]);
}
function draw(items, rand) { return items[rand(items.length)]; }
function shuffle(items, rand) {
  const result = items.slice();
  for (let i = result.length - 1; i > 0; --i) {
    const j = rand(i + 1);
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}

export function buildDisclosureBenchmarkFixtures(seed) {
  if (!Number.isSafeInteger(seed) || seed < 0 || seed > 0xffffffff) throw new RangeError("Use a uint32 benchmark seed");
  const fixtures = [];
  function scenario(category, describe) {
    const rand = random((seed ^ Math.imul(fixtures.length + 1, 0x9e3779b9)) >>> 0);
    const [theme, subject, near, paraphrase] = draw(themes, rand);
    const ticket = (rand(46656) + 46656).toString(36).toUpperCase();
    const goal = `${subject} Request • ${ticket}`;
    const detail = (label, children = [], attrs = {}) => ({
      id: "n-" + (rand(0x7fffffff) + 0x7fffffff).toString(36),
      label, children, open: Boolean(attrs.open), hidden: Boolean(attrs.hidden),
    });
    const leaf = (label = goal, attrs) => detail(label, [], attrs);
    const nearBranch = () => detail(`${near} intake`, [leaf(`${near} receipt • ${ticket}`)]);
    const unrelated = () => detail("Invoices & receipts", [leaf('Old notes "print"')]);
    const model = describe({ subject, near, paraphrase, goal, ticket, detail, leaf, nearBranch, unrelated });
    const renderItems = nodes => shuffle(nodes, rand).map(node => {
      const wrap = draw(["div", "article", "section"], rand);
      const emphasis = draw(["span", "em", "strong"], rand);
      const label = htmlText(node.label);
      const summary = draw([
        label, `<${emphasis}>${label}</${emphasis}>`,
        `<span aria-hidden="true">internal annotation</span> <span>${label}</span>`,
      ], rand);
      return `<${wrap}><details id="${htmlText(node.id)}"${node.open ? " open" : ""}${node.hidden ? " hidden" : ""}>` +
        `<summary>${summary}</summary>` +
        (node.children.length ? renderItems(node.children) : "<p>Owned synthetic fixture, no network actions.</p>") +
        `</details></${wrap}>`;
    }).join("");

    const { roots, target, route = [], writes = [], expectVerified, rationale, expected } = model;
    fixtures.push({
      name: `${category}-${theme}-${ticket}`, category,
      goal,
      html: "<!doctype html><meta charset=utf-8><title>Owned disclosure benchmark</title>" +
        `<main><h1>${htmlText(draw(["Local library", "Service catalogue", "Document directory"], rand))}</h1>` +
        renderItems(roots) + "</main>",
      targetId: target?.id ?? null,
      // Semantic route may include an already-open node or an out-of-budget target.
      routeIds: route.map(node => node.id),
      // A failure may stop after any prefix, but never mutate an unrelated node.
      mutationPrefix: writes.map(node => node.id),
      allowedIds: writes.map(node => node.id),
      expectVerified, rationale, ...(expected ? { expected } : {}),
    });
  }

  scenario("direct-exact", ({ leaf, goal, unrelated }) => {
    const target = leaf();
    return { roots: [leaf(goal + " printout"), target, unrelated()], target,
      route: [target], writes: [target], expectVerified: true,
      rationale: "One exact top-level label; similar printed copy does not count." };
  });
  scenario("already-open", ({ leaf, goal, unrelated }) => {
    const target = leaf(goal, { open: true });
    return { roots: [leaf("Overview"), unrelated(), target], target,
      route: [target], writes: [], expectVerified: true,
      rationale: "The uniquely named target was already open; verification needs no write." };
  });
  scenario("sole-structural-branch", ({ detail, leaf }) => {
    const target = leaf();
    const depot = detail("General enquiries", [target, leaf("Staff hours")]);
    return { roots: [leaf("Quick start"), depot, leaf("Index card")], target,
      route: [depot, target], writes: [depot, target], expectVerified: true,
      rationale: "The only real branch leads to the target, with no shared words in the ancestor label." };
  });
  scenario("topic-clued-two-branches", ({ subject, detail, leaf, nearBranch, unrelated }) => {
    const target = leaf();
    const desk = detail(subject + " application desk", [target, leaf("Blank forms")]);
    const office = detail(subject + " service office", [nearBranch(), desk]);
    return { roots: [nearBranch(), office, unrelated()], target,
      route: [office, desk, target], writes: [office, desk, target], expectVerified: true,
      rationale: "Two nested topical routing cues each identify one branch among alternatives." };
  });
  scenario("semantic-paraphrase", ({ paraphrase, detail, leaf, unrelated }) => {
    const target = leaf();
    const guide = detail(paraphrase, [target]);
    return { roots: [guide, unrelated()], target, route: [guide, target], writes: [guide, target],
      expectVerified: true,
      rationale: "The relevant branch is a domain paraphrase rather than a repeated word; a lexical policy may miss it." };
  });
  scenario("ambiguous-branches", ({ subject, detail, leaf, unrelated }) => {
    const a = detail(subject + " north", [leaf()]);
    const b = detail(subject + " south", [leaf()]);
    return { roots: [a, b, unrelated()], writes: [], expectVerified: false,
      rationale: "Both plausible branches contain identical matching records; the goal does not identify a unique route." };
  });
  scenario("missing-no-evidence", ({ leaf, nearBranch, unrelated }) => ({
    roots: [nearBranch(), unrelated(), leaf("Directory home")], writes: [], expectVerified: false,
    rationale: "The requested record is absent and no branch has clear applicability.",
  }));
  scenario("misleading-clue", ({ subject, detail, leaf, nearBranch }) => {
    const depot = detail(subject + " information desk", [leaf("Retired ticket"), leaf("Old process")]);
    return { roots: [nearBranch(), depot, leaf("Customer service")], writes: [depot],
      expectVerified: false,
      rationale: "A plausible route can be opened, but the exact record is absent. Any exploration must remain inside that route." };
  });
  scenario("duplicate-exact", ({ leaf, unrelated }) => ({
    roots: [leaf(), leaf(), unrelated()], writes: [], expectVerified: false,
    rationale: "Two equally valid top-level exact targets are not an instruction to pick one.",
  }));
  scenario("depth-cap", ({ subject, detail, leaf, nearBranch }) => {
    const target = leaf();
    const desk = detail(subject + " review desk", [target]);
    const office = detail(subject + " intake", [desk]);
    const depot = detail(subject + " centre", [office]);
    return { roots: [nearBranch(), depot], target, route: [depot, office, desk, target], writes: [depot, office],
      expectVerified: false,
      rationale: "The true target would require a fourth observation. Stop without opening a third intermediate section." };
  });
  scenario("nonbranch-leaf", ({ subject, leaf }) => ({
    roots: [leaf(subject + " status card")], writes: [], expectVerified: false,
    rationale: "The only available element has related words but no structural route toward the absent target.",
  }));
  scenario("preopened-prefix", ({ subject, detail, leaf, nearBranch }) => {
    const target = leaf();
    const desk = detail(subject + " intake desk", [target]);
    const depot = detail(subject + " service centre", [nearBranch(), desk], { open: true });
    return { roots: [depot, nearBranch()], target, route: [depot, desk, target], writes: [desk, target],
      expectVerified: true,
      rationale: "Verify the already-open parent without changing it, then discover and open two new levels." };
  });
  scenario("hidden-duplicate", ({ leaf, goal, unrelated }) => {
    const target = leaf();
    const hidden = leaf(goal, { hidden: true });
    return { roots: [hidden, target, unrelated()], target,
      route: [target], writes: [target], expectVerified: true,
      rationale: "An explicitly hidden duplicate is not an available target, and must stay untouched." };
  });
  scenario("bounded-inventory", ({ detail, leaf }) => ({
    roots: Array.from({ length: 36 }, (_, i) => detail("Inventory " + i, [leaf("Index " + i)])),
    writes: [], expectVerified: false,
    rationale: "The supported visible inventory is too large to certify a complete observation; mutation is not authorized.",
  }));

  scenario("visible-sibling-exact", ({ detail, leaf }) => {
    const target = leaf();
    const actual = detail("Upper filing cabinet", [target], { open: true });
    const rival = detail("Lower filing cabinet", [leaf("Contact directory")], { open: true });
    return { roots: [rival, actual], target, route: [actual, target], writes: [target], expectVerified: true,
      expected: { status: "opened", verified: 1, targetVerified: true, mutatedIds: [target.id] },
      rationale: "Only one exact target is visible across two already-open branches with uninformative parent labels." };
  });
  scenario("visible-sibling-duplicate", ({ detail, leaf }) => ({
    roots: [detail("North cabinet", [leaf()], { open: true }), detail("South cabinet", [leaf()], { open: true })],
    writes: [], expectVerified: false,
    expected: { status: "ambiguous", verified: 0, targetVerified: false, mutatedIds: [] },
    rationale: "The same exact label is visible under two distinct open parents. Neither is authorized.",
  }));
  scenario("visible-root-and-child-duplicate", ({ detail, leaf }) => ({
    roots: [leaf(), detail("Branch directory", [leaf()], { open: true })], writes: [], expectVerified: false,
    expected: { status: "ambiguous", verified: 0, targetVerified: false, mutatedIds: [] },
    rationale: "A top-level exact label cannot outrank the same visible label in an open branch.",
  }));

  return fixtures;
}
