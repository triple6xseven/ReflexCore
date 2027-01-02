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
        replay = request("replay")
        assert replay.returncode == 0 and replay.stdout == request("replay").stdout
        assert request("replay", "--persist").returncode != 0
        study = json.loads(replay.stdout)
        assert study["schema"] == "reflexcore.transfer-lab-replay.v1" and not study["activation"]
        assert "replay" not in report and study["scope"] == report["scope"]
        for key in ("panels", "arms", "training", "comparisons"):
            assert study[key] == report[key], f"original {key} changed during replay comparison"
        budget = study["replay"]["budget_per_adapted_arm"]
        assert budget["sample_presentations"] == report["training"]["target_transfer"]["sample_presentations"]
        batches = len(range(0, budget["rows_per_pass"], budget["batch_size"]))
        assert budget["optimizer_steps"] == budget["passes"] * batches
        for comparator in ("vs_transfer", "vs_repeated", "vs_frozen"):
            for name in ("target", "source"):
                p = study["replay"][comparator][name]
                assert p["wins"] + p["losses"] + p["ties"] == p["both_verified"]
                assert p["both_verified"] + p["a_only_verified"] + p["b_only_verified"] + p["neither_verified"] == panels[name + "_test"]["total"]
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



def run_risk(exe: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="reflex-transfer-risk-") as temporary:
        cwd = Path(temporary)
        profile = cwd / "profile"
        profile.mkdir()
        env = dict(os.environ, LOCALAPPDATA=str(profile))

        def request(*args):
            return subprocess.run([str(exe), "learning", "transfer-risk", *args],
                                  cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                  capture_output=True, timeout=90, check=False)

        first, second = request(), request()
        assert first.returncode == second.returncode == 0, first.stderr.decode(errors="replace")
        assert first.stdout == second.stdout, "nondeterministic paired-risk report"
        assert request("--persist").returncode != 0, "unexpected persistence path"
        r = json.loads(first.stdout)
        assert r["schema"] == "reflexcore.transfer-risk.v1"
        assert r["scope"] == "owned_synthetic_only" and r["activation"] is False and r["persistence"] is False
        assert r["risk_parameters"] == 254 and r["risk_epochs_per_fit"] == 32
        assert r["allocated_cases"] == 1728 and r["training_pair_cases_observed"] == 576
        assert r["raw_training"]["P2_train_only_cases"] == 576
        assert r["pair_resets"] == {"train":1152,"calibration":512,"validation":768,"final":768}
        assert r["source_risk_envelope"]["schema"] == "reflexcore.synthetic-pair-risk.v1"
        assert r["source_risk_envelope"]["bytes"] <= 16384
        assert {s["domain"] for s in r["target_studies"]} == {"DispatchBench","ProofBench"}
        assert {s["domain"] for s in r["final_reports"]} == {"DispatchBench","ProofBench"}
        for study in r["target_studies"]:
            assert study["source_risk_import_sha256"] == r["source_risk_checkpoint"]
            assert study["calibration_pairs"] == study["validation_pairs"] == 128
            incumbent = "fixed-heuristic-v1"
            cumulative = 0
            for index,wave in enumerate(study["waves"]):
                assert wave["wave"] == index and wave["prior_identity"] == incumbent
                t = wave["training"]
                assert t["total"] == 64 == t["changed"] + t["unchanged"]
                assert t["changed"] == t["verified_changed"] + t["changed_unknown"] + t["changed_interrupted"]
                assert t["independent_resets"] == t["total"] * 2
                cumulative += t["verified_changed"]
                assert wave["cumulative_verified_changed"] == cumulative
                assert wave["replay_fit"]["sample_presentations"] == wave["compute_repeat_fit"]["sample_presentations"]
                assert wave["scratch_fit"]["sample_presentations"] == wave["adapted_fit"]["sample_presentations"] == cumulative * 32
                cal=wave["calibration"]
                assert cal["total"] == 128 and len(cal["grid"]) == 9
                assert cal["paired"] + cal["unavailable"] == cal["total"]
                for rule in cal["grid"]:
                    if rule["eligible"]:
                        assert rule["selected_verified"] >= 16 and rule["candidate_only_stopped"] == 0
                        assert rule["conditional_mean_lift"] >= .02 and rule["conditional_bootstrap_95pct"][0] > 0
                eligible=[rule for rule in cal["grid"] if rule["eligible"]]
                if cal["chosen"] is None:
                    assert not eligible and not wave["promoted"]
                else:
                    assert cal["chosen"] == max(eligible,key=lambda x:x["full_panel_mean_lift"])["rule"]
                for metrics in wave["target_risk_metrics"].values():
                    assert metrics["verified_changed"] == metrics["candidate_only_stops"] + metrics["non_new_stops"]
                    assert metrics["verified_changed"] <= metrics["total_pairs"] - metrics["unchanged_attempted"]
                if wave["promoted"]:
                    assert wave["source_risk_noninferior"] and wave["risk_class_support"]
                    assert wave["raw_source_and_target_gate"]["accepted"]
                    incumbent=wave["challenger_identity"]
                assert wave["selected_identity"] == incumbent
            final=next(x for x in r["final_reports"] if x["domain"]==study["domain"])
            assert final["selected_identity"] == study["validation_selected_identity"] == incumbent
            for report in (final["baseline"],final["raw"],final["selective_candidate"],final["validation_selected"]):
                assert report["verified"] + report["unknown"] + report["interrupted"] == report["total"] == 128
            for metrics in final["target_risk_final"].values():
                assert metrics["verified_changed"] == metrics["candidate_only_stops"] + metrics["non_new_stops"]
        assert list(cwd.iterdir()) == [profile] and not list(profile.iterdir()), "risk lab changed local state"
        print("PASS: verified pair-risk training, conservative selection, unchanged live state;",
              hashlib.sha256(first.stdout).hexdigest())
        return r



