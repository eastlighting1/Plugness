# 9. Appendix

> Languages: **English** | [한국어](../../user/ecosystem/09-appendix.md) | [简体中文](../../zh-CN/ecosystem/09-appendix.md)

## A. Complete Live Mutability Table

Anything not listed here is **`immutable`**. Attempting to modify it at runtime produces `PLG-9044`, and changes take effect only in a new session (P4). For the definitions of tiers and reflection points, see [7.2](07-intervene-live.md#72-change-tiers) and [7.3](07-intervene-live.md#73-reflection-points).

This table is extracted from the `x-plugness-mutability` and `x-plugness-apply` annotations in the schemas. When child fields share the same tier as their parent, only the parent is listed.

| Kind | Key | Tier | Reflection |
|---|---|---|---|
| Blueprint | `spec.class` | `approval` | P2 |
| Blueprint | `spec.delegate`, `spec.delegate[].tools` | `tighten-only` | P1 |
| Blueprint | `spec.links.allow`, `spec.links.max_depth` | `tighten-only` | P1 |
| Blueprint | `spec.web` | `tighten-only` | P1 |
| Project | `spec.classes.<name>.model`, `.effort` | `approval` | P2 |
| Project | `spec.classes.<name>.max_turns` | `tighten-only` | P2 |
| Project | `spec.approvals.timeout`, `spec.approvals.grant_ttl` | `free` | P1 |
| Policy | `spec.rules` | `tighten-only` | P1 |
| Shield | `spec.input.patterns`, `.max_bytes`, `.allowed_mime` | `tighten-only` | P1 |
| Shield | `spec.input.classifier.flag_threshold`, `.block_threshold` | `tighten-only` | P1 |
| Shield | `spec.output.pii.patterns`, `spec.output.allowed_paths` | `tighten-only` | P1 |
| Shield | `spec.on_flag` | `tighten-only` | P1 |
| Egress | `spec.allow`, `spec.allow_ip`, `spec.ports` | `tighten-only` | P1 |
| Egress | `spec.max_request_bytes`, `spec.max_response_bytes` | `tighten-only` | P1 |
| Connector | `spec.tools[name].returns`, `.max_bytes` (plus `.max_rows` for SQL) | `tighten-only` | P1 |
| Check | `spec.retries`, `spec.no_progress.same_call`, `spec.no_progress.idle_turns` | `tighten-only` | P1 |
| Budget | `spec.limits` (`session_usd` · `task_usd` · `day_usd` · `domain_usd`) | `approval` | P2 |
| Cache | `spec.ttl` | `free` | P3 |
| Operations | `spec.dispatch.max_concurrent` | `free` | P3 |
| Operations | All of `spec.scale` (`k`, `max`, `interval`, `idle_timeout`, `retries.*`) | `free` | P3 |
| Routes | All of `spec.intent` | `free` | P3 |
| Routes | All of `spec.hub` (`routes`, `max_payload_bytes`, `queue_limit`) | `free` | P3 |
| Watch | `spec.alarms[].threshold` | `free` | P3 |
| (reserved key) | `control.stop` | — | P1 |
| (reserved key) | `control.pause`, `control.steer` | — | P2 |
| (reserved key) | `control.class` | `approval` (on upgrade) | P2 |

Frequently misunderstood `immutable` items: Blueprint `tools`, `fence`, `instructions`, `knowledge`, `shared`, `handle`, `domains`; Brief; Connector schemas; Knowledge sources; `dispatch.lease` and `heartbeat`; Budget pricing tables; Watch metric catalog; Hub message schema; Workcell mode; `retention`; and Backends.

## Common Error Codes

Use `plugness explain PLG-nnnn` for full details. The tables below collect the codes referenced in this guide.

### Configuration Validation (`validate` · `plan`)

| Code | Meaning | Resolution |
|---|---|---|
| `PLG-1007` | Disallowed path (e.g., subdirectory inside a kind directory) | Keep only `.yaml` files directly in kind directories |
| `PLG-3105` | Missing required key (e.g., `type` on Connector input property) | Supply the required key |
| `PLG-4001` | Referenced resource not found | Check for typos or missing `include` |
| `PLG-4005` / `4006` | Connector secret not mapped in Blueprint / missing in Backend | Map in `secrets`; register secret in store |
| `PLG-4007` | Watch alarm metric not in catalog | Verify metric name |
| `PLG-5003` | Conflicting rules on the same target | Resolve rule conflict |
| `PLG-5101` / `5102` | Exceeds `Project.limits` / omits a limited value | Bring within limit or declare explicitly |
| `PLG-6001` | Write tool listed with `fs: read_only` | Remove the tool or change Fence |
| `PLG-6002` | Wildcard in tool name | Use exact tool names |
| `PLG-6003` | Rule shadowed by an earlier rule and never evaluated | Reorder rules |
| `PLG-6004` | Rule allowing all commands on a shell tool | Add an `argv` condition |
| `PLG-6005` | Value looks like a plaintext secret | Replace with a `secret://` reference |
| `PLG-6006` | Agent Link cycle | Break the cycle in Link directions |
| `PLG-6007` | Connector tool accepts free-form SQL or command | Constrain input to parameters |
| `PLG-6008` | Blueprint required level is lower than Project's | Raise the level |
| `PLG-6010` | `web: on` without `egress` | Attach an Egress resource |
| `PLG-6011` | Overlapping Domain paths | Separate paths |
| `PLG-6012` | Shell tool listed while `shell: off` | Align both settings |
| `PLG-6013` | Rule conditions on an input field the tool lacks | Check the `arg` pointer |
| `PLG-6014` | Write tool missing `idempotency` / `status` (warning) | Declare them for `http` and `sql`. Command Connectors have no way to declare them, so set the tool to `ask` |
| `PLG-6015` | Duplicate or malformed Handle | Fix the Handle |
| `PLG-6016` | Class model missing from Budget pricing table | Add it to `pricing.models` |
| `PLG-6017` | Undeclared Brief variable | Declare it in `required` / `optional` |
| `PLG-6018` | IP address in Egress `allow` | Move to `allow_ip` |
| `PLG-6019` | `lease` shorter than 3× `heartbeat` | Increase `lease` |
| `PLG-6020` | Blueprint using Cache is not read-only | Remove Cache or set read-only |
| `PLG-6021` | Extension missing `code_sha256` (warning) / differs from the actual code (error) | Check the code and pin the hash |
| `PLG-6022` | More than one Operations or Watch resource | Merge into a single resource |
| `PLG-6023` | Dispatch Table tool missing from target Blueprint | Match target's `tools` |
| `PLG-6024` | `vector` / `hybrid` search without index Backend | Switch to `keyword` or attach Backend |
| `PLG-6025` | Shield classifier without Backend | Attach `backends.classifier` |
| `PLG-6026` | `fence.fs: paths` outside project root | Fix the paths |
| `PLG-6028` | Delegation tools listed without a `delegate` table | Do not list `plugness_*` tools manually |
| `PLG-6029` | Alarm `window` shorter than 60s evaluation cycle (warning) | Increase `window` |
| `PLG-6030` | Dynamic value in fixed system prompt | Move dynamic values to Brief |

### Runtime Decisions

| Code | Meaning | Resolution |
|---|---|---|
| `PLG-9003` | Config changed since snapshot | Run `plugness apply` |
| `PLG-9004` | Live Config corrupted; all calls denied | Recover from history |
| `PLG-9005` | Failed to record decision; denied | Check Trail storage |
| `PLG-9006` | Extension timeout or error; denied | Fix the Extension |
| `PLG-9007` | No matching rule; denied | Add an allow rule |
| `PLG-9008` | Measured level below required; all calls denied | Fix the failing control |
| `PLG-9009` | Request Domain differs from target Domain | Check routing table |
| `PLG-9013` | Tool schema differs from pinned version | Check MCP server version and re-`apply` |
| `PLG-9014` | Approval timed out; denied | Re-request |
| `PLG-9016` / `9017` / `9018` | Outside Tool Port / outside Fence / web disabled | Check Blueprint |
| `PLG-9019` | Target not in Dispatch Table | Check `delegate` |
| `PLG-9021` / `9022` | Domain could not be resolved / write without Domain | Specify `--domain` |
| `PLG-9023` | Start value changed during execution | Start a new session |
| `PLG-9024`–`9026` | Handle mapping conflict / already in use / unknown | Check Handle state |
| `PLG-9027` / `9052` | Delegation exceeds delegator's authority or budget | Narrow scope or budget |
| `PLG-9028`–`9030` | Connector input schema violation / timeout / missing secret | Check Connector |
| `PLG-9031` | Hub queue full | Check receiver processing |
| `PLG-9032`–`9036` | Shield classifier error / input blocked / scanner error / repeated output violation / unstable content | Check Shield config and output |

### Operations, Intervention, and Recovery

| Code | Meaning |
|---|---|
| `PLG-9037` | Trail hash chain broken |
| `PLG-9038` / `9039` / `9040` | Unknown control command / disallowed issuer / invalid in current state |
| `PLG-9041` / `9042` / `9043` | Unknown approval request / already decided / lacking approval permission |
| `PLG-9044` / `9045` / `9046` | Live: immutable field / loosened beyond start / missing approval ID |
| `PLG-9047` / `9048` | Live lock timeout / write failure |
| `PLG-9049` | Missing operator token |
| `PLG-9050` | Target session already ended |
| `PLG-9051` | Usage recording failure |
| `PLG-9053`–`9056` | Reader: absent / config error / access denied / internal failure |
| `PLG-9058` | Ledger transition rejected |
| `PLG-9059` | Late request from a previous Main Agent |
| `PLG-9060` | Run Fingerprint computation failure |
| `PLG-9061` | Claim failure (concurrency or budget limit) |
| `PLG-9063` | Artifact save failed at session end; Workcell retained |
| `PLG-9065` | Daemon startup recovery failure |
| `PLG-9066` / `9067` | Resume rejected: no session ID / Blueprint hash changed |
| `PLG-9068` | Steering limit exceeded |
| `PLG-9069` / `9070` / `9071` | Artifact key rule violation / checksum mismatch / overwrite attempt |
| `PLG-9072` | Deletion of session-pinned Knowledge version rejected |
| `PLG-9073` | Shared notes hash chain broken |

## C. Plugness Tools Provided to Agents

These tools are attached automatically based on conditions without being listed in a Blueprint's `tools`. Listing them manually in `tools` is an error.

| Tool | Attachment Condition | Purpose |
|---|---|---|
| `plugness_read` | Always | Query own effective configuration (Reader) |
| `plugness_status` | Always | Ledger status of own task and subtasks |
| `plugness_hub_send` | Always | Send message via Hub (delivered only when allowed by routing table) |
| `plugness_report_done` | Sub-agent session bound to a task | Report completion |
| `plugness_knowledge_search` | `knowledge` configured | Search Knowledge Index |
| `plugness_note_append` | `shared.notes` configured | Append to shared notes |
| `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel` | Main Agent (has `delegate` table) | Delegation and acceptance |
| `plugness_control` | Main Agent | Pause, resume, and instruct child sessions. Accepted only when `control.issuers` includes `main_agent` |
| `plugness_link` | `links.allow` configured | Calls another Agent and gets its answer |

Connector tools are named `<connector>.<tool>` (e.g., `orders.issue_refund`).

## D. File Layout

```text
project/
├─ plugness.yaml                    Project (exactly one)
├─ .plugness/
│  ├─ blueprints/   policies/   shields/   briefs/   checks/
│  ├─ connectors/   egress/     routes/    budgets/  operations/
│  ├─ knowledge/    caches/     watch/                 ← 13 kind directories are loaded automatically
│  ├─ extensions/                                      ← loaded via include
│  ├─ live/                                            ← Live Config (git-ignored)
│  └─ state/                                           ← Ledger, Trail, and runtime state (git-ignored)
├─ plugness_ext/<name>/                                ← Extension code (hashed for code_sha256)
└─ teams/<team>/agents/                                ← other locations are loaded via include
```

- Keep only `.yaml` files inside kind directories; subdirectories produce `PLG-1007`.
- Files placed elsewhere must be listed in `spec.include`, or they are **silently ignored**.
- Do not place declaration files like `extension.yaml` inside `plugness_ext/<name>/`; they would be included in the code hash.

## E. Command Summary

| Area | Commands |
|---|---|
| Config | `validate`, `plan`, `doctor`, `apply`, `drift`, `explain`, `diff` |
| Execution | `run <blueprint> --brief <file>`, `run --resume <session>`, `serve` ([6.0](06-run-many-agents.md#60-starting-the-resident-service), [8.6](08-audit-and-recover.md#86-resuming-after-interruption)) |
| Query | `read list · role · effective_config · provenance · diagnostics · run_config` |
| Tasks | `task submit · delegate · collect · accept · changes · cancel`, `ledger ls · show` |
| Intervention | `live get · set · history`, `control stop · pause · resume · steer · change-class`, `approve`, `deny` |
| Connections | `hub send`, `knowledge build · search`, `backend test` |
| Audit | `trail verify · query · replay`, `watch` |
