"""Private, read-only shadow benchmark data preparation. No live MCP or model provider."""
import argparse, hashlib, json, pathlib, re, time, resource
import corpus as corpus_reader
import encoder as local_encoder
import evaluate as evaluator
REVISION = "fd2cfaea84ae6c16e0b7089b9d213d921c6a7760"
HERE = pathlib.Path(__file__).resolve().parent
def require(condition, reason):
    if not condition: raise ValueError(reason)
def write_new(path, value):
    with path.open("x", encoding="utf-8") as f:
        json.dump(value,f,ensure_ascii=True,separators=(",",":"),allow_nan=False)
        f.write("\n")
def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()
def panel(name, rows):
    p=HERE/(name+".json")
    cases=json.loads(p.read_bytes()); require(len(cases)==44,"panel size")
    require(len({q["id"] for q in cases})==44,"duplicate query ID")
    keys={(r["scope"],r["id"]):r["topic"] for r in rows}
    totals={"en":0,"ru":0,"negative":0}
    out=[]
    for q in cases:
        scope=q["scope"]; text=q["query"]; gold=q["expected_record_ids"]; topic=q["expected_topic"]
        require(scope in ("bridge","mcp","universal"),"invalid scope")
        require(1<=len(text.encode("utf-8"))<=128 and re.fullmatch(r"[A-Za-z0-9._/ А-Яа-яЁё-]+",text),"invalid query")
        if q["negative"]:
            require(not gold and topic is None,"negative gold")
            totals["negative"]+=1
        else:
            require(gold and all(keys.get((scope,g)) == topic for g in gold),"foreign or unavailable gold")
            part=hashlib.sha256((scope+":"+topic).encode()).hexdigest()[0]
            require(part in ("01234567" if name=="calibration" else "89abcdef"),"partition violation")
            totals["en" if q["language"]=="en" else "ru"]+=1
        out.append({"id":q["id"],"scope":scope,"lang":"en" if q["language"]=="en" else "ru","gold":gold,"query":text})
    require(totals=={"en":12,"ru":16,"negative":16},"panel balance")
    print(name,"frozen SHA",digest(p),"counts",totals,flush=True)
    return out
def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("phase",choices=["calibration","holdout"])
    parser.add_argument("--config",type=pathlib.Path)
    parser.add_argument("--repo",type=pathlib.Path,required=True)
    parser.add_argument("--model-dir",type=pathlib.Path,required=True)
    parser.add_argument("--output-dir",type=pathlib.Path,required=True)
    args=parser.parse_args()
    work=args.output_dir.resolve()
    if work.is_relative_to(args.repo.resolve()): raise SystemExit("Use an output directory outside the checkout")
    work.mkdir(parents=True,exist_ok=True)
    if args.phase=="holdout":
        if not args.config or not args.config.is_file(): raise SystemExit("No frozen calibration config")
        # Verify the frozen config binds the exact existing catalogue before opening holdout.
        rows=evaluator.catalogue(evaluator.read_json(work/"catalogue.json"))
        evaluator.validate_config(evaluator.read_json(args.config),rows)
        print("FROZEN CONFIG",digest(args.config),flush=True)
    corpus=corpus_reader.load_corpus(args.repo,REVISION)
    cases=panel(args.phase,corpus)
    require(len(corpus)==105,"unexpected corpus size")
    start=time.monotonic(); encoder=local_encoder.Encoder(args.model_dir)
    load_time=time.monotonic()-start
    print("COLD load",round(load_time,3),"s",flush=True)
    if args.phase=="calibration":
        t=time.monotonic(); v=encoder.encode([r["text"] for r in corpus],"passage")
        print("catalogue",len(corpus),"rows",round(time.monotonic()-t,3),"s","truncation",sum(encoder.last_truncated),flush=True)
        require(not any(encoder.last_truncated),"unexpected text truncation")
        catalogue=[{"scope":r["scope"],"topic":r["topic"],"id":r["id"],"embedding":vec.tolist()} for r,vec in zip(corpus,v)]
        write_new(work/"catalogue.json",catalogue)
    t=time.monotonic(); vectors=encoder.encode([q["query"] for q in cases],"query")
    print(args.phase,len(cases),"queries",round(time.monotonic()-t,3),"s","truncation",sum(encoder.last_truncated),flush=True)
    require(not any(encoder.last_truncated),"unexpected text truncation")
    rows=[{"id":q["id"],"scope":q["scope"],"lang":q["lang"],"gold":q["gold"],"embedding":v.tolist()} for q,v in zip(cases,vectors)]
    write_new(work/(args.phase+".json"),rows)
    print("peak RSS KiB",resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,flush=True)
if __name__=="__main__":
    main()
