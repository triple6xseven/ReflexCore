"""Qualify the real, isolated transfer-lab CLI rather than promote a model."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def run(exe: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="reflex-transfer-lab-") as temporary:
        cwd = Path(temporary)
        profile = cwd / "profile"
        profile.mkdir()
        env = dict(os.environ, LOCALAPPDATA=str(profile))
        def request(*args):
            return subprocess.run([str(exe), "learning", "transfer-lab", *args],
                                  cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                  capture_output=True, timeout=30, check=False)
        first = request()
        assert first.returncode == 0, first.stderr.decode(errors="replace")
        second = request()
        assert second.returncode == 0 and first.stdout == second.stdout, "nondeterministic report"
        assert request("--persist").returncode != 0, "unexpected persistence path"
        report = json.loads(first.stdout)
        assert report["schema"] == "reflexcore.transfer-lab.v1"
        assert report["scope"] == "synthetic_only" and report["activation"] is False
        assert report["model"]["parameters"] == 160 and report["model"]["weight_bytes"] == 640
        panels = report["panels"]
        assert {k: v["total"] for k,v in panels.items()} == {"source_train":256,"source_test":128,"target_adapt":32,"target_test":128}
        ids = [i for panel in panels.values() for i in panel["case_ids"]]
        assert len(ids) == len(set(ids)) == 544
        for arm in report["arms"].values():
            for panel in ("source_test", "target_test"):
                observed = arm[panel]
                assert observed["case_ids_sha256"] == panels[panel]["case_ids_sha256"]
                assert observed["verified"] + observed["unknown"] + observed["interrupted"] == observed["total"]
        pair = report["comparisons"]["target_transfer_vs_scratch"]
        assert pair["wins"] + pair["losses"] + pair["ties"] == pair["both_verified"]
        assert pair["both_verified"] + pair["a_only_verified"] + pair["b_only_verified"] + pair["neither_verified"] == pair["total"]
        assert list(cwd.iterdir()) == [profile] and not list(profile.iterdir()), "lab changed local state"
        print("PASS: deterministic isolated synthetic transfer report, no activation or persistence;", hashlib.sha256(first.stdout).hexdigest())



def run_progression(exe: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="reflex-transfer-progress-") as temporary:
        cwd = Path(temporary)
        profile = cwd / "profile"
        profile.mkdir()
        env = dict(os.environ, LOCALAPPDATA=str(profile))

        def request(*args):
            return subprocess.run([str(exe), "learning", "transfer-progress", *args],
                                  cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                  capture_output=True, timeout=60, check=False)

        first, second = request(), request()
        assert first.returncode == second.returncode == 0, first.stderr.decode(errors="replace")
        assert first.stdout == second.stdout, "nondeterministic progression report"
        assert request("--persist").returncode != 0, "unexpected persistence path"
        r = json.loads(first.stdout)
        assert r["schema"] == "reflexcore.transfer-progression.v1"
        assert r["scope"] == "owned_synthetic_only" and r["activation"] is False and r["persistence"] is False
        assert r["training_cases_observed"] == 576 and r["waves"] == 3 and r["epochs_per_fit"] == 24
        assert r["model_parameters"] == 160 and len(r["source_fits"]) == 3
        assert {s["domain"] for s in r["target_validation_studies"]} == {"QueueLab", "AgentWorkflow"}
        assert {s["domain"] for s in r["independent_final_reports"]} == {"QueueLab", "AgentWorkflow"}
        envelope_ids = set()
        for study in r["target_validation_studies"]:
            imported = study["source_artifact_import"]
            assert imported["schema"] == "reflexcore.synthetic-score-transfer.v1"
            assert imported["weights_sha256"] == r["source_checkpoint"] and imported["byte_size"] <= 8192
            envelope_ids.add(imported["envelope_sha256"])
            incumbent = "fixed-heuristic-v1"
            cumulative = 0
            for index, wave in enumerate(study["waves"]):
                assert wave["wave"] == index and wave["prior_identity"] == incumbent
                evidence = wave["training"]
                assert evidence["total"] == 64 == evidence["verified"] + evidence["unknown"] + evidence["interrupted"]
                cumulative += evidence["verified"]
                assert cumulative == wave["cumulative_verified"]
                assert wave["source_replay_presentations"] == cumulative * 24
                assert wave["replay_fit"]["sample_presentations"] == wave["compute_repeat_fit"]["sample_presentations"]
                assert wave["scratch_fit"]["sample_presentations"] == wave["adapted_fit"]["sample_presentations"] == cumulative * 24
                for domain in ("target", "source"):
                    gate = wave["gate"][domain]
                    assert gate["paired"] + gate["unavailable"] == gate["total"] == 128
                if wave["gate"]["accepted"]:
                    incumbent = wave["candidate_identity"]
                    assert wave["gate"]["target"]["candidate_only_stopped"] == 0
                    assert wave["gate"]["source"]["candidate_only_stopped"] == 0
                assert wave["selected_identity"] == incumbent
            assert study["validation_selected_identity"] == incumbent
            final = next(x for x in r["independent_final_reports"] if x["domain"] == study["domain"])
            assert final["arms"]["validation_selected"]["identity"] == incumbent
            assert set(final["arms"]) == {"heuristic", "untrained", "frozen_source", "scratch",
                                          "source_adapted", "source_compute_target_repeat", "source_replay", "validation_selected"}
            panel_digests = set()
            for arm in final["arms"].values():
                observed = arm["target"]
                panel_digests.add(observed["panel_sha256"])
                assert observed["verified"] + observed["unknown"] + observed["interrupted"] == observed["total"] == 128
                paired = arm["target_vs_heuristic"]
                assert paired["paired_verified"] + paired["unavailable"] == 128
                assert paired["wins"] + paired["losses"] + paired["ties"] == paired["paired_verified"]
                assert arm["source"]["panel_sha256"] == r["source_final"]["panel_sha256"]
            assert len(panel_digests) == 1
        assert len(envelope_ids) == 1
        assert list(cwd.iterdir()) == [profile] and not list(profile.iterdir()), "progression changed local state"
        print("PASS: verified synthetic skill exchange, progression and independent final reports; no activation or persistence;",
              hashlib.sha256(first.stdout).hexdigest())



def run_selective(exe: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="reflex-transfer-selective-") as temporary:
        cwd = Path(temporary)
        profile = cwd / "profile"
        profile.mkdir()
        env = dict(os.environ, LOCALAPPDATA=str(profile))

        def request(*args):
            return subprocess.run([str(exe), "learning", "transfer-selective", *args],
                                  cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                  capture_output=True, timeout=60, check=False)

        first, second = request(), request()
        assert first.returncode == second.returncode == 0, first.stderr.decode(errors="replace")
        assert first.stdout == second.stdout, "nondeterministic selective report"
        assert request("--persist").returncode != 0, "unexpected persistence path"
        r = json.loads(first.stdout)
        assert r["schema"] == "reflexcore.transfer-selective.v1"
        assert r["scope"] == "owned_synthetic_only" and r["activation"] is False and r["persistence"] is False
        assert r["allocated_cases"] == 1728 and r["training_cases_observed"] == 576
        assert r["source_calibration_reserved_not_used"]["total"] == 128
        assert r["calibration_independent_resets"] == 1536
        assert {s["domain"] for s in r["target_validation_studies"]} == {"DispatchQueue", "VerifiedWorkflow"}
        assert {s["domain"] for s in r["independent_final_reports"]} == {"DispatchQueue", "VerifiedWorkflow"}
        envelopes = set()
        for study in r["target_validation_studies"]:
            imported = study["source_artifact_import"]
            assert imported["schema"] == "reflexcore.synthetic-score-transfer.v1"
            assert imported["weights_sha256"] == r["source_checkpoint"] and imported["byte_size"] <= 8192
            envelopes.add(imported["envelope_sha256"])
            incumbent = "fixed-heuristic-v1"
            for wave in study["waves"]:
                assert wave["prior_identity"] == incumbent
                info = wave["calibration_evidence"]
                assert info["attempted_pairs"] == 128 and info["independent_resets"] == 256
                assert info["verified_pairs"] + info["unknown_pairs"] + info["interrupted_pairs"] == 128
                cal = wave["calibration"]
                assert cal["total"] == 128 and len(cal["grid"]) == 6
                assert cal["paired"] + cal["unavailable"] == cal["total"]
                assert cal["changed"] == info["changed_attempted"]
                for rule in cal["grid"]:
                    assert rule["selected_verified"] + rule["selected_unavailable"] == rule["selected_changed"]
                    if rule["eligible"]:
                        assert rule["selected_verified"] >= 16
                        assert rule["conditional_mean_lift"] >= .02
                        assert rule["conditional_bootstrap_95pct"][0] > 0
                        assert rule["candidate_only_stopped"] == 0
                eligible = [rule for rule in cal["grid"] if rule["eligible"]]
                if cal["chosen"] is None:
                    assert not eligible and not wave["promoted"]
                else:
                    best = max(eligible, key=lambda rule: rule["full_panel_mean_lift"])
                    assert cal["chosen"] == best["rule"]
                assert wave["replay_fit"]["sample_presentations"] == wave["compute_repeat_fit"]["sample_presentations"]
                assert wave["promoted"] == (cal["chosen"] is not None and wave["gate"]["accepted"])
                if wave["promoted"]:
                    incumbent = wave["candidate_identity"]
                    assert wave["gate"]["target"]["candidate_only_stopped"] == 0
                    assert wave["gate"]["source"]["candidate_only_stopped"] == 0
                assert wave["selected_identity"] == incumbent
            final = next(x for x in r["independent_final_reports"] if x["domain"] == study["domain"])
            assert study["validation_selected_identity"] == incumbent == final["arms"]["validation_selected"]["identity"]
            for reported in final["arms"].values():
                assert reported["target"]["total"] == 128
                assert reported["target"]["verified"] + reported["target"]["unknown"] + reported["target"]["interrupted"] == 128
                assert reported["source"]["panel_sha256"] == r["source_final"]["panel_sha256"]
            assert len({arm["target"]["panel_sha256"] for arm in final["arms"].values()}) == 1
        assert len(envelopes) == 1
        assert list(cwd.iterdir()) == [profile] and not list(profile.iterdir()), "selective lab changed local state"
        print("PASS: fixed-grid selective calibration, independent final panels, no activation or persistence;",
              hashlib.sha256(first.stdout).hexdigest())


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve(strict=True)
    run(exe)
    run_progression(exe)
    run_selective(exe)
