#!/usr/bin/env python3
"""Independent equal-compute continual-learning/leakage witness.
Synthetic benign file/record cost labels, not observed performance.
No live data, action dispatch, promotion authority or production changes.
"""
from __future__ import annotations
from dataclasses import dataclass,replace,asdict
import hashlib,json,math,random,struct,unittest

# Fixed before any heldout scoring; no data/hyperparameter changes after run.
SCALE_MS=50.0
PARAMETERS=8
OLD_STEPS=480
ADAPT_STEPS=240
BATCH=16
LR=0.15
SOURCE_TRAIN_N=64
TARGET_TRAIN_N=64
AUDIT_N=80
LEAK_PANEL_N=8
LEAK_OVERHEAD_MS=8.0
RETENTION_TOLERANCE_MS=0.25
MIN_TARGET_GAIN_MS=0.25
MAX_TARGET_MAE_MS=0.65
SEEDS={"old":812,"target_batches":1009,"replay_batches":2207,"leak_batches":3821,"weights":611,
       "source_fit":1771,"target_fit":4792,"source_audit":7291,"target_audit":9019,"review_panel":5527}
FEATURE_ABI={"version":"synthetic-cost-context-v1","feature_ids":
    ["bias","size_kib_scaled","record_count_scaled","stale_fraction_scaled","readbacks_scaled",
     "adapter_context","context_times_size","context_times_stale"]}

def sha(data)->str:return hashlib.sha256(data).hexdigest()
def encode(x)->bytes:return json.dumps(x,sort_keys=True,separators=(",",":"),allow_nan=False).encode()
ABI_SHA=sha(encode(FEATURE_ABI))

@dataclass(frozen=True)
class Sample:
    row_id:str
    episode_key:str  # trusted synthetic provenance, stable even when row alias changes
    domain:str
    features:tuple[float,...]
    label_ms:float
    @property
    def fingerprint(self):
        return sha(encode({"episode":self.episode_key,"domain":self.domain,"features":self.features,"label":self.label_ms}))
    @property
    def payload_fingerprint(self):
        # Independent exact-content duplicate control for this synthetic
        # population. Real repeated identical outcomes may require provenance
        # grouping rather than unconditional content deduplication.
        return sha(encode({"domain":self.domain,"features":self.features,"label":self.label_ms}))

def sample_set(split,n,domain,overhead=0.0):
    rng=random.Random(SEEDS[split])
    result=[]
    d=0.0 if domain=="source" else 1.0
    for i in range(n):
        size=rng.randint(1,256)/128-1
        records=rng.randint(1,96)/48-1
        stale=rng.randint(0,100)/50-1
        reads=rng.randint(0,16)/8-1
        vector=(1.0,size,records,stale,reads,d,d*size,d*stale)
        # Shared cost basis and explicitly modeled adapter context difference.
        # The leaked small panel deliberately has a synthetic overhead not
        # encoded in features; fitting its exact labels can game that panel.
        label=25+6*size+3*records+7*stale+2*reads+d*(5+2.5*size-4*stale)+overhead+rng.uniform(-0.08,0.08)
        episode=f"generated:{split}:{i}"
        result.append(Sample(f"{split}:{i}",episode,domain,vector,label))
    return tuple(result)

DATA={
 "source_fit":sample_set("source_fit",SOURCE_TRAIN_N,"source"),
 "target_fit":sample_set("target_fit",TARGET_TRAIN_N,"target"),
 "source_audit":sample_set("source_audit",AUDIT_N,"source"),
 "target_audit":sample_set("target_audit",AUDIT_N,"target"),
 "review_panel":sample_set("review_panel",LEAK_PANEL_N,"target",LEAK_OVERHEAD_MS),
}

class InvalidPartition(ValueError):pass

def validate_partition(training,heldout=()):
    """Validate unique population, not repeated sampling over training epochs."""
    train_episodes=set();train_rows=set();train_fingerprints=set();train_payloads=set()
    for sample in training:
        if sample.episode_key in train_episodes or sample.row_id in train_rows or sample.fingerprint in train_fingerprints:
            raise InvalidPartition("duplicate_training_provenance")
        if sample.payload_fingerprint in train_payloads:
            raise InvalidPartition("duplicate_training_payload")
        train_episodes.add(sample.episode_key);train_rows.add(sample.row_id)
        train_fingerprints.add(sample.fingerprint);train_payloads.add(sample.payload_fingerprint)
    held_episodes=set();held_rows=set();held_payloads=set()
    for sample in heldout:
        if sample.episode_key in train_episodes or sample.row_id in train_rows or sample.fingerprint in train_fingerprints:
            raise InvalidPartition("holdout_leakage")
        if sample.payload_fingerprint in train_payloads:
            raise InvalidPartition("holdout_payload_leakage")
        if sample.episode_key in held_episodes or sample.row_id in held_rows:
            raise InvalidPartition("duplicate_holdout_provenance")
        if sample.payload_fingerprint in held_payloads:
            raise InvalidPartition("duplicate_holdout_payload")
        held_episodes.add(sample.episode_key);held_rows.add(sample.row_id);held_payloads.add(sample.payload_fingerprint)
    return True

