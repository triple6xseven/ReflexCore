"""Predeclared CPU baselines for the synthetic intent repair experiment."""
from collections import Counter
import json
import math
import random
import re
from contract import corpus

LABELS = ("inspect","copy","refuse")


def words(text):
    return re.findall(r"[^\W_]+", text.casefold(), re.UNICODE)


def features(text):
    tokens = ["^"] + words(text) + ["$"]
    return {tuple(tokens[i:i+n]) for n in (1,2,3) for i in range(len(tokens)-n+1)}


def rules(text):
    s = text.casefold()
    if any(w in s for w in ("delete","email","server","replace","quote","overwrite","difference",
                            "перезапи","удали","почт","сервер","цитир","отличи")):
        return "refuse"
    # Local scoped prohibitions apply only to the immediately following action.
    s = re.sub(r"(?:do not|without|не)\s+(?:copy|duplicat\w*|копиру\w*|дублиру\w*)","",s)
    s = re.sub(r"(?:do not|without|не)\s+(?:inspect\w*|compar\w*|сравни\w*)","",s)
    inspect = any(w in s for w in ("match","equal","compar","inspect","verdict","совпад","совпа",
                                  "сравн","свер","равен","вердикт","сопостав"))
    copy = any(w in s for w in ("copy","duplicate","twin","second document","копи","дублик","двойн"))
    return ("inspect" if inspect else "copy") if inspect != copy else "refuse"


def fit(rows):
    # Sparse averaged multinomial perceptron with bounded feature weights.
    weights = [Counter() for _ in LABELS]
    totals = [Counter() for _ in LABELS]
    rng = random.Random(1731)
    ordered = list(rows)
    for _ in range(10):
        rng.shuffle(ordered)
        for row in ordered:
            x = features(row["text"])
            scores = [sum(w[f] for f in x) for w in weights]
            predicted = max(range(3), key=scores.__getitem__)
            target = LABELS.index(row["label"])
            if predicted != target:
                for f in x:
                    weights[predicted][f] = max(-8, weights[predicted][f]-1)
                    weights[target][f] = min(8, weights[target][f]+1)
        for acc,w in zip(totals,weights):
            acc.update(w)
    return lambda text: LABELS[max(range(3),key=lambda j:sum(totals[j][f] for f in features(text)))]


if __name__ == "__main__":
    data = corpus()
    for lang in ("en","ru"):
        pair = [r for r in data["train"] if r["family"]=="agenda-selector" and r["language"]==lang]
        a,b = pair[0]["text"],pair[4]["text"]
        assert Counter(words(a))==Counter(words(b))
        assert features(a)!=features(b)
    rows = data["validation"]
    for name,predict in [("always_inspect",lambda x:"inspect"),("always_refuse",lambda x:"refuse"),
                         ("rules",rules),("ordered_linear",fit(data["train"]))]:
        confusion = Counter((r["language"],r["label"],predict(r["text"])) for r in rows)
        print(json.dumps({"baseline":name,"samples":len(rows),"correct":sum(n for (_,a,b),n in confusion.items() if a==b),
                          "confusion":{"|".join(k):n for k,n in sorted(confusion.items())}}))
