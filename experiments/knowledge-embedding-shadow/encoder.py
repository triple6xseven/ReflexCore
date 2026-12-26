"""Pinned, local-only multilingual E5 embedding encoder for a bounded benchmark.

Only the two specified data files are read. The caller supplies raw texts:
encode() adds the model's English query/passage prefixes even for other
languages. No hub client, downloads, remote model code, GPU or persistence.
"""
from __future__ import annotations

import hashlib
import itertools
import os
from pathlib import Path
import stat
import time
from typing import Iterable

REVISION = "614241f622f53c4eeff9890bdc4f31cfecc418b3"
MODEL_NAME = "model_qint8_avx512_vnni.onnx"
MODEL_SIZE = 118_346_824
MODEL_SHA256 = "dd476dd0c2514e9b9be83aeb3853fac0763e0bdf4a71645407587d77c48a2d88"
TOKENIZER_NAME = "tokenizer.json"
TOKENIZER_SIZE = 17_082_730
TOKENIZER_SHA256 = "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39"
DIMENSIONS = 384
MAX_TOKENS = 512
# This quantized graph can vary with neighbouring/padded texts because its
# activation quantization is dynamic. One text per invocation fixes the
# embedding context (a bounded batch of one), independent of caller order.
BATCH_SIZE = 1
MAX_TEXTS = 4096
MAX_TEXT_BYTES = 65_536


def _read_pinned(directory: Path, name: str, size: int, sha256: str) -> bytes:
    """Open one regular local file, verify exact bytes, use those bytes."""
    path = directory / name
    # Reject redirected/special files before reading. O_NOFOLLOW protects
    # the final component where supported; compare the opened file identity.
    pre = path.lstat()
    if not stat.S_ISREG(pre.st_mode) or pre.st_size != size:
        raise ValueError(f"{name}: expected regular pinned file of {size} bytes")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    fd = os.open(path, flags)
    with os.fdopen(fd, "rb") as stream:
        opened = os.fstat(stream.fileno())
        if (
            not stat.S_ISREG(opened.st_mode)
            or opened.st_size != size
            or (pre.st_dev, pre.st_ino) != (opened.st_dev, opened.st_ino)
        ):
            raise ValueError(f"{name}: file identity changed")
        data = stream.read(size + 1)
    if len(data) != size or hashlib.sha256(data).hexdigest() != sha256:
        raise ValueError(f"{name}: pinned SHA-256 or size mismatch")
    return data


def mean_pool_normalize(hidden, attention_mask):
    """E5 masked average pooling and L2 normalization on finite tensors."""
    import numpy as np

    if not isinstance(hidden, np.ndarray) or not np.issubdtype(hidden.dtype, np.floating):
        raise ValueError("expected floating ONNX token embeddings")
    if hidden.ndim != 3 or hidden.shape[2] != DIMENSIONS:
        raise ValueError(f"expected token embeddings with shape (N,T,{DIMENSIONS})")
    if hidden.shape[0] < 1 or not 1 <= hidden.shape[1] <= MAX_TOKENS:
        raise ValueError("invalid bounded embedding batch/sequence shape")
    mask = np.asarray(attention_mask)
    if mask.shape != hidden.shape[:2] or not np.all((mask == 0) | (mask == 1)):
        raise ValueError("attention mask must be binary and match token axes")
    if not np.isfinite(hidden).all():
        raise ValueError("nonfinite token embeddings")
    counts = mask.sum(axis=1, dtype=np.int64)
    if np.any(counts < 1) or np.any(counts > MAX_TOKENS):
        raise ValueError("each sequence must contain attended tokens")
    masked = np.where(mask[..., None] != 0, hidden.astype(np.float32, copy=False), 0.0)
    pooled = masked.sum(axis=1, dtype=np.float32) / counts[:, None].astype(np.float32)
    # Element-wise norm calculation (no multithreaded BLAS is required).
    squares = pooled.astype(np.float64) ** 2
    norms = np.sqrt(squares.sum(axis=1))
    if not np.isfinite(norms).all() or np.any(norms <= 0):
        raise ValueError("invalid zero/nonfinite pooled embedding")
    result = np.ascontiguousarray(pooled / norms[:, None], dtype=np.float32)
    check_norm = np.sqrt((result.astype(np.float64) ** 2).sum(axis=1))
    if (
        result.shape != (hidden.shape[0], DIMENSIONS)
        or not np.isfinite(result).all()
        or not np.allclose(check_norm, 1.0, atol=2e-6, rtol=0.0)
    ):
        raise ValueError("embedding normalization failed")
    return result


