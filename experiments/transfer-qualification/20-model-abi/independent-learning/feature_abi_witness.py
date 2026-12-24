#!/usr/bin/env python3
"""Actual compact gradient fit on synthetic benign file/record cost samples.
No real file timings, game, user data or production executor involved.
"""
from __future__ import annotations
from dataclasses import dataclass,asdict,replace
import argparse,hashlib,json,math,random,struct,unittest

# Fixed before executing the held-out evaluation. All costs are generated labels
# in synthetic ms, not real filesystem performance measurements.
TARGET_SCALE_MS=60.0
SRC_TRAIN=96
TGT_TRAIN=80
HELDOUT=64
SOURCE_EPOCHS=420
CANDIDATE_EPOCHS=600
LEARNING_RATE=0.15
RETENTION_TOLERANCE_MS=0.15
MIN_TARGET_GAIN_MS=0.25
MAX_TARGET_MAE_MS=0.65
SEEDS={"source_train":1761,"target_train":4811,"source_holdout":7381,"target_holdout":9803,"weights":611}

@dataclass(frozen=True)
class Feature:
    id:str
    unit:str
    semantics:str
    minimum:float
    maximum:float
    scaler:str="linear_minmax_v1"

ABI=(
    Feature("file_size","KiB","bytes of independently identified input, divided by 1024",0,256),
    Feature("record_count","count","number of existing records independently enumerated before action",0,96),
    Feature("stale_fraction","ratio","fraction of input records independently found stale, not attempted repairs",0,1),
    Feature("readback_count","count","required independently checked readback operations",0,16),
)
PERMUTATION=(3,0,2,1) # target adapter supplies reads, size, stale, records
TARGET_ABI=tuple(ABI[i] for i in PERMUTATION)

class Incompatible(ValueError):pass

def sha(data:bytes)->str:return hashlib.sha256(data).hexdigest()
def json_key(value)->str:return sha(json.dumps(value,sort_keys=True,separators=(",",":"),allow_nan=False).encode())
def abi_digest(features)->str:return json_key([asdict(f) for f in features])

def mapping(incoming:tuple[Feature,...],canonical=ABI)->tuple[int,...]:
    """Identity-based bijection; exact units, semantics and scaling required."""
    if len(incoming)!=len(canonical):raise Incompatible("feature_count")
    received={f.id:(i,f) for i,f in enumerate(incoming)}
    if len(received)!=len(incoming) or len({f.id for f in canonical})!=len(canonical):raise Incompatible("duplicate_id")
    indices=[]
    for feature in canonical:
        if feature.id not in received:raise Incompatible("missing_feature:"+feature.id)
        index,observed=received[feature.id]
        if observed.unit!=feature.unit:raise Incompatible("unit:"+feature.id)
        if observed.semantics!=feature.semantics:raise Incompatible("semantics:"+feature.id)
        if observed.scaler!=feature.scaler or observed.minimum!=feature.minimum or observed.maximum!=feature.maximum:
            raise Incompatible("scaler_or_bounds:"+feature.id)
        indices.append(index)
    return tuple(indices)

def normalize(feature:Feature,value:float)->float:
    if isinstance(value,bool) or not isinstance(value,(int,float)) or not math.isfinite(value):
        raise Incompatible("nonfinite_or_untyped:"+feature.id)
    if not feature.minimum<=value<=feature.maximum:raise Incompatible("out_of_bounds:"+feature.id)
    return (value-feature.minimum)/(feature.maximum-feature.minimum)

def encode(raw:tuple[float,...],incoming:tuple[Feature,...])->tuple[float,...]:
    if len(raw)!=len(incoming):raise Incompatible("input_width")
    index=mapping(incoming)
    return tuple(normalize(canonical,raw[at]) for canonical,at in zip(ABI,index))

def encode_naive(raw,incoming):
    """Deliberately wrong negative: normalize per incoming declaration, but feed
    positional vector directly to a model trained in canonical order."""
    return tuple(normalize(feature,value) for feature,value in zip(incoming,raw))

@dataclass(frozen=True)
class Sample:
    record_id:str
    canonical_raw:tuple[float,...]
    label_ms:float

def labels(raw,rng):
    # Hidden deterministic synthetic cost plus bounded seeded noise. Features
    # have intentionally unequal coefficients so position is consequential.
    x=encode(raw,ABI)
    return 2.0+20.0*x[0]+3.0*x[1]+18.0*x[2]+5.0*x[3]+rng.uniform(-0.09,0.09)

