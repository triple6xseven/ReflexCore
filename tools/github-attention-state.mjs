import { constants } from "node:fs";
import { link, lstat, open, realpath, rename, unlink } from "node:fs/promises";
import { basename, dirname, join, resolve } from "node:path";
import { createHash, randomUUID } from "node:crypto";

export const MAX_ATTENTION_STATE_BYTES = 128 * 1024;
const fingerprint = stat => [stat.dev, stat.ino, stat.mode, stat.size, stat.mtimeNs, stat.ctimeNs].join(":");
const identity = stat => stat.dev + ":" + stat.ino;
const windows = process.platform === "win32";
const pathKey = path => windows ? path.toLowerCase() : path;

function verifyWindowsPath(path, name) {
  if (!windows) return;
  const device = /^(?:con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³]|conin\$|conout\$)$/iu;
  if (path.startsWith("\\\\.\\") || path.startsWith("\\\\?\\") ||
      /[<>:"/\\|?*\u0000-\u001f]|[. ]$/u.test(name) || device.test(name.split(".")[0].trimEnd())) {
    throw new Error("Unsupported Windows state path.");
  }
}
const posixFlags = windows ? 0 : (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0);
const receipts = new WeakMap();

async function existingFile(path) {
  let stat;
  try {
    stat = await lstat(path, { bigint: true });
  } catch (error) {
    if (error?.code === "ENOENT") return null;
    throw error;
  }
  if (!stat.isFile() || stat.size > BigInt(MAX_ATTENTION_STATE_BYTES)) {
    throw new Error("State must be a regular file no larger than 128 KiB.");
  }

  const file = await open(path, constants.O_RDONLY | posixFlags);
  try {
    const identity = fingerprint(stat);
    const held = await file.stat({ bigint: true });
    if (!held.isFile() || fingerprint(held) !== identity) throw new Error("State changed during read.");
    const buffer = Buffer.alloc(MAX_ATTENTION_STATE_BYTES + 1);
    let used = 0;
    while (used < buffer.length) {
      const { bytesRead } = await file.read(buffer, used, buffer.length - used, used);
      if (bytesRead === 0) break;
      used += bytesRead;
    }
    const now = await lstat(path, { bigint: true });
    if (used > MAX_ATTENTION_STATE_BYTES || now.isSymbolicLink() ||
        fingerprint(now) !== identity || fingerprint(await file.stat({ bigint: true })) !== identity) {
      throw new Error("State changed during read.");
    }
    return { identity, bytes: buffer.subarray(0, used) };
  } finally {
    await file.close();
  }
}

async function currentDirectory(path) {
  const stat = await lstat(path, { bigint: true });
  if (!stat.isDirectory()) throw new Error("State directory changed.");
  return identity(stat);
}

// The file argument is explicit. No history is probed, created or updated
// by the default command. A null snapshot means the file did not exist.
export async function loadAttentionState(file) {
  if (typeof file !== "string" || !file || file.length > 4096 || file.includes("\0")) {
    throw new Error("Invalid state path.");
  }
  const requested = resolve(file);
  const name = basename(requested);
  verifyWindowsPath(requested, name);
  const directory = dirname(requested);
  const parent = await realpath(directory);
  if (pathKey(parent) !== pathKey(directory)) throw new Error("Use a real state directory, not a symlink or junction.");
  const parentId = await currentDirectory(parent);
  const path = join(parent, name);
  const prior = await existingFile(path);
  const snapshot = prior ? JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(prior.bytes)) : null;
  if (prior && (!snapshot || typeof snapshot !== "object" || Array.isArray(snapshot))) {
    throw new Error("Invalid state snapshot.");
  }
  const loaded = Object.freeze({ snapshot });
  receipts.set(loaded, { path, parent, parentId, prior });
  return loaded;
}

async function owned(path, expected) {
  const stat = await lstat(path, { bigint: true });
  if (!stat.isFile() || identity(stat) !== expected) throw new Error("State write lease changed.");
}

export async function saveAttentionState(loaded, snapshot) {
  const receipt = receipts.get(loaded);
  if (!receipt || !snapshot || typeof snapshot !== "object" || Array.isArray(snapshot)) {
    throw new Error("Missing state receipt.");
  }
  const { path, parent, parentId, prior } = receipt;
  const bytes = Buffer.from(JSON.stringify(snapshot) + "\n", "utf-8");
  if (bytes.length > MAX_ATTENTION_STATE_BYTES) throw new Error("State exceeds 128 KiB.");

  const checkDirectory = async () => {
    if (await currentDirectory(parent) !== parentId) throw new Error("State directory changed.");
  };
  await checkDirectory();
  const destinationKey = createHash("sha256").update(basename(path).normalize("NFC").toLowerCase()).digest("hex");
  const lockPath = join(parent, ".reflexcore-attention-" + destinationKey + ".lock");
  // Exclusive lock serializes cooperating CLI processes across the re-read and
  // publication. Never break an existing lock or unlink another writer's lock.
  const lock = await open(lockPath, "wx", 0o600);
  let lockId, tempId;
  const temp = join(parent, ".reflexcore-attention-" + randomUUID() + ".tmp");
  const removeOwned = async (file, id) => {
    if (id === undefined) return;
    try {
      await checkDirectory();
      await owned(file, id);
      await unlink(file);
    } catch { /* No cleanup outside the directory or for another writer's file. */ }
  };
  try {
    lockId = identity(await lock.stat({ bigint: true }));
    const current = await existingFile(path);
    if ((prior === null) !== (current === null) ||
        (prior && (current.identity !== prior.identity || !current.bytes.equals(prior.bytes)))) {
      throw new Error("State changed since it was read.");
    }
    const handle = await open(temp, "wx", 0o600);
    try {
      tempId = identity(await handle.stat({ bigint: true }));
      await handle.writeFile(bytes);
      await handle.sync();
    } finally {
      await handle.close();
    }

    await checkDirectory();
    await owned(lockPath, lockId);
    await owned(temp, tempId);
    // Recheck even though cooperating writers are serialized. A manual editor
    // may not take the lock; a hostile same-directory writer is not sandboxed.
    const rechecked = await existingFile(path);
    if ((prior === null) !== (rechecked === null) ||
        (prior && (rechecked.identity !== prior.identity || !rechecked.bytes.equals(prior.bytes)))) {
      throw new Error("State changed since it was read.");
    }
    if (prior) {
      await rename(temp, path);
      tempId = undefined;
    } else {
      // First publication must never clobber a separately created file.
      await link(temp, path);
    }
    receipts.delete(loaded);
  } finally {
    try {
      await removeOwned(temp, tempId);
      await lock.close();
    } finally {
      await removeOwned(lockPath, lockId);
    }
  }
}
