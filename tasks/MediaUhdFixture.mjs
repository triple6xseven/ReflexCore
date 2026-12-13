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
  let revision = created.revision, webp;
  assert.equal(new Set(jobs.map(j => j.id)).size, 3);
  assert.deepEqual((await readdir(folder)).sort(), jobs.map(j => j.name).sort());
  for (const [source, suffix] of [["png", "png"], ["jpeg", "jpg"], ["webp", "webp"]]) {
    const job = jobs.find(j => j.format === suffix);
    assert.equal(job?.channel, "automatic");
    const { name, width, height, bytes } = job;
    assert.match(name, /^rc-[0-9a-f]{16}\.(png|jpg|webp)$/u);
    const portrait = suffix === "jpg";
    assert.deepEqual([width, height], portrait ? [2160, 3840] : [3840, 2160]);
    const saved = join(folder, name);
    const expected = originals.get("/review-uhd." + source).body;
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
    if (suffix === "webp") webp = key;
    console.log(JSON.stringify({ kind: "verified-uhd", suffix, bytes, width, height, sha256: digest(expected),
      preview: [preview.width, preview.height], queue: [queue.width, queue.height] }));
  }
  const task = { action: "preview", source: webp, folder, compression: "fast" };
  const ready = await invoke("batch", "webp-png", task, "ready");
  const saved = await invoke("batch", "webp-png", { ...task, action: "convert", expected: ready.expected }, "verified");
  const name = jobs.find(j => j.format === "webp").name;
  assert.equal(saved.output, join(folder, name.replace(/\.webp$/u, ".png")));
  const png = await readFile(saved.output);
  assert.equal(digest(png), saved.sha256);
  assert.deepEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [3840, 2160]);
  assert.equal(digest(await readFile(join(folder, name))), digest(originals.get("/review-uhd.webp").body));
  assert.equal((await readdir(folder)).length, 4);
  console.log("Verified automatic 4K UHD originals, queue, Shelf previews and Shelf-bound WebP to PNG.");
}