def make_split(name,count,distribution):
    rng=random.Random(SEEDS[name])
    data=[]
    for i in range(count):
        size=rng.randint(1,256)
        stale=rng.randint(0,100)/100
        if distribution=="source":
            # Correlation makes source-only training insufficient to separate
            # individual coefficients on the other adapter's distribution.
            records=max(1,min(96,round(size*96/256)))
            reads=max(0,min(16,round(stale*16)))
        else:
            records=rng.randint(1,96)
            reads=rng.randint(0,16)
        raw=(size,records,stale,reads)
        data.append(Sample(f"{name}:{i}",raw,labels(raw,rng)))
    return tuple(data)

DATA={
    "source_train":make_split("source_train",SRC_TRAIN,"source"),
    "target_train":make_split("target_train",TGT_TRAIN,"target"),
    "source_holdout":make_split("source_holdout",HELDOUT,"source"),
    "target_holdout":make_split("target_holdout",HELDOUT,"target"),
}

def presented(sample,incoming):
    by_id={feature.id:value for feature,value in zip(ABI,sample.canonical_raw)}
    return tuple(by_id[f.id] for f in incoming)

def make_rows(samples,incoming,naive=False):
    # Bind entire feature ABI exactly before any sample can reach fitting.
    if not naive:mapping(incoming)
    coder=encode_naive if naive else encode
    return tuple((coder(presented(s,incoming),incoming),s.label_ms/TARGET_SCALE_MS) for s in samples)

class Model:
    """Five trained f64 parameters: four weights, one bias."""
    def __init__(self,parameters=None):
        rng=random.Random(SEEDS["weights"])
        self.parameters=list(parameters if parameters is not None else (rng.uniform(-0.025,0.025) for _ in range(5)))
        self.updates=0
        self.abi=abi_digest(ABI)
    def clone(self):return Model(self.parameters)
    def digest(self):return sha(struct.pack("<5d",*self.parameters))
    def artifact_digest(self):return sha(bytes.fromhex(self.abi)+struct.pack("<5d",*self.parameters))
    def predict(self,features):
        if len(features)!=4:raise Incompatible("model_input_width")
        return self.parameters[4]+sum(self.parameters[i]*x for i,x in enumerate(features))
    def mse(self,rows):
        return sum((self.predict(features)-target)**2 for features,target in rows)/len(rows)
    def fit(self,rows,epochs):
        before=self.mse(rows);initial=self.digest()
        for _ in range(epochs):
            # Real full-batch gradient of mean squared regression error.
            grad=[0.0]*5
            for x,y in rows:
                e=self.predict(x)-y
                for i in range(4):grad[i]+=2.0*e*x[i]/len(rows)
                grad[4]+=2.0*e/len(rows)
            for i in range(5):
                self.parameters[i]-=LEARNING_RATE*grad[i]
            self.updates+=1
        return {"updates":epochs,"mse_before":before,"mse_after":self.mse(rows),
                "weight_sha_before":initial,"weight_sha_after":self.digest()}

def admit_fit(model,samples,incoming):
    # Mapping is checked and rows materialized before touching model parameters.
    before=model.digest();updates=model.updates
    try:
        if model.abi!=abi_digest(ABI):raise Incompatible("model_artifact_abi")
        rows=make_rows(samples,incoming)
    except Incompatible as fault:
        return {"status":"Refused","reason":str(fault),"updates":model.updates-updates,
                "same_weight_digest":model.digest()==before}
    return {"status":"Fitted",**model.fit(rows,CANDIDATE_EPOCHS)}

def mae(model,samples,incoming=ABI,naive=False):
    if model.abi!=abi_digest(ABI):raise Incompatible("model_artifact_abi")
    rows=make_rows(samples,incoming,naive)
    return sum(abs(model.predict(x)-y)*TARGET_SCALE_MS for x,y in rows)/len(rows)

def gate(old,candidate):
    old_source=mae(old,DATA["source_holdout"])
    new_source=mae(candidate,DATA["source_holdout"])
    old_target=mae(old,DATA["target_holdout"],TARGET_ABI)
    new_target=mae(candidate,DATA["target_holdout"],TARGET_ABI)
    retain=new_source<=old_source+RETENTION_TOLERANCE_MS
    improve=(old_target-new_target)>=MIN_TARGET_GAIN_MS
    absolute=new_target<=MAX_TARGET_MAE_MS
    return {"source_old_mae_ms":old_source,"source_candidate_mae_ms":new_source,
            "target_old_mae_ms":old_target,"target_candidate_mae_ms":new_target,
            "target_gain_ms":old_target-new_target,"retention_pass":retain,
            "improvement_pass":improve,"absolute_target_pass":absolute,
            "candidate_status":"AcceptedForSyntheticFixture" if retain and improve and absolute else "Rejected",
            "authority":"none"}

