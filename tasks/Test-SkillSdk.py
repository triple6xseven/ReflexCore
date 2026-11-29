"""Validate both SDK profiles on an unlocked Windows desktop in a disposable root."""
from pathlib import Path
from copy import deepcopy
import importlib.util
import argparse
import json
import os
import re
import shutil
import statistics
import subprocess
import tempfile

spec = importlib.util.spec_from_file_location("admission_test", Path(__file__).with_name("Test-SkillAdmission.py"))
admission_test = importlib.util.module_from_spec(spec)
spec.loader.exec_module(admission_test)
EXE = admission_test.EXE
REPO = admission_test.REPO
PREVIEW = "examples.document-preview"
REGRESSION = "examples.document-regression"
PREVIEW_SKILL = "examples.saved-text-preview"
REVIEW_PROMPT = r"enter approve ([a-f0-9]{64}) within 180 seconds"
REUSE_PROMPT = r"Enter (run [a-f0-9]{64} [a-f0-9]{56}) to authorize"
REVOKE_PROMPT = r"Enter (revoke [a-f0-9]{64}) to revoke"


def cli(root, *args, **kw):
    return subprocess.run([str(EXE), "learning", *map(str, args)], cwd=root,
                          capture_output=True, text=True, timeout=10, **kw)


def sdk(root, bundle, action, *args, **kw):
    return cli(root, "sdk", action, bundle, *args, **kw)


def console(root, label, arguments, prompt, answer, expected, **kw):
    return admission_test.run(root, label, prompt, answer, expected,
                              arguments=["sdk", *map(str, arguments)], **kw)


def inspect(root, bundle, package_id, **kw):
    report = json.loads(sdk(root, bundle, "inspect", check=True, **kw).stdout)
    return next(row for row in report["packages"] if row["contract"]["package"]["id"] == package_id)


def rejected(result, reason):
    assert result.returncode and reason in result.stderr, result


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2), encoding="utf-8")


def verify_run(root, bundle, package_id, **kw):
    label = package_id.rsplit(".", 1)[1]
    output = console(root, f"reuse-{label}", ["reuse", bundle, package_id], REUSE_PROMPT,
                     lambda m: m[1], r'"outcome":"verified"', **kw)
    assert '"experience_recorded":true' in output, output
    if package_id == REGRESSION:
        assert '"negative_control":{' in output and '"outcome":"mismatch_rejected"' in output, output
    else:
        assert '"negative_control":' not in output, output


