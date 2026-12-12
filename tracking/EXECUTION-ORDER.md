# Execution order after the WBS audit

Status: operational interpretation proposed by the audit and adopted for the
authorized implementation work. This document does not edit `WBS.md`, change
requirement IDs, waive acceptance tests, or certify a milestone. All new
implementation artifacts remain under `Implement/`.

## Why readiness and final acceptance are separate

WBS section 7 says every predecessor is finish-to-start (line 621), while its
milestone table places the shared foundation at M0 and real frontends at M1 and
M1b (lines 609–611). The declared predecessor graph may be acyclic, but some
acceptance criteria implicitly require their own successors:

| WBS item | Early deliverable needed by successors | Acceptance that requires later work |
| --- | --- | --- |
| 2.3 Frontend protocol contract | Versioned protocol/schema used by the core and frontend implementations | Both real frontends implement the same protocol (line 368), although 4.11 and 5.10 depend on 2.3 (lines 432, 449). |
| 3.3 Frontend client | Protocol client, process boundary, lock checks and executable fake-frontend tests | Every method exercised against both real frontends (line 385), although 4.1 and 5.3 depend on 3.3 (lines 422, 442). |
| 3.9.6 API facade and operation parity | Common operation contract and implementation entry point | Equality across library, CLI, hook and daemon (line 414), although the library depends on 3.9.6 and belongs to M4 (line 412). |

Requiring all those final acceptance results before any successor implementation
would prevent the successor implementations that produce the results. The
operational distinction is therefore:

- **Ready for a named successor:** the predecessor's interfaces and behavior
  actually consumed by that successor have concrete implementation and targeted
  verification evidence. Record the evidence and the remaining acceptance work.
- **Accepted work package:** every original deliverable and acceptance criterion
  is satisfied, including real-frontend, cross-platform and integration results.
  Only this state permits a completion claim in the WBS status report.

This is an explicit interpretation of the conflicting scheduling and acceptance
clauses, not a claim that the literal finish-to-start wording has already been
satisfied. It is not a blanket permission to skip unrelated predecessors. Keep
the original final acceptance obligations attached to their original WBS codes;
do not replace real-frontend tests with a fake or all-mode tests with CLI tests.
Likewise, the shared frontend criterion that scenarios compile to expected IR
remains a full-pipeline obligation even while parser and loader readiness are
verified separately during construction.

## M0 readiness evidence to establish and retain

The audit checkpoint was 960 ordinary Rust tests. That count is local regression
evidence, not a package acceptance count or coverage of the 1,968 specified test
cases. No M0 or later milestone was certified at that checkpoint. Use the current
`WBS-STATUS.md` and `PROGRESS.md` for subsequent evidence.

| WBS | Readiness evidence needed | Acceptance still required |
| --- | --- | --- |
| 1.4 | Explicit project locations under `Implement/`, build commands, declared toolchain/dependencies and test environment | Three repository deliverables, licenses, Windows and Linux builds/runners, real-host access and measurement rig |
| 2.1–2.3 | Stable source requirements, shared IR/protocol versions and schemas, documented diagnostics; changes traced to their source | Required reviews and the real implementations' common-version verification |
| 2.4, 7.1.2–7.1.3 | Versioned expected IR/diagnostic fixtures and runnable fake-frontend/client checks for the next slice | Complete growing corpus and the prescribed runners, including real frontends and other modes |
| 2.6 | Explicit version/compatibility rules usable by the client and new frontends | Readable compatibility matrix and the actual nightly cross-repository check |
| 3.1–3.2.4 | Reusable types, canonicalization, diagnostics, schema/reference validation and defaults needed by the frontend | All package-specific vectors and Windows/Linux parity, not merely selected examples |
| 3.3 | Real client-to-fake-process protocol verification, negative protocol/lock/timeout cases, fixed protocol version | Every method against both completed real frontends |
| 3.9.6 | Common facade contract; implemented operations reachable through the same core entry points | The original library/CLI/hook/daemon parity vectors as each surface becomes available |
| 7.1.4 | Repeatable local checks and visible CI definitions/results where available | The WBS Windows/Linux and nightly-job acceptance; local checks alone are insufficient |

These rows are an evidence checklist, not completed checkboxes. Before a slice
uses a listed interface, inspect its current source and focused tests. Fix a
missing or incompatible prerequisite in that slice. Record unsupported platform,
review, real-host or integration evidence as open; do not manufacture a passing
gate to allow a completion claim.

## Current priority correction: actionable M0 work first

Following the user clarification, first close currently actionable 3.1, 3.2 and 3.3 verification gaps and M0 common artifacts. Keep successor-dependent integration and unavailable environment execution explicitly open. The existing 4.1 parser is retained; expansion resumes after this prerequisite work. The subsequent frontend priority is **WBS 4.1**, in the product frontend location
`Implement/plugness-iac/`. Existing core YAML readers may supply reusable ideas or
libraries, but do not count as the frontend deliverable. First record the IR and
protocol readiness evidence consumed from 2.2, 2.3, 3.2 and 3.3; then implement
and verify the syntax slice against the 17 `YF-SYN` requirements. Required parser
behavior includes source positions, duplicate-key/alias/tag/merge-key rejection
and the specified size, depth and node bounds. Its corpus and adverse cases must
remain part of the frontend tests.

