// Only called with the generated loopback page and its empty Chrome profile.
// The same original must survive automatic save, a separate Shelf check and
// a conversion bound to the exact Shelf item. No browser-session data in logs.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { readFile, readdir } from "node:fs/promises";
import { join } from "node:path";
import { promisify } from "node:util";

const exec = promisify(execFile);
const digest = bytes => createHash("sha256").update(bytes).digest("hex");

// Chrome may attach an ICC color profile to its opaque canvas. Always
// exercise its unmodified output. When tagged, use the same generated VP8
// payload in a second profile-free fixture for the separate conversion test.
export function uhdWebpFixtures(canvas) {
  assert.equal(canvas.toString("ascii", 0, 4), "RIFF");
  assert.equal(canvas.readUInt32LE(4), canvas.length - 8);
  assert.equal(canvas.toString("ascii", 8, 12), "WEBP");
  if (canvas.toString("ascii", 12, 16) === "VP8 ") return { plain: canvas };
  assert.equal(canvas.toString("ascii", 12, 16), "VP8X");
  assert.equal(canvas.readUInt32LE(16), 10);
  assert.equal(canvas[20], 0x20);
  assert.equal(canvas.toString("ascii", 30, 34), "ICCP");
  const count = canvas.readUInt32LE(34);
  assert.ok(count > 0 && count <= 65536);
  const pos = 38 + count + (count % 2);
  assert.equal(canvas.toString("ascii", pos, pos + 4), "VP8 ");
  const plain = Buffer.concat([canvas.subarray(0, 12), canvas.subarray(pos)]);
  plain.writeUInt32LE(plain.length - 8, 4);
  return { plain, tagged: canvas };
}

export async function verifyUhdReceipts(host, env, signal, folder, jobs, originals) {
  const invoke = async (group, operation, input, status) => {
    const request = exec(host, [group, operation], {
      cwd: folder, env, signal, windowsHide: true, timeout: 30_000, maxBuffer: 256 * 1024,
    });
    // EOF cancels a Batch conversion.
    request.child.stdin.write(JSON.stringify(input) + "\n");
    if (group !== "batch") request.child.stdin.end();
    const { stdout } = await request;
    const reply = JSON.parse(stdout);
    assert.equal(reply.status, status, operation + " failed: " + (reply.reason || reply.status));
    return reply;
  };
  const shelf = (input, status = "ok") => invoke("shelf", "inventory", input, status);
  const owner = randomBytes(32).toString("hex");
  const created = await shelf({ action: "create", owner, revision: 0, name: "UHD" });
  const id = created.collections[0].id;
  let revision = created.revision, webp, webpName, taggedPreview;
  const cases = [["png", "png"], ["jpeg", "jpg"], ["webp", "webp"]];
  if (originals.has("/review-uhd-icc.webp")) cases.unshift(["icc", "webp"]);
  assert.equal(new Set(jobs.map(j => j.id)).size, cases.length);
  assert.deepEqual((await readdir(folder)).sort(), jobs.map(j => j.name).sort());
  for (const [source, suffix] of cases) {
    const expected = originals.get(source === "icc" ? "/review-uhd-icc.webp" : "/review-uhd." + source).body;
    const matches = jobs.filter(j => j.format === suffix && j.bytes === expected.length);
    assert.equal(matches.length, 1);
    const [job] = matches;
    assert.equal(job?.channel, "automatic");
    const { name, width, height, bytes } = job;
    assert.match(name, /^rc-[0-9a-f]{16}\.(png|jpg|webp)$/u);
    const portrait = suffix === "jpg";
    assert.deepEqual([width, height], portrait ? [2160, 3840] : [3840, 2160]);
    const saved = join(folder, name);
    assert.equal(bytes, expected.length);
    assert.equal(digest(await readFile(saved)), digest(expected));
    const selection = { id: job.id, name, width, height, bytes };
    const queue = await invoke("browser", "media-thumbnail", selection, "preview");
    assert.deepEqual([queue.id, queue.source_width, queue.source_height], [job.id, width, height]);
    assert.deepEqual([queue.width, queue.height], portrait ? [36, 64] : [96, 54]);
    const added = await shelf({ action: "media", owner, revision, id, job: selection });
    revision = added.revision;
    const row = added.collections.find(c => c.id === id).items.find(file => file.path === saved);
    assert.equal(row?.bytes, bytes);
    const key = { owner, revision, id, item: row.id };
    const preview = await shelf({ action: "thumbnail", ...key }, "preview");
    assert.deepEqual([preview.source_width, preview.source_height], [width, height]);
    assert.deepEqual([preview.width, preview.height], portrait ? [90, 160] : [224, 126]);
    assert.equal(Buffer.from(preview.pbgra, "base64").length, preview.width * preview.height * 4);
    assert.equal(digest(await readFile(saved)), digest(expected));
    if (source === "icc") {
      taggedPreview = preview.pbgra;
      const refused = await invoke("batch", "webp-png", { action: "preview", source: key, folder,
        compression: "fast" }, "failed");
      assert.match(refused.reason, /ICC/u);
      assert.equal((await readdir(folder)).length, jobs.length);
      console.log("Verified Chrome ICCP WebP in queue and Shelf. Batch refused lossy profile removal.");
    }
    if (source === "webp") {
      if (taggedPreview) assert.ok(taggedPreview === preview.pbgra, "Coded-channel preview mismatch.");
      webp = key;
      webpName = name;
    }
    console.log(JSON.stringify({ kind: "verified-uhd", suffix, bytes, width, height, sha256: digest(expected),
      preview: [preview.width, preview.height], queue: [queue.width, queue.height] }));
  }
  const task = { action: "preview", source: webp, folder, compression: "fast" };
  const ready = await invoke("batch", "webp-png", task, "ready");
  const saved = await invoke("batch", "webp-png", { ...task, action: "convert", expected: ready.expected }, "verified");
  const name = webpName;
  assert.equal(saved.output, join(folder, name.replace(/\.webp$/u, ".png")));
  const png = await readFile(saved.output);
  assert.equal(digest(png), saved.sha256);
  assert.deepEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [3840, 2160]);
  assert.equal(digest(await readFile(join(folder, name))), digest(originals.get("/review-uhd.webp").body));
  assert.equal((await readdir(folder)).length, jobs.length + 1);
  console.log("Verified automatic 4K UHD originals, queue, Shelf previews and Shelf-bound WebP to PNG.");
}
