"""Small deterministic optimizer persistence test, independent of LM quality."""
import tempfile
from pathlib import Path
import torch
import checkpoint

torch.set_num_threads(1)
torch.use_deterministic_algorithms(True)


def run(stop, pointer=None):
    torch.manual_seed(1731)
    param=torch.nn.Parameter(torch.tensor([0.25,-0.75]))
    optimizer=torch.optim.AdamW([param],lr=0.01)
    saved=checkpoint.read(torch,pointer,"tiny-test") if pointer else None
    start=0
    if saved:
        with torch.no_grad(): param.copy_(saved["values"])
        optimizer.load_state_dict(saved["optimizer"])
        torch.set_rng_state(saved["rng"])
        start=saved["step"]
    for step in range(start,stop):
        optimizer.zero_grad()
        (param @ torch.randn(2)).square().backward()
        optimizer.step()
        if pointer:
            checkpoint.save(torch,pointer,{"values":param.detach(),"optimizer":optimizer.state_dict(),
                "rng":torch.get_rng_state(),"step":step+1,"recipe":"tiny-test"})
    return param.detach().clone()


with tempfile.TemporaryDirectory() as tmp:
    pointer=Path(tmp)/"tiny.json"
    reference=run(6)
    run(3,pointer)
    (pointer.parent/"interrupted.pending").write_bytes(b"partial")
    assert torch.equal(reference,run(6,pointer))
    try: checkpoint.read(torch,pointer,"foreign")
    except ValueError: pass
    else: raise AssertionError("foreign recipe accepted")
    blob,=pointer.parent.glob("tiny.*.pt")
    blob.write_bytes(b"corrupted")
    try: checkpoint.read(torch,pointer,"tiny-test")
    except ValueError: pass
    else: raise AssertionError("corruption accepted")
print("AdamW resume: steps 3+3 equal uninterrupted 6, bitwise; interrupted staging, foreign recipe and corrupt blob checked")
