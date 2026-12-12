"""Refresh the M7 review inputs without promoting scoped evidence to gate PASS.

Run after source/document freeze. This is an explicit review disposition, not an
automatic semantic verifier. release-gate independently checks evidence hashes.
"""
import hashlib
import importlib.util
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Each disposition follows the complete Annex F RG criterion, not a subset.
REVIEWS = [
 ("missing", "Complete same-candidate unit/property campaign on both platforms and mandatory-test quarantine review are not established.", ["M7-vt-windows-aggregate.json", "M7-vt-ontology.json", "M7-vt-linux-aggregate.json"]),
 ("missing", "All declared surface/platform conformance and zero-difference cross comparison are not established by scoped product smoke tests.", ["M7-ACCEPTANCE.md"]),
 ("missing", "Seven independently checked presets and the demo pass; all prescribed scenario diagnostic/snapshot parity cells are not certified.", ["M7-DEMO.md", "M7-release-examples-fixed.json"]),
 ("missing", "Scoped conversion/round-trip evidence exists; complete VT-PAR-04 through VT-PAR-06 campaign is not certified.", ["M7-ACCEPTANCE.md"]),
 ("missing", "Complete 39-specification Y/O and four-mode ET cell campaign is not certified; the fake-host demo is scoped evidence.", ["M7-DEMO.md"]),
 ("missing", "Latest nightly 45-fault campaign and release-candidate PR subset evidence are not complete.", ["M7-HANDOVER.md"]),
 ("missing", "Current regression corpus passes; seven dated clean nightly fuzz runs and open-finding review are not available.", ["M7-fuzz-regression.log"]),
 ("missing", "No complete zero-skip real-host nightly report within seven days is attached.", ["M7-HANDOVER.md"]),
 ("missing", "Both real hosts have not supplied measured demo-level probes on the release runner.", ["M7-DEMO.md"]),
 ("red", "trace-check --gate reports unresolved mandatory verification artifacts; this is internal verification debt.", ["M7-COVERAGE.json", "M7-trace-gate.log"]),
 ("missing", "Version-bound G0-01 through G0-19 results and required owner-approved change requests are not all closed.", ["M7-HANDOVER.md"]),
 ("missing", "Actual local pilot values and misses are reported; complete NFR-PERF-01 through 07 prescribed measurements/hardware qualification remain incomplete.", ["M7-PERFORMANCE.md", "M7-READER-PERFORMANCE.md"]),
 ("missing", "Local latest/pinned compatibility passes are scoped; complete published/pinned provenance and prescribed nightly matrix are not established.", ["M7-compatibility-results.json"]),
 ("red", "Schema and dependency checks pass, but the PHI099 documentation inspection has unresolved baseline wording findings; no complete green documentation-test verdict.", ["M7-schema-drift.log", "M7-dependency-audit.json", "M7-security-patches.json", "M7-COVERAGE-terminology.json"]),
 ("missing", "Complete passing ET/Y/O evidence for all 39 Appendix A rows is not certified by the inventory.", ["M7-COVERAGE.json"]),
 ("missing", "Scoped security regressions exist; complete candidate sentinel/network/fake-home audit evidence is not attached.", ["M7-ACCEPTANCE.md"]),
 ("missing", "Evaluation tasks, scorer and budget controls exist; actual candidate model/task/condition cells remain not_run.", ["M7-DEMO.md"]),
 ("missing", "Separate Windows/Linux suites passed, but complete platform-neutral vector result equivalence is not certified.", ["M7-vt-windows-aggregate.json", "M7-vt-linux-aggregate.json"]),
 ("missing", "Production feature guards and preset contracts pass; validate --reproduce for every prescribed scenario with the final release binaries is not complete.", ["M7-RELEASE.md"]),
 ("red", "Mandatory verification gaps and baseline Issues Found/change-review obligations remain open; no waiver or owner approval is inferred.", ["M7-COVERAGE.json", "M7-COVERAGE-CR-001.md", "M7-GOVERNANCE.md"]),
]


def stamped(path):
    file = ROOT / path
    return {"path": path, "sha256": hashlib.sha256(file.read_bytes()).hexdigest()}


def main():
    criteria_path = "docs/design/SRS-Annexes/F-verification-specification.md"
    criteria = dict(re.findall(r"^\| (RG-\d{2}) \| (.*?) \|", (ROOT / criteria_path).read_text(encoding="utf-8"), re.M))
    if set(criteria) != {f"RG-{i:02}" for i in range(1, 21)}:
        raise ValueError("Annex F must define exactly twenty release-gate criteria")
    spec = importlib.util.spec_from_file_location("distribution", ROOT / "tools/release/source-distribution.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    files = [stamped(path.relative_to(ROOT).as_posix()) for path in sorted(module.sources())]
    inventory = ROOT / "tracking/M7-release-source-inventory.json"
    inventory.write_text(json.dumps({"schema": "plugness.source-inventory/1", "scope": "Current deterministic source-distribution inputs; generated verdicts/logs and binaries are separate evidence.", "files": files}, indent=2) + "\n", encoding="utf-8", newline="\n")
    binding = stamped(inventory.relative_to(ROOT).as_posix())
    gates = [{"id": f"RG-{i:02}", "criterion": criteria[f"RG-{i:02}"], "state": state, "reason": reason,
              "verifier": "M7 explicit complete-scope review against Annex F release-gate table",
              "complete_scope": False, "source_inventory": binding,
              "evidence": [stamped("tracking/" + name) for name in evidence]}
             for i, (state, reason, evidence) in enumerate(REVIEWS, 1)]
    output = ROOT / "tracking/M7-release-gates.json"
    output.write_text(json.dumps({"schema": "plugness.release-gate/1", "review_date": "2026-12-02", "criteria_source": stamped(criteria_path), "gates": gates}, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps({"source_files": len(files), "gates": len(gates), "green": 0, "red": 3, "missing": 17}))


if __name__ == "__main__":
    main()