Continue through the M1 subset using the dictionary dependencies:

| Priority / branch | WBS | Dependency and required result |
| --- | --- | --- |
| 1 | 4.1 | Shared frontend-client contract readiness (3.3); strict syntax parser and positioned failures |
| 2 | 4.2 | 4.1 syntax readiness; entry discovery, includes, containment, cycles and multi-document loading |
| 3 | 4.3 | 4.2 and 3.2.1; envelope/surface validation and diagnostics |
| Parallel after 4.2 | 4.9 | Positioned diagnostics and origin handling, carried through later transformations |
| Parallel after 4.3 | 4.5 | Five-layer merge, append/prepend, limits and origins |
| After 4.5 | 4.6 | Rules shorthand compiled into the prescribed IR resources |
| Parallel after 4.3 | 4.7 | Brief templates and their values/required-field rules |
| Parallel after 4.3 and 2.5 | 4.4 | Packs/presets and lock/show/eject behavior; do not substitute example packs for the complete table |
| Start after 4.1 and protocol readiness | 4.11 | Product protocol server; complete its acceptance only after the required compile pipeline, determinism, corpus and fuzz obligations are covered |

M1 acceptance requires the original set **2.5, 4.1–4.7, 4.9 and 4.11** from WBS
line 610. It includes real YAML-frontend-to-core integration and expected IR or
diagnostics, not just a parser test pass. Keep 4.8 and 4.10 in their M3 window
unless a narrowly identified prerequisite requires earlier preparatory work.

## Ontology branch and permitted parallel work

Ontology need not wait for every YAML implementation detail. After the relevant
shared contracts are ready, work can proceed independently under
`Implement/plugness-onto/`, with exclusive file ownership when using subagents:

- 5.1 vocabulary depends on 2.2; 5.2 shapes follows 5.1.
- 5.3 Turtle syntax/imports depends on the 3.3 frontend-client contract.
- 5.6 projection follows 5.2 and 3.2.1.
- 5.8 profiles follows 5.6 and the shared pack table 2.5.
- 5.10 diagnostics/protocol follows 5.3 and 2.3; its full acceptance needs the
  actual projection path and required test obligations.

Those are the M1b frontend items in WBS line 611. Inference/grounding/invariants
(5.4, 5.5, 5.7) stay in M6 and full export/parity (5.9) in M3. The required
frontend-library spikes are tracked with 7.3.5; an available library or successful
import does not stand in for its required gate results.

WBS lines 632 and 638 permit frontend work, core 3.4–3.5, test infrastructure and
spikes to run in parallel after M0. Under the explicit interpretation above,
construction uses recorded prerequisite readiness; this does not assert that
literal M0 acceptance has passed. There is no blanket rule that the entire YAML
and ontology products must finish before any M2 core work. Parallelism must still
respect each work package's actual prerequisite and the gate requirements below.

## Return to M2 through its prerequisites

Preserve the existing implementation and its regression tests. Its useful M2,
M4 and M5 code is advance work, not evidence that preceding work packages are
accepted. New expansion work should not displace the missing frontend products
or the earliest unmet prerequisite merely because a later component is already
easy to extend.

For the single-session path, track this order explicitly:

1. Complete the necessary 3.2 foundations and 3.5.1 storage before accepting
   3.4 decision processing (WBS line 386).
2. Finish the required backend, Ledger, Artifact Store and Trail paths from
   3.5.2 and 3.6.4/3.6.5.2, with their package-specific tests.
3. Implement and verify 3.7.1 start/attach/end, including every start step's
   failure and cleanup path. It depends on 3.4 and 3.6.4 (line 398).
4. Then close 3.7.2 turn orchestration and 3.8.1/3.8.2 host adapters against
   their original prerequisites and acceptance (lines 399, 403–404).

WBS line 629 requires the applicable first-session gates before dependent M2
work: G0-01 to G0-03, G0-05, G0-06, G0-08, G0-12 to G0-14, G0-17 and G0-19.
Keep measured results or the prescribed CR/closure disposition in the gate
register. Synthetic-child tests and exported protocol schemas are useful
implementation evidence, but do not pass actual-host gates. Code can remain
explicitly preparatory while those results are unavailable; do not call the
dependent host path accepted or production-ready.

## Reporting and completion rules

- Report the exact WBS slice, implemented behavior, validation and open
  acceptance obligations. Distinguish readiness, implementation and acceptance.
- Do not report a continuous completed range such as “1 through 3.7.” Do not
  infer a completion percentage from source files or the number of tests.
- Preserve the full original acceptance tests, requirements and deliverables
  when scheduling an obligation later than its early contract readiness.
- Record deliberate deviations and their rationale in `PROGRESS.md`; update
  current scope in `WBS-STATUS.md`. This order document is not itself proof that
  any prerequisite or gate passed.
- Revisit the original WBS scheduling wording through its change-control
  process if formal milestone certification is needed. Until reconciled, do not
  claim literal M0 completion while its real-frontend/all-mode acceptance is open.
