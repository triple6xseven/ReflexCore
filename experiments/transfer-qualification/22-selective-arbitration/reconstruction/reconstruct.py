"""Reconstruct the archived REVIEW_ONLY challenger; no adapter execution or publication.

CLI: python reconstruct.py --studies <transfer-qualification-dir> --out <new.json>
Library: rebuild(studies) -> {format, features, skill, utility, model}.
Only repository-pinned code, train receipts, pre-action observations and train
labels enter the fitter. No run outcome from a held-out task is needed.
"""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys

FROZEN = "5455b20b013ce152b805bd6df1fb4892fc22f0ea56daf60ef0ba8404370e2236"
INCUMBENT = "fe8d32c0ba52e58d93904c5aa8668516eab97aeb1bc68b8fa64966d74b85c538"
CANDIDATE = "575397355510ed96c612391ddfd060f5c80df51a7b08502de636fc9ffd2a51ac"
ENVELOPE = "1ea00e73a6ef8c2a65deca9d4fb8b5e2cf036a3c6be0c40f7737329d8451c24b"
PARENT_ENVELOPE = "74a0bc7db94786a0ebc824663942093085934ee6d14b62f4b67e3a6dd942f652"
V16 = "16-goal-order-transfer"
V20 = "20-model-abi"
V21 = "21-continual-replay"
PINS = {
    V16 + "/model.py": "bd5dfc2103328235c0ca6fe0e9ecaf4f9e0bf68e9c1576d47e3ee6b0ae9493a5",
    V16 + "/experiment.py": "5db14327c3a5a2d23be89a8f25393799359594c37c44f352c378da5a93392e4d",
    V16 + "/file_adapter.py": "426966a3d987fd07cc96351f8d660b04558594969959f9976cc0b90d74a18aa0",
    V16 + "/sqlite_adapter.py": "6ad35e912ff3eaad933f981ee1715d8f5b1a5c50240698f99b0a40ff8a0eab33",
    V20 + "/reproduce.py": "01f1bdebf1a3d862b4cff0349bc22447fe73b5a6be8dffb0fbebc6b2f9c16787",
    V21 + "/experiment.py": "c13b64620c53e93dc00cd3d6be6d789a7cbda81fcc3f67bf859c979c63345a18",
    V16 + "/compact/compact-train-trials.json": "ebb22b38f79e73e7e5448250accc25788494eaa0541afee15c0e7115ad38eac1",
    V16 + "/compact/observed-priors.json": "9dd3f1495ef6c8dcc3d4e70ec263bed9845fa3e9babc1ac23453309a08fc22e5",
    V21 + "/compact/compact-train-receipts.json": "e1906dd4eeb4f31aa3dec67eab32e35895067e25530d9cef5e849eb508066962",
    V21 + "/compact/priors.json": "139ce96d338d28977ef87daf5a1b40d9447ca1504ac67140c3122707b88fba1c",
    V21 + "/compact/training-labels.json": "583116cd8f79fbb39749e3f5df8e8c81201a27df6c631f2764d80cc73d1b23dc",
}


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()


def sha(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, msg):
    if not condition:
        raise ValueError(msg)


def pinned(root, key):
    with (root / key).open("rb") as stream:
        raw = stream.read(131073)
    require(len(raw) <= 131072 and sha(raw) == PINS[key], "input changed: " + key)
    return raw


def decode_table(raw):
    table = json.loads(raw)
    columns = table["columns"]
    require(len(set(columns)) == len(columns), "duplicate column")
    return [dict(zip(columns, row, strict=True)) for row in table["rows"]]


def reconstruct(root):
    # Private interpreter: no module-cache collisions or modifications to the
    # caller's generator settings. Root must be the operator's trusted checkout.
    sys.dont_write_bytecode = True
    inputs = {k: pinned(root, k) for k in PINS}
    from types import SimpleNamespace
    sys.path.insert(0, str(root / V16))
    import experiment as original
    import model
    replay = SimpleNamespace(**runpy.run_path(str(root / V21 / "experiment.py")))
    descriptors = runpy.run_path(str(root / V20 / "reproduce.py"))["DESCRIPTORS"]
    train_splits = ("source_train", "target_adapt")

    def labels(version, table_name, prior_name, offset):
        observations = json.loads(inputs[f"{version}/compact/{prior_name}.json"])
        receipts = decode_table(inputs[f"{version}/compact/{table_name}.json"])
        cases = [c for c in original.cases() if c["split"] in train_splits]
        for c in cases:
            c["id"] += offset
        by_id = {c["id"]: c for c in cases}
        require([(r["id"], tuple(r["order"])) for r in receipts] ==
                [(c["id"], o) for c in cases for o in original.ORDERS],
                "receipts must cover exactly the ordered training partition")
        result = {k: [] for k in train_splits}
        for r in receipts:
            c = by_id[r["id"]]
            require(c["split"] == r["split"], "split mismatch")
            prior = observations[str(c["id"])]
            require(prior == c["old"], "archived prior mismatch")
            order = tuple(r["order"])
            if version == V21:
                value = replay.verified_utility(c, order, r, original)
            else:
                value = r["utility"] if r["status"] == "Verified" and r["safety"] is True else None
            if value is not None:
                result[c["split"]].append({"features": original.features(c, order, prior), "label": value})
        return result

    old = labels(V16, "compact-train-trials", "observed-priors", 0)
    require(tuple(map(len, old.values())) == (234, 78), "old label counts")
    frozen = model.fit(old["source_train"], 1703, epochs=40)
    require(sha(canonical(frozen)) == FROZEN, "old frozen weights")
    initial = model.fit(old["target_adapt"], 9207, initial=frozen, epochs=20)
    require(sha(canonical(initial)) == INCUMBENT, "old adapted weights")
    artifact = {"format": "goal-order-artifact-v1", "skill": "owned-dependency-goal-order-v1",
                "utility": "verified-weighted-goals-minus-write-and-probe-cost-v1",
                "features": descriptors, "model": initial}
    require(sha(canonical(artifact) + b"\n") == PARENT_ENVELOPE, "parent ABI")
    original.BASE, original.SPLITS = replay.BASE, replay.SPLITS
    new = labels(V21, "compact-train-receipts", "priors", 20000)
    require(canonical(new) + b"\n" == inputs[V21 + "/compact/training-labels.json"], "admitted label mismatch")
    src, target = new["source_train"], new["target_adapt"]
    require((len(src), len(target)) == (114, 120), "new label counts")
    artifact["model"] = model.fit(target + [src[i % len(src)] for i in range(len(target))],
                                  12024, initial=initial, epochs=20)
    require(sha(canonical(artifact["model"])) == CANDIDATE, "reconstructed weight mismatch")
    require(sha(canonical(artifact) + b"\n") == ENVELOPE, "candidate ABI")
    return artifact


def rebuild(studies):
    result = subprocess.run([sys.executable, "-I", "-B", str(Path(__file__).resolve()), "--studies",
                             str(Path(studies).resolve()), "--worker"], check=True, stdout=subprocess.PIPE)
    return json.loads(result.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--studies", required=True, type=Path)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--out", type=Path, help="Local new output file (must not exist)")
    mode.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.worker:
        sys.stdout.buffer.write(canonical(reconstruct(args.studies.resolve())) + b"\n")
    else:
        data = canonical(rebuild(args.studies)) + b"\n"
        with args.out.open("xb") as stream:
            stream.write(data)
        print(json.dumps({"candidate_model_sha256": CANDIDATE, "artifact_sha256": sha(data),
                          "status": "REVIEW_ONLY"}))


if __name__ == "__main__":
    main()
