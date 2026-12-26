"""Pinned local multilingual cross-encoder for an offline research benchmark.

Uses the official pair tokenizer and one-text-pair CPU ONNX inference. No
queries, passages, labels or scores are persisted; no hub access, model code,
remote downloads, model fitting or production integration.
"""
from __future__ import annotations

import hashlib
import math
import os
from pathlib import Path
import stat
import time

REVISION = "1427fd652930e4ba29e8149678df786c240d8825"
MODEL_NAME = "model_qint8_avx512_vnni.onnx"
MODEL_SIZE = 118_620_017
MODEL_SHA256 = "1825907d6c1a9001ff78124780bbde20a614a8c3df3b63409cf3c72c6fe5c8b4"
TOKENIZER_NAME = "tokenizer.json"
TOKENIZER_SIZE = 17_082_660
TOKENIZER_SHA256 = "62c24cdc13d4c9952d63718d6c9fa4c287974249e16b7ade6d5a85e7bbb75626"
MAX_TOKENS = 512
# The quantized model's activations may vary with adjacent/padded pairs. Never
# combine pairs or pad them to a context-dependent length in this benchmark.
BATCH_SIZE = 1
MAX_PAIRS = 4096
MAX_TEXT_BYTES = 65_536
MAX_TOTAL_BYTES = 64 * 1024 * 1024


def _read_pinned(directory: Path, name: str, size: int, sha256: str) -> bytes:
    """Use exact bytes from one regular local file, not a mutable model path."""
    path = directory / name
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


def _validated_pairs(pairs: list[tuple[str, str]]) -> list[tuple[str, str]]:
    """Validate complete request before inference; never include text in errors."""
    if not isinstance(pairs, list) or len(pairs) > MAX_PAIRS:
        raise ValueError("expected a bounded list of text pairs")
    checked = []
    total_bytes = 0
    for pair in pairs:
        if not isinstance(pair, tuple) or len(pair) != 2:
            raise ValueError("each pair must be a (query, passage) tuple")
        for raw in pair:
            if not isinstance(raw, str) or not raw.strip() or len(raw) > MAX_TEXT_BYTES:
                raise ValueError("each component must be a bounded nonempty string")
            try:
                size = len(raw.encode("utf-8", errors="strict"))
            except UnicodeError:
                raise ValueError("invalid UTF-8 pair component") from None
            if size > MAX_TEXT_BYTES:
                raise ValueError("pair component exceeds bounded UTF-8 bytes")
            total_bytes += size
            if total_bytes > MAX_TOTAL_BYTES:
                raise ValueError("request exceeds bounded total UTF-8 bytes")
        checked.append((pair[0], pair[1]))
    return checked


def _sigmoid(logit: float) -> float:
    """Convert one finite logit with stable branches; no clipping or fitting."""
    if not math.isfinite(logit):
        raise ValueError("nonfinite model logit")
    if logit >= 0.0:
        score = 1.0 / (1.0 + math.exp(-logit))
    else:
        exponent = math.exp(logit)
        score = exponent / (1.0 + exponent)
    if not math.isfinite(score) or not 0.0 <= score <= 1.0:
        raise ValueError("invalid sigmoid score")
    return score


