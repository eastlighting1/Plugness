# Plugness Test Cases

| Item | Value |
| --- | --- |
| Document ID | PLG-TCS-001 |
| Version | 1.0 |
| Date | 2026-11-05 |
| Companion to | `Test-Scenarios.md` (PLG-TSC-001) |
| Test basis | `docs/design/SRS.md` (PLG-SRS-001) with its annexes, `docs/design/Philosophy.md` (PLG-PHI-001), `docs/design/Glossary.md` (PLG-GLO-001) |
| Document type | Test Case Specification (with test procedure steps) |
| Language | English |

## 1 Introduction

### 1.1 Purpose

This document specifies the **test cases** of Plugness. A test case gives the inputs, the steps, and the expected results that show whether one requirement, or one aspect of it, is met. The test scenarios that group the cases, with their objectives, techniques, and priorities, are in `Test-Scenarios.md`. Read that document first: its Sections 1 to 6 apply to this document too (standards followed, test basis, levels, environments, priorities, entry and exit criteria, identifiers, techniques, and rules for good tests).

### 1.2 Standards followed

The test case fields follow the content outline of the Test Case Specification of ISO/IEC/IEEE 29119-3: identifier, objective, priority, traceability, preconditions, inputs, expected results, environmental needs, special procedural requirements, and inter-case dependencies. The step list is the content of a test procedure. The document follows IEEE 829-2008 where its element names agree. No formal conformance is claimed (see `Test-Scenarios.md`, Section 1.3).

### 1.3 How the cases are organized

Cases are in area parts, one file per area, in `Implement/docs/development/testing/cases/`. The area parts and the scenario parts have the same area codes (`CFG`, `SCH`, `PRM`, `YML`, `ONT`, `INT`, `BND`, `SPC`, `EXE`, `INF`, `OBS`, `HST`, `NFR`, `PHI`). Inside a part, the cases are grouped under their scenario.

## 2 Test Case Fields

Each case is one table row. A table is written per scenario, under a heading `### TS-<AREA>-<nn> <title>`. The columns are:

| Column | Meaning |
| --- | --- |
| ID | `TC-<AREA>-<nnn>`, unique, three digits, contiguous within the area part. |
| Title | A short title that states the condition and the expected outcome. |
| Trace | The requirement IDs the case verifies (`FR-`, `NFR-`, `EI-`, `DR-`, `RS-`, `IR-`, `CHK-`, `IF-`, `YF-`, `OF-`, `RT-`), the Philosophy belief (`B1`–`B13`) and Glossary entries (`GLO 4.x.y`) where a distinction is tested, and error codes (`PLG-nnnn`). |
| Pri | P1, P2, P3. A case inherits the priority of its scenario unless it is raised. |
| Technique | One technique name from `Test-Scenarios.md` Section 5.4, and the coverage item it produces (for example "BVA: timeout 2000 ms"). |
| Preconditions | The state that must hold before step 1: configuration files, snapshot, session state, host state, fixtures. Concrete values. |
| Test data | The inputs, with concrete values (file contents, JSON, argument lists, environment). Short data is written inline in backticks. Longer data is named by an Annex F fixture or scenario (`SC-…`). |
| Steps | Numbered steps separated by `<br>`. Each step is an action the tester or the harness performs: a command, a call, an injected fault. |
| Expected results | The observable results, separated by `<br>`, in the order of the steps. Each result is checkable: an exit code, a decision value and reason, an error code and message fragment, a file content, a record in the Trail or Ledger, a state, or a measured value with its limit. A last item `Post:` states the state after the case and any cleanup. |
| Exec | How the case runs: `A` automated, `M` manual (inspection or demonstration), `H` real host (ENV-3 or ENV-4, nightly). Followed by the environment if it is not the default (ENV-1, ENV-2), and the tag `GATE G0-nn` if a gate is needed. |

Rules of writing:

