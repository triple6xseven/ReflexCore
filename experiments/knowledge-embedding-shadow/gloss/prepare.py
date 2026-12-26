#!/usr/bin/env python3
"""Blinded paired original/gloss E5 record-score preparation.

No labels, thresholds, topic collapse or evaluation decisions are read here.
Input panel is exactly [{id,scope,query}], translations exactly {id:gloss}.
The original catalogue and local batch-one encoder are pinned by SHA-256.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import stat
import time
import types
import unicodedata
import uuid

SCHEMA = "reflexcore.gloss-e5.paired.v1"
CATALOGUE_PATH = Path("/tmp/zxc-e5-run/catalogue.json")
CATALOGUE_SHA256 = "d319e139845a7b1ce739e0d6366e805e3d7b51ca1c4e77e2bd8eba5689b35415"
ENCODER_PATH = Path("/tmp/zxc-e5-encoder.py")
ENCODER_SHA256 = "b15aa86d095fff29af1332a6ba93f7f3fd71909061b6b504b3e34977eb0ed148"
MODEL_PATH = Path("/tmp/zxc-e5-model")
MODEL_REVISION = "614241f622f53c4eeff9890bdc4f31cfecc418b3"
MODEL_SHA256 = "dd476dd0c2514e9b9be83aeb3853fac0763e0bdf4a71645407587d77c48a2d88"
TOKENIZER_SHA256 = "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39"
DIM = 384
NORM_TOLERANCE = 1e-4
MAX_ROWS = 4096
MAX_FILE_BYTES = 64 * 1024 * 1024
MAX_QUERY_BYTES = 128
MAX_GLOSS_BYTES = 512
MAX_SCORE_ROWS = 1_000_000  # both views share the same exact scope
IDENTITY = re.compile(r"[A-Za-z0-9._:/-]{1,128}\Z")
SCOPES = frozenset(("bridge", "universal", "mcp"))


def need(ok, message):
    if not ok:
        raise ValueError(message)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read_bounded(path: Path) -> bytes:
    pre = path.lstat()
    need(stat.S_ISREG(pre.st_mode) and pre.st_size <= MAX_FILE_BYTES, "invalid bounded input file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    fd = os.open(path, flags)
    with os.fdopen(fd, "rb") as stream:
        opened = os.fstat(stream.fileno())
        need(
            stat.S_ISREG(opened.st_mode)
            and opened.st_size <= MAX_FILE_BYTES
            and (opened.st_dev, opened.st_ino) == (pre.st_dev, pre.st_ino),
            "input file identity changed",
        )
        data = stream.read(MAX_FILE_BYTES + 1)
    need(len(data) <= MAX_FILE_BYTES, "input exceeds byte budget")
    return data


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        need(key not in result, "duplicate JSON object key")
        result[key] = value
    return result


def invalid_constant(_):
    raise ValueError("nonfinite JSON constant")


def parse_json(data: bytes):
    return json.loads(
        data.decode("utf-8", errors="strict"),
        object_pairs_hook=unique_keys,
        parse_constant=invalid_constant,
    )


def identity(value, label):
    need(isinstance(value, str) and IDENTITY.fullmatch(value) is not None, f"invalid {label}")
    return value


def text(value, label, max_bytes):
    need(isinstance(value, str) and bool(value.strip()), f"invalid {label}")
    need(len(value) <= max_bytes and len(value.encode("utf-8")) <= max_bytes, f"{label} exceeds byte budget")
    need(not any(unicodedata.category(char) == "Cc" for char in value), f"control character in {label}")
    return value


def finite_number(value, label):
    # Match the existing evaluator's number conversion and zero semantics.
    need(type(value) in (float, int), f"invalid {label}: expected number")
    try:
        number = float(value)
    except (OverflowError, ValueError):
        raise ValueError(f"invalid {label}: nonfinite number") from None
    need(math.isfinite(number), f"invalid {label}: nonfinite number")
    return 0.0 if number == 0.0 else number


def vector(values):
    """Same exact normalization, tolerance and finite checks as E5 evaluator."""
    need(isinstance(values, list) and len(values) == DIM, "wrong embedding dimension")
    raw = tuple(finite_number(value, "embedding component") for value in values)
    need(all(abs(v) <= 1 + NORM_TOLERANCE for v in raw), "embedding not unit normalized")
    norm = math.sqrt(math.fsum(v * v for v in raw))
    need(norm > 0 and abs(norm - 1.0) <= NORM_TOLERANCE, "embedding not unit normalized")
    return tuple(v / norm for v in raw)


def cosine(a, b):
    # Identical element-order double-precision reduction and clamping as
    # /tmp/zxc-e5-eval.py. Both operands have passed vector().
    need(len(a) == DIM and len(b) == DIM, "wrong cosine dimensions")
    return max(-1.0, min(1.0, math.fsum(x * y for x, y in zip(a, b))))


def validate_catalogue(raw):
    need(isinstance(raw, list) and 1 <= len(raw) <= MAX_ROWS, "invalid catalogue row count")
    ids = set()
    scopes = {scope: [] for scope in SCOPES}
    for record in raw:
        need(isinstance(record, dict) and set(record) == {"scope", "topic", "id", "embedding"},
             "invalid catalogue record schema")
        record_id = identity(record["id"], "record ID")
        identity(record["topic"], "topic")
        scope = record["scope"]
        need(isinstance(scope, str) and scope in SCOPES, "invalid record scope")
        need(record_id not in ids, "duplicate catalogue record ID")
        ids.add(record_id)
        scopes[scope].append((record_id, vector(record["embedding"])))
    return {scope: tuple(sorted(rows, key=lambda row: row[0])) for scope, rows in scopes.items()}


def validate_panel(raw_panel, raw_translations, records):
    need(isinstance(raw_panel, list) and 1 <= len(raw_panel) <= MAX_ROWS, "invalid blinded panel row count")
    need(isinstance(raw_translations, dict) and len(raw_translations) <= MAX_ROWS, "invalid translation map")
    ids = set()
    panel = []
    score_rows = 0
    for row in raw_panel:
        # A labelled panel is not accepted. The only query fields are these
        # three, even if a caller accidentally supplies other evaluation data.
        need(isinstance(row, dict) and set(row) == {"id", "scope", "query"}, "invalid blinded panel row schema")
        query_id = identity(row["id"], "query ID")
        need(query_id not in ids, "duplicate query ID")
        ids.add(query_id)
        scope = row["scope"]
        need(isinstance(scope, str) and scope in SCOPES and records.get(scope), "unknown or empty query scope")
        query = text(row["query"], "original query", MAX_QUERY_BYTES)
        need(query_id in raw_translations, "missing translation")
        gloss = text(raw_translations[query_id], "English gloss", MAX_GLOSS_BYTES)
        panel.append((query_id, scope, query, gloss))
        score_rows += len(records[scope])
        need(score_rows <= MAX_SCORE_ROWS, "scoped score-row budget exceeded")
    need(set(raw_translations) == ids, "foreign or missing translation ID")
    return tuple(sorted(panel, key=lambda row: row[0]))


def load_pinned_encoder(path: Path = ENCODER_PATH):
    code = read_bounded(path)
    need(sha256(code) == ENCODER_SHA256, "pinned local encoder hash mismatch")
    # Use the verified bytes of our own encoder, not a mutable second read
    # or a hub-loading helper. This also avoids generating a bytecode file.
    module = types.ModuleType("zxc_gloss_pinned_encoder")
    module.__file__ = str(path)
    exec(compile(code, str(path), "exec"), module.__dict__)
    need(
        module.REVISION == MODEL_REVISION
        and module.MODEL_SHA256 == MODEL_SHA256
        and module.TOKENIZER_SHA256 == TOKENIZER_SHA256
        and module.DIMENSIONS == DIM
        and module.BATCH_SIZE == 1,
        "unexpected pinned encoder identity or batch size",
    )
    return module.Encoder


def encode_view(encoder, panel, column):
    clock = time.perf_counter()
    raw = encoder.encode([row[column] for row in panel], "query")
    elapsed = time.perf_counter() - clock
    values = raw.tolist() if hasattr(raw, "tolist") else raw
    need(isinstance(values, list) and len(values) == len(panel), "wrong encoder row count")
    vectors = [vector(row) for row in values]
    truncated = list(encoder.last_truncated)
    counts = list(encoder.last_token_counts)
    need(len(truncated) == len(counts) == len(panel), "wrong encoder truncation metadata")
    metadata = {}
    for row, flag, count in zip(panel, truncated, counts):
        need(type(flag) is bool and type(count) is int and 1 <= count <= 512,
             "invalid bounded encoder truncation metadata")
        need(not flag or count == 512, "truncated sequence must report the token limit")
        metadata[row[0]] = {"token_count": count, "truncated": flag}
    need(math.isfinite(elapsed) and elapsed >= 0.0, "invalid timing measurement")
    return vectors, elapsed, {"count": sum(truncated), "rows": metadata}


def prepare_rows(panel, records, encoder):
    """Generate exact-scope paired scores using a validated blinded panel."""
    original, original_time, original_meta = encode_view(encoder, panel, 2)
    gloss, gloss_time, gloss_meta = encode_view(encoder, panel, 3)
    clock = time.perf_counter()
    rows = []
    for (query_id, scope, _, _), a, b in zip(panel, original, gloss):
        # Never collapse by topic or choose a record here: both views
        # compare against every record within precisely the query scope.
        scoped = records[scope]
        rows.append({
            "id": query_id,
            "scope": scope,
            "original_scores": {record_id: cosine(a, embedding) for record_id, embedding in scoped},
            "gloss_scores": {record_id: cosine(b, embedding) for record_id, embedding in scoped},
        })
    score_time = time.perf_counter() - clock
    need(math.isfinite(score_time) and score_time >= 0.0, "invalid score timing measurement")
    return rows, {
        "original_encode_seconds": original_time,
        "gloss_encode_seconds": gloss_time,
        "score_seconds": score_time,
    }, {"original": original_meta, "gloss": gloss_meta}


def write_new(path: Path, value):
    """Publish a complete file atomically, never replacing an old result."""
    need(path.name not in ("", ".", "..") and path.parent.is_dir(), "invalid output destination")
    stage = path.with_name(f".{path.name}.{uuid.uuid4().hex}.tmp")
    # Claim the file before cleanup is armed. Windows needs it closed even
    # when serialization fails, otherwise unlink masks the original error.
    stream = stage.open("x", encoding="utf-8")
    try:
        with stream:
            json.dump(value, stream, ensure_ascii=True, separators=(",", ":"), allow_nan=False)
            stream.write("\n")
            stream.flush()
            os.fsync(stream.fileno())
        # Same-directory hardlink publishes all bytes in one operation
        # and refuses if a prior result already exists.
        os.link(stage, path, follow_symlinks=False)
    finally:
        stage.unlink()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--panel", required=True, type=Path)
    parser.add_argument("--translations", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--catalogue", type=Path, default=CATALOGUE_PATH)
    parser.add_argument("--model", type=Path, default=MODEL_PATH)
    parser.add_argument("--encoder", type=Path, default=ENCODER_PATH)
    args = parser.parse_args()
    clock = time.perf_counter()
    need(not os.path.lexists(args.output), "refuse existing output")
    catalogue_data = read_bounded(args.catalogue)
    need(sha256(catalogue_data) == CATALOGUE_SHA256, "pinned catalogue hash mismatch")
    records = validate_catalogue(parse_json(catalogue_data))
    panel_data = read_bounded(args.panel)
    translations_data = read_bounded(args.translations)
    panel = validate_panel(parse_json(panel_data), parse_json(translations_data), records)
    Encoder = load_pinned_encoder(args.encoder)
    encoder = Encoder(args.model)
    rows, timing, truncation = prepare_rows(panel, records, encoder)
    timing["encoder_load_seconds"] = finite_number(encoder.load_seconds, "encoder load time")
    need(timing["encoder_load_seconds"] >= 0.0, "invalid encoder load time")
    timing["prepare_seconds"] = time.perf_counter() - clock
    result = {
        "schema": SCHEMA,
        "catalogue_sha256": CATALOGUE_SHA256,
        "encoder_sha256": ENCODER_SHA256,
        "model_revision": MODEL_REVISION,
        "model_sha256": MODEL_SHA256,
        "tokenizer_sha256": TOKENIZER_SHA256,
        "panel_sha256": sha256(panel_data),
        "translations_sha256": sha256(translations_data),
        "dimensions": DIM,
        "batch_size": 1,
        "rows": rows,
        "timing": timing,
        "truncation": truncation,
    }
    write_new(args.output, result)


if __name__ == "__main__":
    main()
