# Scenario expectation reconciliation — 2026-12-03

These are explicit repairs of Annex F contradictions against already adopted baseline decisions. They are not host qualifications, waived failures, or new approval records. All cited baseline documents are version 1.0 dated 2026-11-05; chronology alone therefore does not resolve the contradictions.

SRS §1.6 rules 2 and 6 require recording differences and identify Annex G as the baseline. The corresponding Annex F issue-register entries ISS-F-17–19 retain the original defect and its resolution.

| Scenario | Conflicting expectation | Existing authoritative decision | Applied change |
|---|---|---|---|
| SC-err-rule-conflict | F §4.3.4 required PLG-5003 for same-priority opposing Ontology rules. | G ADR-027 explicitly keeps strictness ordering and PLG-5207. D2 OF-ORD-07 explicitly forbids PLG-5003 for decision-only differences; OF-ORD-10 requires PLG-5207. D2 ISS-D2-09 is closed by ADR-027/044. | Keep YAML's shorthand conflict error, but assert Ontology deny-before-allow plus warning. No equality assertion between different authoring conflict policies. |
| SC-pack-net-closed-denial | F §4.3.5 demanded web_off or rule/no_rule although the neutral pack has fence.net=off. | B §3.16.1 chooses off, explicitly “No network at all is stricter”; G ADR-041 gives B ownership of pack content. E RT-DEC-02 stops at the first deny; RT-DEC-05 owns stage-2 not_in_port/fence. | Keep the neutral pack and first-denial order. Assert fence when the tools are exposed and network is denied, not a later-stage reason. |
| SC-pack-shield-basic-denial | F §4.3.5 assumed a shipped input pattern with action:block. | B RS-PACK-08 explicitly states every normative input pattern has action:flag. G ADR-041 gives the neutral table authority. | Assert flag for imperative text, block for oversize input, and block for synthetic secret-shaped output. Do not silently strengthen the shipped pack to pass an incorrect fixture. |

These changes settle the expectation conflict only. Each scenario remains incomplete until its real frontend/runtime assertions pass. Other unresolved criteria are not covered by this reconciliation.