class Encoder:
    """Use one pinned ONNX CPU session and one local tokenizer.

    encode(texts, kind) returns an (N,384) contiguous ndarray (float32).
    After a successful call, last_truncated and last_token_counts hold one
    entry per input, in the same order. last_encode_seconds measures the
    complete tokenization/inference/pooling call. Invalid calls clear these
    observations instead of returning stale metadata.
    """

    revision = REVISION
    model_sha256 = MODEL_SHA256
    tokenizer_sha256 = TOKENIZER_SHA256
    dimensions = DIMENSIONS
    max_tokens = MAX_TOKENS
    batch_size = BATCH_SIZE

    def __init__(self, directory: str | os.PathLike[str]):
        clock = time.perf_counter()
        directory = Path(directory)
        if directory.is_symlink() or not directory.is_dir():
            raise ValueError("expected a local regular model directory")
        # These settings are established before loading the native tokenizer.
        # ONNX Runtime independently enforces the CPU session thread count.
        os.environ["TOKENIZERS_PARALLELISM"] = "false"
        os.environ["RAYON_NUM_THREADS"] = "1"
        import numpy as np
        import onnxruntime as ort
        from tokenizers import Tokenizer

        self._np = np
        tokenizer_bytes = _read_pinned(directory, TOKENIZER_NAME, TOKENIZER_SIZE, TOKENIZER_SHA256)
        self._tokenizer = Tokenizer.from_str(tokenizer_bytes.decode("utf-8", errors="strict"))
        del tokenizer_bytes
        pad_id = self._tokenizer.token_to_id("<pad>")
        if pad_id is None:
            raise ValueError("pinned E5 tokenizer missing padding token")
        self._tokenizer.enable_truncation(
            max_length=MAX_TOKENS, stride=0, strategy="longest_first", direction="right"
        )
        self._tokenizer.enable_padding(
            direction="right", pad_id=pad_id, pad_type_id=0, pad_token="<pad>"
        )

        model_bytes = _read_pinned(directory, MODEL_NAME, MODEL_SIZE, MODEL_SHA256)
        options = ort.SessionOptions()
        options.intra_op_num_threads = 1
        options.inter_op_num_threads = 1
        options.execution_mode = ort.ExecutionMode.ORT_SEQUENTIAL
        options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
        options.add_session_config_entry("session.intra_op.allow_spinning", "0")
        options.add_session_config_entry("session.inter_op.allow_spinning", "0")
        if hasattr(ort, "disable_telemetry_events"):
            ort.disable_telemetry_events()
        # Pass the verified bytes, not a mutable path. No custom op library
        # or provider is registered; external-data references cannot resolve
        # against a model-directory path.
        self._session = ort.InferenceSession(
            model_bytes, sess_options=options, providers=["CPUExecutionProvider"]
        )
        del model_bytes
        if self._session.get_providers() != ["CPUExecutionProvider"]:
            raise ValueError("unexpected ONNX execution provider")
        self._inputs = {}
        for item in self._session.get_inputs():
            if item.name in self._inputs or item.type not in ("tensor(int64)", "tensor(int32)"):
                raise ValueError("unexpected ONNX input identity/type")
            if len(item.shape) != 2:
                raise ValueError("expected batch/sequence ONNX token input")
            self._inputs[item.name] = np.int64 if item.type == "tensor(int64)" else np.int32
        if set(self._inputs) not in (
            {"input_ids", "attention_mask"},
            {"input_ids", "attention_mask", "token_type_ids"},
        ):
            raise ValueError("unexpected E5 ONNX input set")
        outputs = {item.name: item for item in self._session.get_outputs()}
        output = outputs.get("last_hidden_state")
        if output is None or len(output.shape) != 3 or output.type != "tensor(float)":
            raise ValueError("expected E5 last_hidden_state token output")
        if isinstance(output.shape[2], int) and output.shape[2] != DIMENSIONS:
            raise ValueError("unexpected E5 embedding width")
        self.load_seconds = time.perf_counter() - clock
        self.last_encode_seconds: float | None = None
        self.last_truncated: list[bool] = []
        self.last_token_counts: list[int] = []

    @property
    def last_truncated_count(self) -> int:
        return sum(self.last_truncated)

    def encode(self, texts: Iterable[str], kind: str):
        clock = time.perf_counter()
        self.last_encode_seconds = None
        self.last_truncated = []
        self.last_token_counts = []
        if kind not in ("query", "passage"):
            raise ValueError("kind must be query or passage")
        if isinstance(texts, (str, bytes)):
            raise ValueError("pass an iterable of raw text strings, not a single string")
        raw = list(itertools.islice(iter(texts), MAX_TEXTS + 1))
        if len(raw) > MAX_TEXTS:
            raise ValueError("encode text count exceeds bounded request")
        prefix = kind + ": "
        for text in raw:
            if not isinstance(text, str) or not text.strip():
                raise ValueError("raw inputs must be nonempty strings")
            if len(text) > MAX_TEXT_BYTES or len(text.encode("utf-8", errors="strict")) > MAX_TEXT_BYTES:
                raise ValueError("raw input exceeds bounded UTF-8 bytes")
        np = self._np
        vectors = []
        truncated = []
        token_counts = []
        for offset in range(0, len(raw), BATCH_SIZE):
            batch_texts = [prefix + text for text in raw[offset : offset + BATCH_SIZE]]
            encodings = self._tokenizer.encode_batch(batch_texts, add_special_tokens=True)
            if len(encodings) != len(batch_texts):
                raise ValueError("unexpected tokenizer batch count")
            ids = np.asarray([item.ids for item in encodings], dtype=np.int64)
            mask = np.asarray([item.attention_mask for item in encodings], dtype=np.int64)
            if (
                ids.ndim != 2
                or ids.shape != mask.shape
                or ids.shape[0] != len(batch_texts)
                or not 1 <= ids.shape[1] <= MAX_TOKENS
                or np.any(ids < 0)
                or not np.all((mask == 0) | (mask == 1))
            ):
                raise ValueError("unexpected bounded tokenizer input shape")
            counts = mask.sum(axis=1, dtype=np.int64)
            if np.any(counts < 1) or np.any(counts > MAX_TOKENS):
                raise ValueError("unexpected attended-token count")
            feed_values = {"input_ids": ids, "attention_mask": mask}
            if "token_type_ids" in self._inputs:
                types = np.asarray([item.type_ids for item in encodings], dtype=np.int64)
                if types.shape != ids.shape or np.any(types < 0):
                    raise ValueError("unexpected token_type_ids shape/content")
                feed_values["token_type_ids"] = types
            feed = {
                name: value.astype(self._inputs[name], copy=False)
                for name, value in feed_values.items()
            }
            output = self._session.run(["last_hidden_state"], feed)
            if len(output) != 1 or output[0].shape != (*ids.shape, DIMENSIONS):
                raise ValueError("unexpected ONNX token embedding shape")
            vectors.append(mean_pool_normalize(output[0], mask))
            truncated.extend(bool(item.overflowing) for item in encodings)
            token_counts.extend(int(count) for count in counts)
        result = np.concatenate(vectors, axis=0) if vectors else np.empty((0, DIMENSIONS), np.float32)
        if (
            result.shape != (len(raw), DIMENSIONS)
            or len(truncated) != len(raw)
            or len(token_counts) != len(raw)
            or not np.isfinite(result).all()
        ):
            raise ValueError("unexpected final E5 embedding batch")
        self.last_truncated = truncated
        self.last_token_counts = token_counts
        self.last_encode_seconds = time.perf_counter() - clock
        return result