1. A case has **one purpose**. A case may have several checks, but all check the same behavior.
2. Inputs and expected results use **concrete values**, not "a valid file" or "an error". Use the values and codes of the SRS annexes (for example `PLG-6002`, `hooks.timeout: 2s`).
3. A case does not depend on another case. If it must, the dependency is stated in Preconditions as `After TC-…` and the cases are run in that order.
4. The expected result of a denial names the decision (`deny`), the reason, and the record written to the Trail.
5. In a table cell, a pipe is written `\|`, a line break `<br>`, and a code span is in backticks.
6. A case that checks a limit gives the value on the boundary and the value beyond it.
7. A case that needs an unverified host fact carries `GATE G0-nn` and says which closure plan it checks when there are several.

## 3 Test Data and Environments

- Environments are ENV-1 to ENV-5 as defined in `Test-Scenarios.md` Section 3.2.
- Fixtures: the project fixtures, fake hosts, fake frontend, and conformance vectors of the verification annex (Annex F, Sections 2 and 3) are used by name. A fixture is not redefined here.
- Time: the decision function receives the clock as input (SRS CON-7). Cases that need time give a clock value, not "now".
- Secrets: test secrets are fixed strings of the form `TESTSECRET-<name>`; the scanner cases rely on this form.

## 4 Execution Status and Results

This document holds specifications only. Actual results, execution logs, and incident reports are produced by the executions, with the case ID as the key. A case is **passed** when every expected result holds. It is **failed** when one does not. It is **blocked** when its precondition or gate does not hold. A blocked case is not a pass.

## 5 Case Catalog

The catalog is the set of area parts. Each part is a file in `Implement/docs/development/testing/cases/`. The table below is generated from the parts.

| Area | Cases | P1 | P2 | P3 | Execution class A / M / H |
| --- | --- | --- | --- | --- | --- |
| CFG | 166 | 112 | 44 | 10 | 161 / 4 / 1 |
| SCH | 113 | 90 | 22 | 1 | 113 / 0 / 0 |
| PRM | 95 | 57 | 35 | 3 | 94 / 1 / 0 |
| YML | 199 | 137 | 53 | 9 | 197 / 2 / 0 |
| ONT | 230 | 127 | 91 | 12 | 221 / 9 / 0 |
| INT | 230 | 148 | 70 | 12 | 226 / 4 / 0 |
| BND | 102 | 94 | 8 | 0 | 101 / 0 / 1 |
| SPC | 104 | 93 | 10 | 1 | 103 / 0 / 1 |
| EXE | 109 | 85 | 22 | 2 | 109 / 0 / 0 |
| INF | 215 | 136 | 70 | 9 | 207 / 2 / 6 |
| OBS | 109 | 64 | 39 | 6 | 108 / 1 / 0 |
| HST | 103 | 77 | 24 | 2 | 80 / 0 / 23 |
| NFR | 81 | 49 | 21 | 11 | 73 / 8 / 0 |
| PHI | 112 | 58 | 43 | 11 | 107 / 4 / 1 |


## 6 Traceability

The matrices are generated from the traces of the case parts.

### 6.1 Coverage of requirements by test cases

| Family | Items | Covered by at least one case | Not covered |
| --- | --- | --- | --- |
| Feature requirements (`FR`) | 230 | 230 | 0 |
| Non-functional requirements (`NFR`) | 52 | 52 | 0 |
| External interfaces (`EI`) | 19 | 19 | 0 |
| Constraints (`CON`) | 10 | 10 | 0 |
| Detailed requirements (components) (`DR`) | 423 | 423 | 0 |
| Semantic and capability checks (`CHK`) | 41 | 41 | 0 |
| Error codes (`PLG`) | 221 | 221 | 0 |
| Interface requirements (`IF`) | 265 | 265 | 0 |
| YAML frontend requirements (`YF`) | 204 | 204 | 0 |
| Ontology frontend requirements (`OF`) | 206 | 206 | 0 |
| Resource specification requirements (`RS`) | 543 | 543 | 0 |
| Runtime requirements (`RT`) | 243 | 243 | 0 |
| Philosophy beliefs (`BELIEF`) | 13 | 13 | 0 |

Every item of every family above is covered by at least one test case.

The full mapping from each requirement ID to its test cases is the Trace column of the area parts; a requirement is found by searching its ID in `cases/`.