class CrossEncoder:
    """One pinned CPU session; score(pairs) returns one sigmoid per raw pair.

    This is a ranking score, not a calibrated probability. pair tokenization
    adds the official special tokens, without E5 prefixes or custom joining.
    No truncation: more than 512 actual tokens including special tokens is a
    request error. After success, last_token_counts, last_truncated (all false)
    and last_score_seconds describe that exact request. Failure clears prior
    observations instead of returning partial scores or stale metadata.
    """

    revision = REVISION
    model_sha256 = MODEL_SHA256
    tokenizer_sha256 = TOKENIZER_SHA256
    max_tokens = MAX_TOKENS
    batch_size = BATCH_SIZE

    def __init__(self, directory: str | os.PathLike[str]):
        clock = time.perf_counter()
        directory = Path(directory)
        if directory.is_symlink() or not directory.is_dir():
            raise ValueError("expected a local regular model directory")
        # Deterministic native CPU budgets. Do not initialize a hub client or
        # trust external model code; only the two exact local data files.
        os.environ["TOKENIZERS_PARALLELISM"] = "false"
        os.environ["RAYON_NUM_THREADS"] = "1"
        import numpy as np
        import onnxruntime as ort
        from tokenizers import Tokenizer

        self._np = np
        tokenizer_bytes = _read_pinned(directory, TOKENIZER_NAME, TOKENIZER_SIZE, TOKENIZER_SHA256)
        self._tokenizer = Tokenizer.from_str(tokenizer_bytes.decode("utf-8", errors="strict"))
        del tokenizer_bytes
        self._tokenizer.no_truncation()
        self._tokenizer.no_padding()
        self._pair_special_tokens = self._tokenizer.num_special_tokens_to_add(True)
        if not 1 <= self._pair_special_tokens < MAX_TOKENS:
            raise ValueError("official tokenizer missing bounded pair special tokens")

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
        # Session consumes verified bytes directly. No external-data path,
        # custom op library, model Python code or other provider is supplied.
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
            if len(item.shape) != 2 or (isinstance(item.shape[0], int) and item.shape[0] != BATCH_SIZE):
                raise ValueError("expected batch-one/sequence ONNX token input")
            self._inputs[item.name] = np.int64 if item.type == "tensor(int64)" else np.int32
        if set(self._inputs) not in (
            {"input_ids", "attention_mask"},
            {"input_ids", "attention_mask", "token_type_ids"},
        ):
            raise ValueError("unexpected cross-encoder ONNX input set")
        outputs = self._session.get_outputs()
        if len(outputs) != 1:
            raise ValueError("expected exactly one cross-encoder logits output")
        output = outputs[0]
        if output.name != "logits" or output.type != "tensor(float)" or len(output.shape) != 2:
            raise ValueError("expected rank-two float cross-encoder logits")
        if ((isinstance(output.shape[0], int) and output.shape[0] != BATCH_SIZE)
            or (isinstance(output.shape[1], int) and output.shape[1] != 1)):
            raise ValueError("expected single-logit batch-one output")
        self.load_seconds = time.perf_counter() - clock
        self.last_score_seconds: float | None = None
        self.last_token_counts: list[int] = []
        self.last_truncated: list[bool] = []

    @property
    def last_truncated_count(self) -> int:
        return sum(self.last_truncated)

    def _encode_pair(self, query: str, passage: str, index: int):
        """Return exact unpadded one-pair token feed; never shorten a pair."""
        # With truncation disabled, the actual sequence length is observed,
        # including the pinned tokenizer's own pair-special-token pattern.
        encoding = self._tokenizer.encode(query, pair=passage, add_special_tokens=True)
        token_count = len(encoding.ids)
        if encoding.overflowing or token_count > MAX_TOKENS:
            raise ValueError(f"pair {index}: exceeds {MAX_TOKENS} tokens or tokenizer truncated")
        if token_count < self._pair_special_tokens + 2:
            raise ValueError(f"pair {index}: expected tokens from both components")
        np = self._np
        ids = np.asarray([encoding.ids], dtype=np.int64)
        mask = np.asarray([encoding.attention_mask], dtype=np.int64)
        special = np.asarray([encoding.special_tokens_mask], dtype=np.int64)
        sequences = encoding.sequence_ids
        if (
            ids.shape != (BATCH_SIZE, token_count)
            or mask.shape != ids.shape or special.shape != ids.shape
            or np.any(ids < 0) or not np.all(mask == 1)
            or not np.all((special == 0) | (special == 1))
            or int(special.sum()) != self._pair_special_tokens
            or len(sequences) != token_count or 0 not in sequences or 1 not in sequences
        ):
            raise ValueError("unexpected unpadded pair token identity/shape")
        feed_values = {"input_ids": ids, "attention_mask": mask}
        if "token_type_ids" in self._inputs:
            types = np.asarray([encoding.type_ids], dtype=np.int64)
            if types.shape != ids.shape or not np.all((types == 0) | (types == 1)):
                raise ValueError("unexpected pair token_type_ids")
            feed_values["token_type_ids"] = types
        feed = {}
        for name, value in feed_values.items():
            dtype = self._inputs[name]
            if np.any(value > np.iinfo(dtype).max):
                raise ValueError("token value outside ONNX input integer range")
            feed[name] = value.astype(dtype, copy=False)
        return feed, token_count

    def score(self, pairs: list[tuple[str, str]]) -> list[float]:
        clock = time.perf_counter()
        self.last_score_seconds = None
        self.last_token_counts = []
        self.last_truncated = []
        checked = _validated_pairs(pairs)
        scores = []
        token_counts = []
        np = self._np
        for index, (query, passage) in enumerate(checked):
            feed, token_count = self._encode_pair(query, passage, index)
            output = self._session.run(["logits"], feed)
            if len(output) != 1 or not isinstance(output[0], np.ndarray):
                raise ValueError("unexpected ONNX logits output identity")
            logits = output[0]
            if logits.shape != (BATCH_SIZE, 1) or logits.dtype != np.float32 or not np.isfinite(logits).all():
                raise ValueError("unexpected ONNX finite scalar logits shape/type")
            scores.append(_sigmoid(float(logits[0, 0])))
            token_counts.append(token_count)
        if len(scores) != len(checked) or len(token_counts) != len(checked):
            raise ValueError("incomplete cross-encoder score result")
        elapsed = time.perf_counter() - clock
        if not math.isfinite(elapsed) or elapsed < 0.0:
            raise ValueError("invalid cross-encoder timing")
        # Publish observations only after the whole request succeeded.
        self.last_score_seconds = elapsed
        self.last_token_counts = token_counts
        self.last_truncated = [False] * len(checked)
        return scores
