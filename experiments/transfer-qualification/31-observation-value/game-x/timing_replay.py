"""Generated metadata-only controls; no capture, logging, worker, executor, or recovery."""
from dataclasses import dataclass, replace
import json

TICK_PER_MS = 10_000
def ms(amount):
    return amount * TICK_PER_MS

@dataclass(frozen=True)
class Attempt:
    capture: int
    entered: int                 # before UIs copy into the submitted buffer
    submit: int                  # after copy and before dispatch
    available: int | None        # after owner validates/disposes; local acceptance time
    worker_us: tuple[int, int, int] | None
    status: str
    frame: int
    ordinal: int
    session: int = 1
    generation: int = 1

def summarize(a, cutoff, stop=None):
    if min(a.capture,a.entered,a.submit,a.frame,a.ordinal,a.session,a.generation) <= 0 or not (
        a.capture <= a.entered <= a.submit <= cutoff):
        raise ValueError("not a pre-cutoff attempt on these owner-clock timestamps")
    if a.available is not None and a.available < a.submit:
        raise ValueError("inverted clock")
    if a.status not in {"observed","unknown"} or (a.worker_us is not None and (
        len(a.worker_us)!=3 or any(type(v)!=int or v<0 for v in a.worker_us))):
        raise ValueError("invalid input")
    if stop is not None and not a.submit <= stop <= cutoff:
        raise ValueError("out-of-scope stop event")
    # Only a synthetic admission accounting model. Do NOT report CPU/RAM from these fields.
    boundary = min(stop if stop is not None else cutoff,cutoff)
    if stop is not None and (a.available is None or a.available >= stop):
        state = "stopped"
    elif a.available is None or a.available > boundary:
        state = "pending"
    elif a.available-a.capture > ms(650):
        state = "expired"
    else:
        state = a.status
    finished = state not in {"pending","stopped"}
    until = a.available if finished else boundary
    return {"state":state,
            "request_wall_lower_100ns":until-a.entered,
            "request_wall_upper_100ns":until-a.entered if finished else None,
            "capture_age_at_delivery_100ns":a.available-a.capture if finished else None,
            "worker_reported_phase_us":list(a.worker_us) if finished and a.worker_us is not None else None,
            "cpu_us":None, "marginal_utility":None}

def run():
    # Nominal duplicate schedule: first enters at 215 ms; optional at 520 ms;
    # normal final opportunity at 1020 ms. Native frame IDs need NOT be dense.
    # Projection below is a single-flight *structural* counterexample, not the live scheduler.
    sample = Attempt(ms(500),ms(520),ms(524),ms(560),(3000,5000,1000),"observed",9,2)
    slow = replace(sample,available=ms(1030))
    cutoff = ms(1020)
    fast_view = summarize(sample,cutoff)
    slow_view = summarize(slow,cutoff)
    no_receipt = summarize(replace(slow,available=None,worker_us=None,status="unknown"),cutoff)
    assert fast_view["request_wall_upper_100ns"] == ms(40)
    assert slow_view == no_receipt and slow_view["request_wall_lower_100ns"] == ms(500)
    # Later arrivals cannot be seen earlier. Even when both return the same
    # scalar/stage durations, one occupied the only worker at the next opportunity.
    # Worker completion is not encoded by the returned phase durations or a delayed UI callback.
    # In THIS fixture the owner separately knows whether its task was complete at Update(t=1020).
    # If UI delivery alone is late but task.IsCompleted at Update, Finish may clear it immediately.
    fast_task_ready, slow_task_ready = ms(550), ms(1025)
    assert fast_task_ready <= sample.available and slow_task_ready <= slow.available
    assert fast_task_ready <= cutoff < slow_task_ready
    assert sum(sample.worker_us)==sum(slow.worker_us)==9000
    assert (sample.available<=cutoff)!=(slow.available<=cutoff)
    slow_later = summarize(slow,ms(1050))
    assert slow_later["request_wall_upper_100ns"]==ms(510) and slow_later["state"]=="observed"
    assert summarize(sample,sample.available)["state"]=="observed"
    assert summarize(replace(sample,available=sample.available+1),sample.available)["state"]=="pending"
    assert summarize(replace(sample,available=ms(1150)),ms(1200))["state"]=="observed"
    assert summarize(replace(sample,available=ms(1150)+1),ms(1200))["state"]=="expired"
    assert summarize(sample,ms(600),stop=sample.available)["state"]=="stopped"
    assert summarize(replace(sample,worker_us=None,status="unknown"),cutoff)["state"]=="unknown"
    for bad in [replace(sample,submit=ms(499)),replace(sample,available=ms(498)),replace(sample,frame=0),
                replace(sample,ordinal=0),replace(sample,worker_us=(-1,0,0))]:
        try:
            summarize(bad,cutoff)
        except ValueError:
            pass
        else:
            raise AssertionError("invalid record accepted")
    return {"fixture_only":True,"execution":False,"training":False,"real_sessions":0,
            "fast_at_cutoff":fast_view,"slow_at_cutoff":slow_view,"slow_after_cutoff":slow_later,
            "without_read_outcome_observed":False,"observed_followup_is_a_training_label":False}
if __name__=="__main__":
    print(json.dumps(run(),sort_keys=True,indent=2))