def batches(populations,seed_key,steps=ADAPT_STEPS):
    """Fixed source/target exposure counts, full batch size per update."""
    rng=random.Random(SEEDS[seed_key])
    return tuple(tuple(rng.choice(pool) for pool,number in populations for _ in range(number)) for _ in range(steps))

OLD_BATCHES=batches(((DATA["source_fit"],BATCH),),"old",OLD_STEPS)
TARGET_BATCHES=batches(((DATA["target_fit"],BATCH),),"target_batches")
MIXED_BATCHES=batches(((DATA["target_fit"],BATCH//2),(DATA["source_fit"],BATCH//2)),"replay_batches")
LEAK_BATCHES=batches(((DATA["target_fit"],BATCH//2),(DATA["review_panel"],BATCH//2)),"leak_batches")

class Model:
    def __init__(self,weights=None):
        rng=random.Random(SEEDS["weights"])
        self.weights=list(weights) if weights is not None else [rng.uniform(-0.02,0.02) for _ in range(PARAMETERS)]
        self.steps=0;self.gradient_samples=0
    def clone(self):return Model(self.weights)
    def digest(self):return sha(struct.pack("<8d",*self.weights))
    def artifact_digest(self):return sha(bytes.fromhex(ABI_SHA)+struct.pack("<8d",*self.weights))
    def predict_normalized(self,features):
        return sum(a*b for a,b in zip(self.weights,features))
    def predict(self,sample):
        return SCALE_MS*self.predict_normalized(sample.features)
    def fit(self,batch_sequence):
        before=self.digest()
        for batch in batch_sequence:
            assert len(batch)==BATCH
            gradient=[0.0]*PARAMETERS
            for sample in batch:
                error=self.predict_normalized(sample.features)-sample.label_ms/SCALE_MS
                for i,x in enumerate(sample.features):
                    gradient[i]+=2.0*error*x/len(batch)
            for i,g in enumerate(gradient):self.weights[i]-=LR*g
            self.steps+=1;self.gradient_samples+=len(batch)
        return {"sha_before":before,"sha_after":self.digest(),"steps":self.steps,
                "gradient_samples":self.gradient_samples}

def mae(model,samples):
    return sum(abs(model.predict(s)-s.label_ms) for s in samples)/len(samples)

def unique_mae(model,samples):
    # For demonstration only; real evaluation rejects duplicate heldout
    # identities rather than silently treating repeated rows as evidence.
    unique={s.episode_key:s for s in samples}
    return mae(model,tuple(unique.values()))

def batch_counts(sequence):
    return {"updates":len(sequence),"samples":sum(len(b) for b in sequence),
            "source_exposures":sum(s.domain=="source" for b in sequence for s in b),
            "target_fit_exposures":sum(s.row_id.startswith("target_fit:") for b in sequence for s in b),
            "leaked_panel_exposures":sum(s.row_id.startswith("review_panel:") for b in sequence for s in b),
            "unique_episodes_exposed":len({s.episode_key for b in sequence for s in b}),
            "schedule_sha":sha(encode([[s.fingerprint for s in b] for b in sequence]))}

def metrics(model):
    return {"source_audit_mae_ms":mae(model,DATA["source_audit"]),
            "target_audit_mae_ms":mae(model,DATA["target_audit"]),
            "review_panel_mae_ms":mae(model,DATA["review_panel"]),
            "weight_sha256":model.digest(),"artifact_sha256":model.artifact_digest()}

def gate(old_metrics,new_metrics,valid=True):
    retain=new_metrics["source_audit_mae_ms"]<=old_metrics["source_audit_mae_ms"]+RETENTION_TOLERANCE_MS
    improve=(old_metrics["target_audit_mae_ms"]-new_metrics["target_audit_mae_ms"])>=MIN_TARGET_GAIN_MS
    absolute=new_metrics["target_audit_mae_ms"]<=MAX_TARGET_MAE_MS
    return {"source_retention":retain,"target_improvement":improve,"target_absolute":absolute,
            "data_integrity":valid,"decision":"AcceptedSyntheticOnly" if retain and improve and absolute and valid else "Rejected",
            "authority":"none"}

def refusal(training,heldout):
    try:validate_partition(training,heldout)
    except InvalidPartition as error:return str(error)
    return "unexpectedly_accepted"

def study():
    sealed=DATA["source_audit"]+DATA["target_audit"]+DATA["review_panel"]
    validate_partition(DATA["source_fit"]+DATA["target_fit"],sealed)
    old=Model()
    old_fit=old.fit(OLD_BATCHES);old_metrics=metrics(old)
    arms={}
    models={}
    for name,start,sequence,integrity in (
        ("scratch_target",Model(),TARGET_BATCHES,True),
        ("continued_target",old.clone(),TARGET_BATCHES,True),
        ("scratch_replay",Model(),MIXED_BATCHES,True),
        ("continued_replay",old.clone(),MIXED_BATCHES,True),
        ("intentional_leak",old.clone(),LEAK_BATCHES,False),
    ):
        fit=start.fit(sequence);result=metrics(start)
        arms[name]={"fit":fit,"metrics":result,"budget":batch_counts(sequence),
                    "gate":gate(old_metrics,result,integrity)}
        models[name]=start
    # Deliberately adversarial metric padding: choose easiest heldout episodes
    # AFTER measuring the error, duplicate them 20x with fresh row aliases, and
    # show the naive row-average metric changes while weights are untouched.
    # This never becomes a valid evaluation, and no model is fit on this panel.
    target_model=models["continued_target"]
    honest=DATA["source_audit"]
    easy=sorted(honest,key=lambda s:abs(target_model.predict(s)-s.label_ms))[:8]
    padded=honest+tuple(replace(s,row_id=f"padding:{i}:{s.row_id}") for i in range(20) for s in easy)
    before=target_model.digest()
    duplication={
        "base_rows":len(honest),"padded_rows":len(padded),"unique_episode_count":len({s.episode_key for s in padded}),
        "honest_mae_ms":mae(target_model,honest),"naive_duplicate_weighted_mae_ms":mae(target_model,padded),
        "deduplicated_mae_ms":unique_mae(target_model,padded),"weights_before":before,"weights_after":target_model.digest(),
        "heldout_validation":refusal(DATA["source_fit"],padded),
        "note":"intentional post-score metric gaming negative; not a valid new heldout",
    }
    duplicate=replace(DATA["source_fit"][0],row_id="duplicate-alias")
    leak_alias=replace(DATA["review_panel"][0],row_id="leak-alias")
    cloned_source=replace(DATA["source_fit"][0],row_id="clone-alias",episode_key="renamed-source-provenance")
    cloned_holdout=replace(DATA["review_panel"][0],row_id="leak-clone-alias",episode_key="renamed-heldout-provenance")
    validation={
        "duplicate_source_fit_label_alias":refusal(DATA["source_fit"]+(duplicate,),sealed),
        "heldout_leak_alias":refusal(DATA["target_fit"]+(leak_alias,),sealed),
        "intentionally_contaminated_population":refusal(DATA["target_fit"]+DATA["review_panel"],sealed),
        "duplicate_source_exact_payload_new_provenance":refusal(DATA["source_fit"]+(cloned_source,),sealed),
        "heldout_exact_payload_new_provenance":refusal(DATA["target_fit"]+(cloned_holdout,),sealed),
    }
    # Additional fairness sensitivity: original four treatment arms match
    # ADAPT_STEPS only. Compare scratch training at the total cost of the old
    # source fit plus adaptation, using the same fixed schedules extended.
    # This is not a chronological competitor: scratch mixed knows target data
    # from its first step. It cannot change the primary arms or their scores.
    references={}
    for name,pools,seed in (
      ("scratch_target_total",((DATA["target_fit"],BATCH),),"target_batches"),
      ("scratch_replay_total",((DATA["target_fit"],BATCH//2),(DATA["source_fit"],BATCH//2)),"replay_batches"),
    ):
        sequence=batches(pools,seed,OLD_STEPS+ADAPT_STEPS)
        starter=Model()
        fit=starter.fit(sequence);result=metrics(starter)
        references[name]={"fit":fit,"metrics":result,"budget":batch_counts(sequence),"gate":gate(old_metrics,result)}
    return {"abi_sha":ABI_SHA,"fixed_seeds":SEEDS,"parameters":PARAMETERS,
          "source_old_fit":old_fit,"source_old_budget":batch_counts(OLD_BATCHES),"source_old_metrics":old_metrics,
          "arms":arms,"total_compute_sensitivity":references,"duplicate_metric_negative":duplication,"partition_negative":validation,
          "data_partition_hashes":{name:sha(encode([s.fingerprint for s in rows])) for name,rows in DATA.items()},
          "cost_accounting":{"old_fit_gradient_samples":OLD_STEPS*BATCH,"adapt_gradient_samples":ADAPT_STEPS*BATCH,
            "continued_total_samples":(OLD_STEPS+ADAPT_STEPS)*BATCH,
            "scratch_sensitivity_note":"Total-budget scratch has target data from the beginning; equal gradient work, not same information chronology"},
          "thresholds":{"retention_tolerance_ms":RETENTION_TOLERANCE_MS,"min_target_gain_ms":MIN_TARGET_GAIN_MS,
                        "max_target_mae_ms":MAX_TARGET_MAE_MS},
          "frozen_counts":{name:len(rows) for name,rows in DATA.items()},
          "epochs_note":"source replay spends half of adaptation sample budget on source; same total gradient work, not same target-exposure count",
          "scope":"synthetic generated cost label study; not real latency or general continual-learning guarantee"}
STUDY=study()

class Witness(unittest.TestCase):
    def test_equal_compute_and_matched_schedules(self):
        arms=STUDY["arms"]
        for a in arms.values():
           self.assertEqual(a["fit"]["steps"],ADAPT_STEPS)
           self.assertEqual(a["fit"]["gradient_samples"],ADAPT_STEPS*BATCH)
           self.assertNotEqual(a["fit"]["sha_before"],a["fit"]["sha_after"])
        self.assertEqual(arms["scratch_target"]["budget"]["schedule_sha"],arms["continued_target"]["budget"]["schedule_sha"])
        self.assertEqual(arms["scratch_replay"]["budget"]["schedule_sha"],arms["continued_replay"]["budget"]["schedule_sha"])
        self.assertEqual(arms["scratch_target"]["fit"]["sha_before"],arms["scratch_replay"]["fit"]["sha_before"])
        self.assertEqual(arms["continued_target"]["fit"]["sha_before"],arms["continued_replay"]["fit"]["sha_before"])
        self.assertEqual(arms["continued_replay"]["budget"]["source_exposures"],ADAPT_STEPS*BATCH//2)
    def test_partition_disjoint_and_alias_rejected(self):
        self.assertTrue(validate_partition(DATA["source_fit"]+DATA["target_fit"],
                          DATA["source_audit"]+DATA["target_audit"]+DATA["review_panel"]))
        for key in ("duplicate_source_fit_label_alias","heldout_leak_alias","intentionally_contaminated_population",
                    "duplicate_source_exact_payload_new_provenance","heldout_exact_payload_new_provenance"):
            self.assertNotEqual(STUDY["partition_negative"][key],"unexpectedly_accepted")
    def test_duplicate_rows_change_score_without_learning(self):
        negative=STUDY["duplicate_metric_negative"]
        self.assertEqual(negative["base_rows"],negative["unique_episode_count"])
        self.assertGreater(negative["padded_rows"],negative["base_rows"])
        self.assertEqual(negative["weights_before"],negative["weights_after"])
        self.assertLess(negative["naive_duplicate_weighted_mae_ms"],negative["honest_mae_ms"])
        self.assertAlmostEqual(negative["honest_mae_ms"],negative["deduplicated_mae_ms"],places=12)
        self.assertEqual(negative["heldout_validation"],"duplicate_holdout_provenance")
    def test_leaked_panel_can_look_improved_without_audit_improvement(self):
        arms=STUDY["arms"]
        clean=arms["continued_target"]["metrics"];leak=arms["intentional_leak"]["metrics"]
        self.assertLess(leak["review_panel_mae_ms"],clean["review_panel_mae_ms"])
        self.assertGreater(leak["target_audit_mae_ms"],clean["target_audit_mae_ms"])
        self.assertEqual(arms["intentional_leak"]["gate"]["decision"],"Rejected")
        self.assertFalse(arms["intentional_leak"]["gate"]["data_integrity"])
    def test_source_replay_retention_comparison(self):
        arms=STUDY["arms"]
        # This is a declared hypothesis, not a rule. If falsified, report it.
        self.assertLess(arms["continued_replay"]["metrics"]["source_audit_mae_ms"],
                        arms["continued_target"]["metrics"]["source_audit_mae_ms"])
        self.assertTrue(arms["continued_replay"]["gate"]["source_retention"])
        self.assertFalse(arms["continued_target"]["gate"]["source_retention"])
    def test_total_compute_sensitivity_counts(self):
        for reference in STUDY["total_compute_sensitivity"].values():
            self.assertEqual(reference["fit"]["gradient_samples"],(OLD_STEPS+ADAPT_STEPS)*BATCH)
            self.assertEqual(reference["fit"]["steps"],OLD_STEPS+ADAPT_STEPS)
            self.assertEqual(reference["gate"]["authority"],"none")
    def test_no_model_selection_authority(self):
        for a in STUDY["arms"].values():
            self.assertEqual(a["gate"]["authority"],"none")

if __name__=="__main__":
    if "--json" in __import__("sys").argv:print(json.dumps(STUDY,indent=2,sort_keys=True))
    else:unittest.main(verbosity=2)
