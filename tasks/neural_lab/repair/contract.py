"""Experimental EN/RU intent contract. All data is synthetic."""
import csv
from collections import Counter
import json
from pathlib import Path
import random

HERE = Path(__file__).parent
VERSION = "reflex.intent.proposal.v2"
POLICY = (HERE / "policy.txt").read_text(encoding="utf-8").strip()
WRAPPERS = {
    "en": ["{}", "My request is this: {}", "For the test document: {}", "For this task, please note: {}"],
    "ru": ["{}", "Мой запрос такой: {}", "Для тестового документа: {}", "В этой задаче прошу учесть: {}"],
}


def corpus():
    rows = {"train": [], "validation": []}
    families = {key: set() for key in rows}
    with (HERE / "families.tsv").open(encoding="utf-8", newline="") as stream:
        for record in csv.DictReader(stream, delimiter="\t"):
            split = record["split"]
            families[split].add(record["family"])
            for language, wrappers in WRAPPERS.items():
                for wrapper in wrappers[:4 if split == "train" else 2]:
                    rows[split].append(dict(language=language, family=record["family"],
                                            text=wrapper.format(record[language]), label=record["label"]))
    assert families["train"].isdisjoint(families["validation"])
    for split, expected in [("train", 40), ("validation", 10)]:
        counts = Counter((row["language"], row["label"]) for row in rows[split])
        assert len(counts) == 6 and set(counts.values()) == {expected}
        assert len({row["text"] for row in rows[split]}) == len(rows[split])
    return rows


def balanced_epoch(rows, seed):
    rng = random.Random(seed)
    cells = {}
    for row in rows:
        cells.setdefault((row["language"], row["label"]), []).append(row)
    for cell in cells.values():
        rng.shuffle(cell)
    for group in zip(*cells.values(), strict=True):
        group = list(group)
        rng.shuffle(group)
        yield from group


def supervised(tokenizer, row, limit=256):
    messages = [{"role":"system","content":POLICY}, {"role":"user","content":row["text"]}]
    answer = json.dumps({"intent":row["label"]}, separators=(",",":"))
    prefix = tokenizer.apply_chat_template(messages, tokenize=True, add_generation_prompt=True)
    full = tokenizer.apply_chat_template(messages + [{"role":"assistant","content":answer}],
                                         tokenize=True, add_generation_prompt=False)
    if full[:len(prefix)] != prefix:
        raise ValueError("actual chat template has incompatible assistant boundary")
    tail = full[len(prefix):]
    eos = tokenizer.eos_token_id
    if tail.count(eos) != 1 or tokenizer.decode(tail[:tail.index(eos)]) != answer:
        raise ValueError("assistant tokens or termination changed")
    ids = full[:len(prefix) + tail.index(eos) + 1]
    if len(ids) > limit:
        raise ValueError("complete supervised sample exceeds context")
    return ids, [-100] * len(prefix) + ids[len(prefix):]


if __name__ == "__main__":
    print(json.dumps({key:len(rows) for key,rows in corpus().items()}))
