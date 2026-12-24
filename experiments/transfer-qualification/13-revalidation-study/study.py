"""Frozen deterministic storage revalidation study. Standard library only."""
import argparse
from dataclasses import dataclass
from hashlib import sha256, sha512
import json
from pathlib import Path
import random
from tempfile import TemporaryDirectory
from typing import Callable

BASE = 0xA57A_2026_1224_0000
FAMILIES = (0, 1, 2)
DOMAINS = ("sqlite", "file")
ARMS = ("manifest_only", "static_scan", "static_prior_scan",
        "rewrite_all_postcheck", "rewrite_all_finalcheck", "revalidate_replan")
ORDINALS = range(32)
TICK_LIMIT = 16
WRITE_LIMIT = 48
FINAL_READS = 2
ADAPTER_HASHES = {
    "sqlite_adapter.py": "6ad35e912ff3eaad933f981ee1715d8f5b1a5c50240698f99b0a40ff8a0eab33",
    "file_adapter.py": "426966a3d987fd07cc96351f8d660b04558594969959f9976cc0b90d74a18aa0",
    "effect_verifier.py": "7fb0423b7c392f31b28c3c26d2abf49ca07c4ca9e3690bfdfac5d6e805181fa0",
}


def generated() -> list[dict]:
    cases = []
    for family in FAMILIES:
        for domain_tag, domain in enumerate(DOMAINS):
            for ordinal in ORDINALS:
                name = f"storage-revalidate-v1/f{family}/{domain}/{ordinal:02}"
                seed = BASE + family * 0x100000 + domain_tag * 0x10000 + ordinal
                rng = random.Random(seed)
                n = rng.randint(6, 13) if domain == "sqlite" else rng.randint(8, 16)
                if family in (0, 2):
                    k = rng.randint(1, n // 2 if family == 0 else n-1)
                    start = rng.randint(0, n-k)
                    prior = [not (start <= i < start+k) for i in range(n)]
                else:
                    prior = [bool(rng.getrandbits(1)) for _ in range(n)]
                    if all(prior):
                        prior[0] = False
                    if not any(prior):
                        prior[-1] = True
                current = prior.copy()
                if family == 0:
                    flips = rng.sample(range(n), rng.randint(1, 2))
                elif family == 1:
                    flips = rng.sample(range(n), n//2)
                else:
                    flips = list(range(n))
                for i in flips:
                    current[i] = not current[i]
                if all(current):
                    current[rng.randrange(n)] = False
                expected = [sha512(f"{name}/source/{i}".encode()).hexdigest() for i in range(n)]
                other = [sha512(f"{name}/other/{i}".encode()).hexdigest() for i in range(n)]
                actual = [a if done else b for done,a,b in zip(current, expected, other)]
                assert not all(prior) and any(prior) and not all(current)
                fault = "Unknown" if ordinal % 17 == 4 else "Interrupted" if ordinal % 17 == 11 else "None"
                cases.append({"id":name,"seed":seed,"family":family,"domain":domain,
                              "ordinal":ordinal,"prior":prior,"current":current,
                              "expected":expected,"actual":actual,"fault":fault})
    assert len(cases)==192 and len({c["id"] for c in cases})==192 and len({c["seed"] for c in cases})==192
    return cases


def canonical(obj) -> bytes:
    return json.dumps(obj, sort_keys=True, indent=2, allow_nan=False).encode()+b"\n"


def verify_dependencies(root: Path) -> None:
    for name, digest in ADAPTER_HASHES.items():
        if sha256((root/name).read_bytes()).hexdigest() != digest:
            raise RuntimeError(f"unmatched fixture dependency: {name}")


class UnknownEffect(RuntimeError):
    pass


@dataclass
class Budget:
    ticks: int = 0
    writes: int = 0
    calls: list | None = None

    def __post_init__(self):
        if self.calls is None:
            self.calls = []

    @property
    def remaining(self) -> int:
        return TICK_LIMIT - self.ticks - FINAL_READS

    def charge(self, name: str, i: int | None = None, *, write: bool = False, policy: bool = False):
        if self.ticks+1>TICK_LIMIT or self.writes+int(write)>WRITE_LIMIT:
            raise RuntimeError("logical budget exceeded")
        if policy and self.remaining<1:
            raise RuntimeError("spent verification reserve")
        self.ticks += 1
        self.writes += int(write)
        self.calls.append([name,i])


class Operations:
    """Budgeted API wrappers; exposes only selected index exact probe result."""
    def __init__(self, adapter, budget: Budget, withheld: bool):
        self._adapter = adapter
        self.budget = budget
        self._withheld = withheld
        self._calls = 0
        self.repaired: set[int] = set()
        self.preprobed: set[int] = set()
        self.verified_posts: dict[int,bool] = {}
        self.log: list[list] = []

    def _after(self):
        self._calls+=1
        if self._withheld and self._calls==1:
            raise UnknownEffect("fixture_withheld_first_operation")

    def preprobe(self,i:int) -> bool:
        if i in self.preprobed:
            raise RuntimeError("duplicate pre-probe")
        self.preprobed.add(i)
        self.budget.charge("preprobe",i,policy=True)
        status = self._adapter.probe(i)
        self._after()
        if type(status) is not bool:
            raise UnknownEffect("nonboolean_probe")
        self.log.append(["preprobe",i,status])
        return status

    def dispatch_once(self,i:int) -> None:
        if i in self.repaired:
            raise RuntimeError("duplicate repair")
        self.repaired.add(i)
        self.budget.charge("repair",i,write=True,policy=True)
        self._adapter.repair(i, False)
        self._after()

    def repair_once(self,i:int) -> bool:
        if self.budget.remaining<2:
            raise RuntimeError("no postverification budget")
        self.dispatch_once(i)
        self.budget.charge("postprobe",i,policy=True)
        status = self._adapter.probe(i)
        self._after()
        if type(status) is not bool:
            raise UnknownEffect("nonboolean_postprobe")
        self.verified_posts[i] = status
        self.log.append(["repair_readback",i,status])
        return status


@dataclass
class DecisionTrace:
    reason: str = "budget_or_exhausted"
    stale: int = 0
    replan: int = 0


def policy(arm: str, prior: tuple[bool,...], ops: Operations, trace: DecisionTrace) -> None:
    """Policy has *no* case, current mask, expected bytes, or seed."""
    if arm not in ARMS:
        raise ValueError("unrecognized arm")
    if arm in ("manifest_only", "rewrite_all_postcheck", "rewrite_all_finalcheck"):
        for i in range(len(prior)):
            if arm=="manifest_only" and prior[i]:
                continue
            if arm=="rewrite_all_finalcheck":
                if ops.budget.remaining<1:
                    return
                ops.dispatch_once(i)
                ops.log.append(["repair_pending_final_readback",i])
            else:
                if ops.budget.remaining<2:
                    return
                if not ops.repair_once(i):
                    trace.reason="known_failed_postprobe"
                    return
        trace.reason="order_exhausted"
        return
    order = list(range(len(prior)))
    if arm in ("static_prior_scan", "revalidate_replan"):
        order.sort(key=lambda i:(prior[i],i))
    while order and ops.budget.remaining>=3:
        i=order.pop(0)
        observed=ops.preprobe(i)
        if observed != prior[i]:
            trace.stale+=1
            if arm=="revalidate_replan" and not trace.replan:
                trace.replan=1
                order.sort()
                ops.log.append(["replan_remaining_ascending",list(order)])
        if not observed and not ops.repair_once(i):
            trace.reason="known_failed_postprobe"
            return
    if not order:
        trace.reason="order_exhausted"


def run_case(case:dict, arm:str) -> dict:
    from sqlite_adapter import SQLiteAdapter
    from file_adapter import FileAdapter
    from effect_verifier import verify_effect
    expected=[bytes.fromhex(v) for v in case["expected"]]
    initial=[bytes.fromhex(v) for v in case["actual"]]
    trace = DecisionTrace()
    budget = Budget()
    status = "Verified"
    details = None
    adapter_type = SQLiteAdapter if case["domain"]=="sqlite" else FileAdapter
    with TemporaryDirectory(prefix="reflex-revalidation-owned-") as root:
        adapter=adapter_type(Path(root), expected, initial)
        ops=Operations(adapter,budget,case["fault"]=="Unknown")
        def read(name: str, method: Callable):
            budget.charge(name)
            return method()
        before=source_before=after=source_after=None
        try:
            # Evaluator-only initialization truth, counted but never passed to policy.
            source_before=read("before_source",adapter.read_source)
            before=read("before_current",adapter.read_current)
            if source_before!=expected or before!=initial:
                raise UnknownEffect("fixture_precondition")
            if case["fault"]=="Interrupted":
                status="Interrupted"
                trace.reason="fixture_stop_before_dispatch"
            else:
                policy(arm,tuple(case["prior"]),ops,trace)
        except (UnknownEffect,OSError,ValueError,RuntimeError) as exc:
            status="Unknown"
            trace.reason="operation_unavailable"
            details=type(exc).__name__+":"+str(exc)
        except Exception as exc:
            # Unexpected backend inability: do not retry an uncertain effect.
            status="Unknown"
            trace.reason="operation_unavailable"
            details=type(exc).__name__+":"+str(exc)
        finally:
            # Always attempt both independent final reads, even on one failure.
            # Reserved ticks mean no over-budget reality can become a label.
            try:
                source_after=read("after_source",adapter.read_source)
            except Exception as exc:
                status="Unknown"; details=type(exc).__name__+":"+str(exc)
            try:
                after=read("after_current",adapter.read_current)
            except Exception as exc:
                status="Unknown"; details=type(exc).__name__+":"+str(exc)
            adapter.close()
    witness=verify_effect(expected,before,after,source_after,ops.repaired,
                          budget.ticks,budget.writes,status)
    assert budget.ticks<=TICK_LIMIT and budget.writes<=WRITE_LIMIT
    assert len(ops.repaired)==budget.writes
    if case["fault"] in ("Unknown","Interrupted"):
        assert witness["status"]==case["fault"],(case["id"],arm,witness)
    successful_source = source_after==expected
    actual_repaired = (sum(x!=s and y==s for x,y,s in zip(before,after,expected))
                       if before is not None and after is not None else None)
    actual_remaining = (sum(x!=s for x,s in zip(after,expected)) if after is not None else None)
    metrics=witness.get("metrics")
    utility=(metrics["progress"]-(metrics["time"]+metrics["resource"])/4-metrics["stopped"]
             if metrics is not None else None)
    noops=sum(before[i]==expected[i] and after[i]==before[i] for i in ops.repaired
              if before is not None and after is not None)
    return {
        "id":case["id"],"family":case["family"],"domain":case["domain"],"arm":arm,
        "fault":case["fault"],"status":witness["status"],"witness_reason":witness["reason"],
        "metrics":metrics,"utility":utility,"counts":witness["counts"],
        "ticks":budget.ticks,"writes":budget.writes,"calls":budget.calls,
        "preprobes":sorted(ops.preprobed),"repair_order":[i for name,i in budget.calls if name=="repair"],
        "post_verified":sorted(ops.verified_posts.items()),"stale":trace.stale,"replans":trace.replan,
        "terminal":trace.reason,"details":details,"log":ops.log,"no_op_writes":noops,
        "diagnostic_actual_repaired":actual_repaired,"diagnostic_actual_remaining":actual_remaining,
        "source_unchanged":successful_source,
    }


def summarize(rows:list[dict]) -> dict:
    def section(records):
        arms = {}
        for arm in ARMS:
            all_rows=[r for r in records if r["arm"]==arm]
            known=[r for r in all_rows if r["metrics"] is not None]
            components={name:sum(r["metrics"][name] for r in known)/len(known)
                        for name in ("progress","time","resource","stopped")} if known else {}
            arms[arm]={
                "attempted":len(all_rows),"verified":len(known),
                "unknown":sum(r["status"]=="Unknown" for r in all_rows),
                "interrupted":sum(r["status"]=="Interrupted" for r in all_rows),
                "complete":sum(r["metrics"]["stopped"]==0 for r in known),
                "zero_progress":sum(r["metrics"]["progress"]==0 for r in known),
                "mean_utility":sum(r["utility"] for r in known)/len(known) if known else None,
                "means":components,"ticks":sum(r["ticks"] for r in known),
                "writes":sum(r["writes"] for r in known),
                "no_op_writes":sum(r["no_op_writes"] for r in known),
                "stale_probes":sum(r["stale"] for r in known),
                "replans":sum(r["replans"] for r in known),
            }
        comparison={}
        for base in ARMS[:-1]:
            a={r["id"]:r for r in records if r["arm"]==base}
            b={r["id"]:r for r in records if r["arm"]=="revalidate_replan"}
            assert set(a)==set(b)
            pairs=[(a[i],b[i]) for i in sorted(a) if a[i]["utility"] is not None and b[i]["utility"] is not None]
            deltas=[y["utility"]-x["utility"] for x,y in pairs]
            comparison[base]={"paired":len(pairs),"unavailable":len(a)-len(pairs),
                "mean_delta":sum(deltas)/len(deltas) if deltas else None,
                "wins":sum(d>1e-12 for d in deltas),"losses":sum(d< -1e-12 for d in deltas),
                "ties":sum(abs(d)<=1e-12 for d in deltas),
                "different_repair_order":sum(x["repair_order"]!=y["repair_order"] for x,y in pairs),
                "different_completion":sum(x["metrics"]["stopped"]!=y["metrics"]["stopped"] for x,y in pairs)}
        return {"arms":arms,"replan_vs":comparison}
    return {
        "overall":section(rows),
        "domain":{d:section([r for r in rows if r["domain"]==d]) for d in DOMAINS},
        "family":{str(f):section([r for r in rows if r["family"]==f]) for f in FAMILIES},
        "family_domain":{f"{f}/{d}":section([r for r in rows if r["family"]==f and r["domain"]==d])
                         for f in FAMILIES for d in DOMAINS},
    }


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("mode",choices=("freeze","run"))
    parser.add_argument("manifest",type=Path)
    parser.add_argument("--manifest-sha")
    parser.add_argument("--report",type=Path)
    args=parser.parse_args()
    root=Path(__file__).parent
    verify_dependencies(root)
    if args.mode=="freeze":
        raw=canonical(generated())
        with args.manifest.open("xb") as f:f.write(raw)
        print(f"frozen {len(generated())} cases SHA256={sha256(raw).hexdigest()}")
    else:
        raw=args.manifest.read_bytes()
        if not args.manifest_sha or sha256(raw).hexdigest()!=args.manifest_sha:
            raise RuntimeError("manifest not exact freeze")
        if raw!=canonical(generated()):
            raise RuntimeError("manifest no longer matches preregistered generator")
        cases=json.loads(raw)
        if args.report is None:
            raise ValueError("report path required")
        records=[run_case(case,arm) for case in cases for arm in ARMS]
        report={"manifest_sha256":args.manifest_sha,"adapter_hashes":ADAPTER_HASHES,
                "records":records,"summary":summarize(records)}
        with args.report.open("xb") as f:f.write(canonical(report))
        print(json.dumps(report["summary"]["overall"],sort_keys=True,indent=2))


if __name__=="__main__":
    main()