def one_study():
    old=Model()
    old_fit=old.fit(make_rows(DATA["source_train"],ABI),SOURCE_EPOCHS)
    source_replay=make_rows(DATA["source_train"],ABI)
    target_mapped=make_rows(DATA["target_train"],TARGET_ABI)
    candidate=old.clone()
    candidate_fit=candidate.fit(source_replay+target_mapped,CANDIDATE_EPOCHS)
    # Negative: deliberately bypass ABI and train on the target arrival order.
    # This is not a supported fit or intervention on any actual runtime.
    wrong=old.clone()
    wrong_fit=wrong.fit(make_rows(DATA["target_train"],TARGET_ABI,True),CANDIDATE_EPOCHS)
    sample=DATA["target_holdout"][0]
    canonical=encode(sample.canonical_raw,ABI)
    permuted=presented(sample,TARGET_ABI)
    recovered=encode(permuted,TARGET_ABI)
    naive=encode_naive(permuted,TARGET_ABI)
    old_naive=mae(old,DATA["target_holdout"],TARGET_ABI,True)
    old_mapping_drift=sum(abs(old.predict(encode(s.canonical_raw,ABI))-
                              old.predict(encode_naive(presented(s,TARGET_ABI),TARGET_ABI)))*TARGET_SCALE_MS
                          for s in DATA["target_holdout"])/len(DATA["target_holdout"])
    unit_drift=list(TARGET_ABI);at=next(i for i,f in enumerate(unit_drift) if f.id=="file_size")
    unit_drift[at]=replace(unit_drift[at],unit="bytes")
    semantic_drift=list(TARGET_ABI);at=next(i for i,f in enumerate(semantic_drift) if f.id=="stale_fraction")
    semantic_drift[at]=replace(semantic_drift[at],semantics="fraction of records where repair was attempted, not independently stale")
    scale_drift=list(TARGET_ABI);scale_drift[1]=replace(scale_drift[1],maximum=1024)
    refusals={}
    for name,features in (("unit",unit_drift),("semantic",semantic_drift),("scaler",scale_drift)):
       refusals[name]=admit_fit(old.clone(),DATA["target_train"],tuple(features))
    wrong_artifact=old.clone();wrong_artifact.abi=abi_digest(TARGET_ABI)
    refusals["model_artifact_abi"]=admit_fit(wrong_artifact,DATA["target_train"],TARGET_ABI)
    return {
     "source_fit":old_fit,"candidate_fit":candidate_fit,"wrong_order_fit":wrong_fit,
     "canonical_abi_sha":abi_digest(ABI),"permuted_declared_abi_sha":abi_digest(TARGET_ABI),
     "incoming_feature_ids":[f.id for f in TARGET_ABI],"explicit_mapping_canonical_to_incoming":list(mapping(TARGET_ABI)),
     "source_model_weight_sha":old.digest(),"candidate_weight_sha":candidate.digest(),"rejected_candidate_weight_sha":wrong.digest(),
     "source_model_artifact_sha":old.artifact_digest(),"candidate_artifact_sha":candidate.artifact_digest(),
     "source_weights":old.parameters,"candidate_weights":candidate.parameters,
     "old_target_naive_mae_ms":old_naive,"old_target_explicitly_mapped_mae_ms":mae(old,DATA["target_holdout"],TARGET_ABI),
     "old_canonical_vs_naive_prediction_drift_mae_ms":old_mapping_drift,
     "candidate_target_naive_mae_ms":mae(candidate,DATA["target_holdout"],TARGET_ABI,True),
     "wrong_trained_target_naive_mae_ms":mae(wrong,DATA["target_holdout"],TARGET_ABI,True),
     "canonical_features":[asdict(f) for f in ABI],
     "initial_metric_hypothesis":"old naive permutation would always worsen aggregate heldout MAE; first run falsified this (retained unchanged data and training), correct invariant is identical canonical predictions after explicit mapping",
     "sample_canonical_vector":canonical,"sample_recovered_vector":recovered,"sample_naive_vector":naive,
     "sample_canonical_prediction_ms":old.predict(canonical)*TARGET_SCALE_MS,
     "sample_mapped_prediction_ms":old.predict(recovered)*TARGET_SCALE_MS,
     "sample_naive_prediction_ms":old.predict(naive)*TARGET_SCALE_MS,
     "candidate_gate":gate(old,candidate),"wrong_order_gate":gate(old,wrong),
     "drift_refusal":refusals,
     "source_train_samples":SRC_TRAIN,"target_train_samples":TGT_TRAIN,"source_holdout_samples":HELDOUT,
     "target_holdout_samples":HELDOUT,"seed_map":SEEDS,
     "thresholds":{"retention_tolerance_ms":RETENTION_TOLERANCE_MS,"min_target_gain_ms":MIN_TARGET_GAIN_MS,"max_target_mae_ms":MAX_TARGET_MAE_MS},
     "scope":"synthetic generated benign cost labels; not measured filesystem latency or live skill",
    }