def qualification(root, bundle, options):
    baseline = json.loads(bundle.read_text(encoding="utf-8"))
    timings = []
    for _ in range(9):
        validated = json.loads(sdk(root, bundle, "validate", check=True).stdout)
        assert validated["state"] == "validated" and len(validated["packages"]) == 2
        timings.append(validated["validation_us"])
    print(json.dumps({"command": "validate-two-package-bundle", "samples": len(timings),
                      "internal_us_median": statistics.median(timings), "internal_us_max": max(timings)}))
    assert not (root / "data").exists(), "Read-only validation changed the installation"

    created = root / "created.json"
    from_example = deepcopy(baseline["packages"][0])
    from_example["id"] = "local.demo-package"
    from_example["skill"]["id"] = "local.demo-saved-text"
    write_json(created, dict(schema=baseline["schema"], packages=[from_example]))
    assert json.loads(sdk(root, created, "validate", check=True).stdout)["packages"][0]["binding_id"] == "sdk.local.demo-saved-text"

    corrupt = root / "corrupt.json"
    corrupt.write_text("{", encoding="utf-8")
    rejected(sdk(root, corrupt, "validate"), "Invalid SDK manifest")
    cycle = deepcopy(baseline)
    cycle["packages"][0]["dependencies"] = [{"id": REGRESSION, "version": 1}]
    write_json(corrupt, cycle)
    rejected(sdk(root, corrupt, "validate"), "dependency cycle")

    rejected(sdk(root, bundle, "reuse", PREVIEW, input="run fake\n"), "interactive operator console")
    rejected(sdk(root, bundle, "review", PREVIEW, input='{"outcome":"verified"}\n'), "interactive operator console")
    assert inspect(root, bundle, PREVIEW)["state"] == "validated"

    args = ["review", bundle, PREVIEW]
    console(root, "cancel-review", args, REVIEW_PROMPT, None, None)
    assert inspect(root, bundle, PREVIEW)["state"] == "validated"

    def check_review_seal(match):
        try:
            with bundle.open("r+b"):
                pass
        except PermissionError:
            return f"approve {match[1]}"
        raise AssertionError("The package was writable during immutable approval")

    preview = console(root, "review-preview", args, REVIEW_PROMPT, check_review_seal, r'"state":"admitted"')
    old_approval = "approve " + re.search(REVIEW_PROMPT, preview)[1]
    console(root, "duplicate-review", args, None, None, "already exists", expected_exit=1)
    args = ["review", bundle, REGRESSION]
    console(root, "replay-approval", args, REVIEW_PROMPT, lambda _: old_approval,
            "No decision for the exact proposal", expected_exit=1)
    console(root, "review-regression", args, REVIEW_PROMPT, lambda m: f"approve {m[1]}", r'"state":"admitted"')

    for key in (PREVIEW, REGRESSION):
        approved = inspect(root, bundle, key)
        assert approved["state"] == "admitted", approved
        assert approved["record"]["proposal"]["mismatching"]["outcome"] == "mismatch_rejected"
        assert approved["experience"]["compatible"]["sample_size"] == 0
        verify_run(root, bundle, key)
        remembered = inspect(root, bundle, key)
        assert remembered["experience"]["compatible"]["verified_matches"] == 1, remembered
        assert remembered == inspect(root, bundle, key)

    if options.studio:
        admission_test.studio_smoke(root, "-SkillSdkSmoke")

    if options.alternate_temp:
        with tempfile.TemporaryDirectory(prefix="ReflexSdkAlternate-", dir=options.alternate_temp) as temp:
            env = dict(os.environ, TEMP=temp, TMP=temp)
            isolated = inspect(root, bundle, PREVIEW, env=env)["experience"]
            assert isolated["compatible"]["sample_size"] == 0
            assert any(row["compatibility"] == "different_environment" for row in isolated["recent"])
            verify_run(root, bundle, PREVIEW, env=env)
            alternate = inspect(root, bundle, PREVIEW, env=env)["experience"]
            primary = inspect(root, bundle, PREVIEW)["experience"]
            assert primary["compatible"]["verified_matches"] == alternate["compatible"]["verified_matches"] == 1
            print(json.dumps({"command":"alternate-ntfs", "primary":primary["scope"]["environment"],
                              "alternate":alternate["scope"]["environment"]}))

    changed = deepcopy(baseline)
    changed["packages"][0]["skill"]["version"] = 2
    write_json(created, changed)
    changed_dependant = inspect(root, created, REGRESSION)
    assert changed_dependant["state"] == "incompatible"
    assert changed_dependant["experience"]["compatible"]["sample_size"] == 0
    console(root, "changed-dependency", ["reuse", created, REGRESSION], None, None,
            "Package or dependency contract changed", expected_exit=1)

    console(root, "cancel-run", ["reuse", bundle, PREVIEW], REUSE_PROMPT,
            lambda m: m[1], None, interrupt_running=True)
    recovery = admission_test.run(root, "recover", None, None, r'"interrupted_recovered":1')
    assert '"interrupted_recovered":1' in recovery
    memory = inspect(root, bundle, PREVIEW)["experience"]["compatible"]
    assert memory["interrupted"] == 1 and memory["verified_matches"] == 1, memory

    moved = bundle.with_name("offline.json")
    bundle.rename(moved)
    console(root, "missing-package", ["reuse", bundle, PREVIEW], None, None,
            "kind: NotFound", expected_exit=1)
    console(root, "revoke-preview", ["revoke", PREVIEW_SKILL], REVOKE_PROMPT,
            lambda m: m[1], r'"state":"revoked"')
    moved.rename(bundle)
    assert inspect(root, bundle, PREVIEW)["state"] == "revoked"
    console(root, "revoked-package", ["reuse", bundle, PREVIEW], None, None,
            "No admitted", expected_exit=1)
    assert inspect(root, bundle, PREVIEW)["experience"]["compatible"]["verified_matches"] == 1
    assert json.loads(cli(root, "admission", "inspect", check=True).stdout)["state"] == "vacant"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--studio", action="store_true")
    parser.add_argument("--alternate-temp", type=Path)
    options = parser.parse_args()
    assert EXE.is_file(), "Build the locked release first"
    with tempfile.TemporaryDirectory(prefix="ReflexSdkAcceptance-") as temporary:
        root = Path(temporary)
        (root / "tools").mkdir()
        fixture = Path("tools/ReflexCore-Fixture.ps1")
        shutil.copyfile(REPO / fixture, root / fixture)
        bundle = root / "skill-sdk.json"
        shutil.copyfile(REPO / "examples/skill-sdk.json", bundle)
        qualification(root, bundle, options)
    print("SDK lifecycle passed with live Windows readback and isolated test decisions.")


if __name__ == "__main__":
    main()