def run_acquisition(exe: Path, parent: dict) -> None:
    with tempfile.TemporaryDirectory(prefix="reflex-transfer-acquisition-") as temporary:
        cwd = Path(temporary)
        profile = cwd / "profile"
        profile.mkdir()
        env = dict(os.environ, LOCALAPPDATA=str(profile))
        def request(*args):
            return subprocess.run([str(exe), "learning", "transfer-acquisition", *args],
                                  cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                  capture_output=True, timeout=120, check=False)
        first, second = request(), request()
        assert first.returncode == second.returncode == 0, first.stderr.decode(errors="replace")
        assert first.stdout == second.stdout, "nondeterministic acquisition report"
        assert request("--persist").returncode != 0, "unexpected persistence path"
        r = json.loads(first.stdout)
        assert r["schema"] == "reflexcore.transfer-acquisition.v1"
        assert r["scope"] == "owned_synthetic_only" and r["activation"] is r["persistence"] is r["promotion"] is False
        assert r["budget"]["target_training_pair_resets"] == 1152
        assert r["budget"]["target_holdout_pair_resets"] == 2048
        assert r["source"]["source_pairs"] == 192
        assert r["source"]["checkpoint"] == parent["source_risk_checkpoint"]
        assert r["source"]["raw"] == parent["source_raw_checkpoint"]
        assert [x["receipt_sha256"] for x in r["source"]["pair_train"]] == [x["training"]["receipt_sha256"] for x in parent["source_risk_fits"]]
        assert [d["raw_checkpoint"] for d in r["domains"]] == [d["raw_weights_sha256"] for d in parent["target_studies"]]
        assert {d["domain"] for d in r["domains"]} == {"AssemblyQueue", "ReceiptDesk"}
        all_panels = set()
        for domain in r["domains"]:
            h = domain["holdout"]
            assert h["pairs"] == h["verified_changed"] + h["unchanged"] + h["changed_unavailable"] == 512
            assert h["resets"] == 1024 and len(h["stages"]) == 3
            all_panels.add(h["panel_sha256"])
            seen = {"active": set(), "uniform": set()}
            assert len(domain["training_waves"]) == 3
            for wave, stage in zip(domain["training_waves"], h["stages"]):
                assert wave["pool"] == 256 and wave["eligible_changed"] >= 48
                all_panels.add(wave["pool_sha256"])
                for name in ("active", "uniform"):
                    arm = wave[name]
                    ids = set(arm["ids"])
                    assert len(ids) == len(arm["ids"]) == arm["pairs"] == 48
                    assert not ids & seen[name]
                    seen[name].update(ids)
                    assert arm["resets"] == 96 and arm["unchanged"] == 0
                    assert arm["verified_changed"] == arm["positive"] + arm["negative"]
                    assert arm["pairs"] == arm["verified_changed"] + arm["unknown"] + arm["interrupted"]
                    fit = wave[name + "_fit"]
                    assert fit["sample_presentations"] == 1536 and fit["optimizer_steps"] == 96
                    assert stage[name]["total"] == h["verified_changed"]
                assert wave["selected_overlap"] == len(set(wave["active"]["ids"]) & set(wave["uniform"]["ids"]))
                assert stage["active"]["prior_brier"] == stage["uniform"]["prior_brier"]
        assert len(all_panels) == 8
        assert list(cwd.iterdir()) == [profile] and not list(profile.iterdir()), "acquisition lab changed local state"
        print("PASS: matched acquisition, frozen independent holdout, unchanged live state;", hashlib.sha256(first.stdout).hexdigest())


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve(strict=True)
    run(exe)
    run_progression(exe)
    run_selective(exe)
    p3 = run_risk(exe)
    run_acquisition(exe, p3)
