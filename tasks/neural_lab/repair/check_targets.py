"""Verify all supervised boundaries using pinned tokenizer JSON and its real Jinja template."""
import hashlib
import json
import os
from pathlib import Path
from jinja2 import Environment, StrictUndefined
from tokenizers import Tokenizer
from contract import corpus, supervised


def verified(path, expected):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"unrecognized {path.name}")
    return data


class Template:
    def __init__(self, base):
        config = json.loads(verified(base / "tokenizer_config.json",
                            "4ec77d44f62efeb38d7e044a1db318f6a939438425312dfa333b8382dbad98df"))
        encoded = verified(base / "tokenizer.json",
                           "9ca9acddb6525a194ec8ac7a87f24fbba7232a9a15ffa1af0c1224fcd888e47c")
        self.tokenizer = Tokenizer.from_str(encoded.decode())
        self.template = Environment(undefined=StrictUndefined, trim_blocks=True,
                                    lstrip_blocks=True).from_string(config["chat_template"])
        self.eos_token_id = self.tokenizer.token_to_id(config["eos_token"])

    def apply_chat_template(self, messages, *, tokenize, add_generation_prompt):
        assert tokenize
        raw = self.template.render(messages=messages, add_generation_prompt=add_generation_prompt)
        return self.tokenizer.encode(raw, add_special_tokens=False).ids

    def decode(self, tokens):
        return self.tokenizer.decode(tokens, skip_special_tokens=False)


if __name__ == "__main__":
    base = Path(os.environ["LOCALAPPDATA"]) / "ReflexNeuralLab/smol/12fd25f77366fa6b3b4b768ec3050bf629380bac"
    template = Template(base)
    rows = [r for split in corpus().values() for r in split]
    lengths = []
    for row in rows:
        ids, labels = supervised(template, row)
        assert ids[-1] == labels[-1] == template.eos_token_id
        assert labels[0] == -100 and len(ids) == len(labels)
        lengths.append(len(ids))
    print(json.dumps({"rows":len(rows),"max_tokens":max(lengths),"eos_id":template.eos_token_id}))