STUDY=one_study()

class Witness(unittest.TestCase):
    def test_training_real_updates(self):
       for field in ("source_fit","candidate_fit","wrong_order_fit"):
           fit=STUDY[field]
           self.assertGreater(fit["updates"],0)
           self.assertLess(fit["mse_after"],fit["mse_before"])
           self.assertNotEqual(fit["weight_sha_before"],fit["weight_sha_after"])
    def test_explicit_permutation_exact_mapping(self):
       self.assertNotEqual(STUDY["canonical_abi_sha"],STUDY["permuted_declared_abi_sha"])
       self.assertEqual(STUDY["explicit_mapping_canonical_to_incoming"],[1,3,2,0])
       for sample in DATA["target_holdout"]:
          a=encode(sample.canonical_raw,ABI)
          b=encode(presented(sample,TARGET_ABI),TARGET_ABI)
          self.assertEqual(a,b)
       self.assertEqual(STUDY["sample_canonical_prediction_ms"],STUDY["sample_mapped_prediction_ms"])
       # Correct mapping is an identity contract, not a promise of metric
       # improvement. The first run's aggregate MAE expectation was false;
       # keep the exact predeclared data and fit, and assert actual drift.
       self.assertGreater(STUDY["old_canonical_vs_naive_prediction_drift_mae_ms"],0.0)
       self.assertNotEqual(STUDY["sample_canonical_prediction_ms"],STUDY["sample_naive_prediction_ms"])
       self.assertGreater(STUDY["candidate_target_naive_mae_ms"],STUDY["candidate_gate"]["target_candidate_mae_ms"])
    def test_candidate_retains_source_and_improves_target(self):
       self.assertEqual(STUDY["candidate_gate"]["candidate_status"],"AcceptedForSyntheticFixture")
       self.assertTrue(STUDY["candidate_gate"]["retention_pass"])
       self.assertTrue(STUDY["candidate_gate"]["improvement_pass"])
       self.assertTrue(STUDY["candidate_gate"]["absolute_target_pass"])
       self.assertEqual(STUDY["candidate_gate"]["authority"],"none")
    def test_wrong_order_trained_candidate_rejected(self):
       self.assertNotEqual(STUDY["rejected_candidate_weight_sha"],STUDY["source_model_weight_sha"])
       self.assertEqual(STUDY["wrong_order_gate"]["candidate_status"],"Rejected")
       self.assertFalse(STUDY["wrong_order_gate"]["retention_pass"])
    def test_semantic_unit_and_scaler_drift_refused_no_updates(self):
       for kind in ("semantic","unit","scaler","model_artifact_abi"):
          result=STUDY["drift_refusal"][kind]
          self.assertEqual(result["status"],"Refused")
          self.assertEqual(result["updates"],0)
          self.assertTrue(result["same_weight_digest"])
    def test_duplicate_missing_untyped_and_bounds_refused(self):
       with self.assertRaises(Incompatible):mapping((ABI[0],ABI[0],ABI[2],ABI[3]))
       with self.assertRaises(Incompatible):mapping(ABI[:-1])
       for invalid in (float("nan"),float("inf"),True,257,-1,"42"):
          with self.assertRaises(Incompatible):encode((invalid,2,0.1,1),ABI)
    def test_wrong_order_fit_can_look_good_under_wrong_order_evaluation(self):
       self.assertLess(STUDY["wrong_trained_target_naive_mae_ms"],MAX_TARGET_MAE_MS)
       self.assertEqual(STUDY["wrong_order_gate"]["candidate_status"],"Rejected")
       self.assertFalse(STUDY["wrong_order_gate"]["retention_pass"])
    def test_training_and_holdout_namespace_disjoint(self):
       ids={name:{sample.record_id for sample in rows} for name,rows in DATA.items()}
       names=list(ids)
       for i,a in enumerate(names):
          for b in names[i+1:]:self.assertFalse(ids[a]&ids[b])
       self.assertEqual(STUDY["source_fit"]["updates"],SOURCE_EPOCHS)
       self.assertEqual(STUDY["candidate_fit"]["updates"],CANDIDATE_EPOCHS)

if __name__=="__main__":
    if "--json" in __import__("sys").argv:
        print(json.dumps(STUDY,indent=2,sort_keys=True))
    else:unittest.main(verbosity=2)
