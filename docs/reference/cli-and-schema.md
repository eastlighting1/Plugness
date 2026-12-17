# Generated CLI and schema reference

Regenerate with `tools/spec/generate-m7-reference.py --executable PATH`.

Executable SHA-256: `9b5380634471ed1ebc12cbadebfec4d853926f1f673df81d4c3dbc84bd726b46`.

## CLI

```text
Usage: plugness [--root DIR] [--json] [--domain ID] COMMAND
  init [--frontend NAME] [--preset NAME] [--force]
  validate [--frontend NAME] [--ir FILE] [--reproduce] [--set KEY=VALUE]... [--blueprint NAME]
  plan --host claude|codex [--ir FILE] [--blueprint NAME] [--set KEY=VALUE]...
  apply --host claude|codex [--ir FILE] [--blueprint NAME] [--yes] [--dry-run]
  drift [--host claude|codex]
  fmt [FILE...] [--check] [--yes]
  migrate [FILE...] [--to VERSION] [--write] [--yes]
  schema export
  freeze [--out DIR]
  golden verify ID
  diff A B
  convert --to FRONTEND --out DIR
  doctor [--host claude|codex] [--probe] [--require L1|L2|L3]
  run BLUEPRINT --brief FILE [--host claude|codex] [--golden ID | --ir FILE] [--set KEY=VALUE]... [--timeout DURATION]
  shell-env claude|codex [--shell sh|powershell|cmd]
  trail verify [--domain ID] [--head sha256:HASH]
  trail query --domain ID [--type TYPE] [--session ID] [--task ID] [--from-seq N] [--limit N]
  trail replay SESSION
  pack lock [--check]
  pack list | pack show NAME [--version N] | pack eject NAME [--version N]
  explain PLG-nnnn
  explain --rule RULE --session SESSION | explain --compile
  run --resume SESSION [--timeout DURATION]
  serve [--host claude|codex] | mcp
  read role|effective_config|run_config|provenance|diagnostics|list [--role NAME] [--snapshot HASH] [--key PATH] [--kind KIND] [--phase PHASE]
  live get [--scope SCOPE] [--id ID] | live set PATH JSON [--scope SCOPE] [--id ID] | live history [--scope SCOPE] [--id ID] [--limit N]
  control stop|pause SESSION | control resume SESSION [--clear-steer ID] | control steer|change-class SESSION VALUE
  approve REQUEST [--reason TEXT] [--blueprint NAME] | approve --list | deny REQUEST [--reason TEXT]
  ledger ls [--state STATE] [--parent TASK] [--limit N] [--cursor CURSOR] | ledger show TASK
  task submit --text TEXT [--task-type TYPE] [--input PATH]... [--done TEXT]... [--scope JSON] [--base-commit REV]
  task delegate --blueprint NAME --task-type TYPE --goal TEXT [--input PATH]... [--done TEXT]... [--scope JSON] [--budget JSON] [--base-commit REV]
  task collect|cancel TASK | task accept TASK --attempt ID --rationale TEXT | task changes TASK --mode MODE --changes JSON
  hub send --to HANDLE --type TYPE --payload JSON|--payload-file FILE [--task TASK]
  cache purge [--blueprint NAME] [--older-than DURATION]
  knowledge build [NAME] | knowledge search QUERY [-k N] [--index-version VERSION]
  watch [--name METRIC]... [--window DURATION]
  backend test NAME [--interface INTERFACE] | ext test NAME
  conformance call OPERATION --params JSON [--clock TIME] [--no-normalize]
  conformance bless FILE... --reason TEXT [--dry-run]
  --help | --version
```

Commands share `--root`, `--domain` and `--json`. The JSON envelope contains `schema`, `status`, `data` and `diagnostics`. `plan` is declarative; `doctor --probe` measures a host. `apply` changes host configuration; `validate` does not activate it. `run` and `serve` measure the selected host before they start a session; `run` does not need `apply`.

## Resource schemas

### Blueprint

[Canonical schema](../../spec/ir/Blueprint.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `budget` | `string` | False | `null` |
| `cache` | `string` | False | `null` |
| `check` | `string` | False | `null` |
| `class` | `string` | False | `"standard"` |
| `delegate` | `array` | False | `[]` |
| `domains` | `array` | False | `null` |
| `egress` | `string` | False | `null` |
| `fence` | `object` | False | `{}` |
| `handle` | `string` | False | `null` |
| `instructions` | `string` | True | `null` |
| `knowledge` | `string` | False | `null` |
| `links` | `object` | False | `{}` |
| `on_unavailable` | `string` | False | `"reject_assignment"` |
| `policy` | `array` | False | `null` |
| `purpose` | `string` | False | `null` |
| `requires` | `object` | False | `{}` |
| `secrets` | `object` | False | `{}` |
| `shared` | `object` | False | `null` |
| `shield` | `array` | False | `["shield-basic"]` |
| `tools` | `array` | True | `null` |
| `web` | `string` | False | `"off"` |

### Brief

[Canonical schema](../../spec/ir/Brief.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `from` | `string` | False | `null` |
| `optional` | `array` | False | `null` |
| `references` | `array` | False | `null` |
| `required` | `array` | False | `null` |
| `template` | `string` | False | `null` |
| `types` | `object` | False | `null` |
| `values` | `object` | False | `null` |

### Budget

[Canonical schema](../../spec/ir/Budget.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `limits` | `object` | True | `null` |
| `on_exhausted` | `string` | False | `"waiting"` |
| `pricing` | `object` | True | `null` |
| `waiting_timeout` | `string` | False | `"1h"` |

### Cache

[Canonical schema](../../spec/ir/Cache.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `data_version` | `string` | False | `""` |
| `max_entries` | `integer` | False | `10000` |
| `task_types` | `array` | True | `null` |
| `ttl` | `string` | False | `"1h"` |

### Check

[Canonical schema](../../spec/ir/Check.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `auto_accept` | `boolean` | False | `false` |
| `commands` | `array` | False | `[]` |
| `extensions` | `array` | False | `[]` |
| `no_progress` | `object` | False | `{}` |
| `retries` | `integer` | False | `2` |
| `schema` | `#/$defs/jsonSchemaSubset` | False | `null` |

### Connector

[Canonical schema](../../spec/ir/Connector.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |

### Egress

[Canonical schema](../../spec/ir/Egress.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `allow` | `array` | True | `null` |
| `allow_ip` | `array` | False | `[]` |
| `max_request_bytes` | `integer` | False | `1048576` |
| `max_response_bytes` | `integer` | False | `10485760` |
| `ports` | `array` | False | `[80, 443]` |
| `requires` | `string` | False | `"L1"` |

### Extension

[Canonical schema](../../spec/ir/Extension.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `code_sha256` | `string` | False | `null` |
| `cwd` | `string` | False | `null` |
| `env` | `array` | False | `[]` |
| `mode` | `string` | False | `"command"` |
| `protocol` | `integer` | True | `null` |
| `run` | `array` | True | `null` |
| `startup_timeout` | `string` | False | `null` |
| `timeout` | `string` | True | `null` |
| `type` | `string` | True | `null` |

### Knowledge

[Canonical schema](../../spec/ir/Knowledge.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `chunking` | `object` | False | `{}` |
| `max_file_bytes` | `integer` | False | `1048576` |
| `pin` | `object` | False | `null` |
| `search` | `object` | False | `{}` |
| `sources` | `array` | True | `null` |

### Operations

[Canonical schema](../../spec/ir/Operations.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `dispatch` | `object` | False | `{}` |
| `scale` | `object` | False | `{}` |

### Policy

[Canonical schema](../../spec/ir/Policy.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `extensions` | `array` | False | `[]` |
| `rules` | `array` | True | `null` |

### Project

[Canonical schema](../../spec/ir/Project.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `approvals` | `object` | False | `{}` |
| `backends` | `object` | False | `{}` |
| `classes` | `object` | True | `null` |
| `control` | `object` | False | `{}` |
| `default_domain` | `string` | False | `null` |
| `domains` | `array` | True | `null` |
| `hooks` | `object` | False | `{}` |
| `limits` | `object` | False | `{}` |
| `requires` | `object` | False | `{}` |
| `retention` | `object` | False | `{}` |
| `workcell` | `object` | False | `{}` |

### Routes

[Canonical schema](../../spec/ir/Routes.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `hub` | `object` | False | `null` |
| `intent` | `object` | False | `null` |

### Shield

[Canonical schema](../../spec/ir/Shield.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `input` | `object` | False | `{}` |
| `on_flag` | `string` | False | `"mark"` |
| `output` | `object` | False | `{}` |

### Watch

[Canonical schema](../../spec/ir/Watch.schema.json)

| Field | Type | Required | Default |
| --- | --- | --- | --- |
| `alarms` | `array` | False | `[]` |
| `export` | `object` | False | `{}` |

## Diagnostics

| Code | Owner | Severity | Cause | Resolution |
| --- | --- | --- | --- | --- |
| PLG-1001 | F | error | no entry file found from {directory} upward | run plugness init, or pass --frontend and the project root |
| PLG-1002 | F | error | reference "{ref}" resolves to "{resolved}", outside the project root | keep references below the project root |
| PLG-1003 | F | error | reference cycle: {chain} | remove one reference of the cycle |
| PLG-1004 | F | error | cannot read "{path}": {reason} | check the file and its permissions |
| PLG-1005 | F | error | file "{path}" is {size} bytes; the limit is {limit} | split the file |
| PLG-1006 | F | error | link or junction "{path}" leads outside the project root | replace the link by a real directory |
| PLG-1007 | F | error | path "{path}" is not allowed ({reason}) | use a path without reserved names, ".." or backslashes |
| PLG-1101 | F | error | pack reference "{ref}" has no version | write plugness:pack/{name}@<integer> |
| PLG-1102 | F | error | unknown pack "{name}" | run plugness pack list |
| PLG-1103 | F | error | pack "{name}" has no version {version}; available: {list} | use an available version |
| PLG-1201 | F | warning | content of pack {name}@{version} differs from packs.lock | review the pack change, then run plugness pack lock |
| PLG-1301 | F | error | include path "{path}" matches no file | fix spec.include |
| PLG-1401 | F | error | remote import "{iri}" is not allowed | import through the local catalog |
| PLG-1402 | F | error | import "{iri}" is not in the local catalog | add it to the catalog |
| PLG-2001 | F | error | duplicate key "{key}" (first defined at line {line}) | remove one of the keys |
| PLG-2002 | F | error | YAML alias "{name}" is not allowed | use use: to reuse content |
| PLG-2003 | F | error | YAML tag "{tag}" is not allowed | remove the tag |
| PLG-2004 | F | error | YAML merge key "<<" is not allowed | use use: to reuse content |
| PLG-2005 | F | error | syntax error: {detail} | None |
| PLG-2006 | F | error | {limitName} {value} exceeds the limit {limit} | reduce the file size, depth, or node count |
| PLG-2007 | F | error | invalid UTF-8 at byte {offset} | save the file as UTF-8 |
| PLG-2008 | F | error | document {n} of "{path}" is not a mapping | start each document with apiVersion |
| PLG-2101 | F | error | Turtle syntax error: {detail} | None |
| PLG-2102 | F | error | Catalog syntax error, DTD, entity, or foreign element | None |
| PLG-2103 | F | error | JSON-LD feature not allowed | None |
| PLG-2104 | F | warning | Formatter skipped a file because a comment cannot be kept | None |
| PLG-3001 | C | error | irVersion "{value}" is not supported; supported: {range} | compile with a matching frontend |
| PLG-3002 | C | error | IR document has unknown or missing top-level member "{member}" | None |
| PLG-3003 | C | error | IR exceeds the limit {limitName} ({value} > {limit}) | None |
| PLG-3004 | C | error | number at {keyPath} is not an integer in the safe range | write an integer, or a decimal string for money |
| PLG-3005 | C | error | null at {keyPath} is not allowed | omit the member |
| PLG-3101 | F, C | error | envelope member "{member}" is missing or invalid | write apiVersion, kind, metadata.name, spec |
| PLG-3102 | F | error | apiVersion "{value}" is not supported | run plugness migrate |
| PLG-3103 | F, C | error | unknown kind "{kind}" | use one of: {kinds} |
| PLG-3104 | F, C | error | unknown key "{key}" in {Kind}.spec | did you mean "{suggestion}"? |
| PLG-3105 | F, C | error | required key "{key}" is missing in {Kind}.spec | add "{key}" |
| PLG-3106 | F, C | error | {keyPath} must be of type {expected}, found {actual} | None |
| PLG-3107 | F, C | error | {keyPath}: value "{value}" violates {constraint} | {constraintHint} |
| PLG-3108 | F, C | error | name "{name}" is invalid; use lower-case letters, digits, and hyphens, at most 64 | None |
| PLG-3109 | F, C | error | {Kind} "{name}" is defined twice | rename one |
| PLG-3110 | C | error | duplicate element "{value}" in {keyPath} | remove the duplicate |
| PLG-3111 | F, C | error | {keyPath}: "{value}" is not one of {allowed} | None |
| PLG-3112 | C | error | no origin for {keyPath} | report this as a frontend defect |
| PLG-3113 | C | error | the IR must contain exactly one Project; found {count} | None |
| PLG-3114 | F, C | error | {keyPath} is not allowed here: {condition} | None |
| PLG-3115 | F, C | error | {keyPath}: {rule} | None |
| PLG-3201 | F | error | shape "{shape}" violated at {subject}: {detail} | None |
| PLG-3202 | F | error | blank node used as a resource at {subject} | name the resource with an IRI |
| PLG-3203 | F | error | invariant "{name}" violated at {subject} | None |
| PLG-3204 | F | error | Unknown term of the `plg:` namespace | None |
| PLG-3205 | F | error | Malformed `rdf:List` | None |
| PLG-3206 | F | error | Ambiguous property for a node of several kinds | None |
| PLG-3207 | F | error | Blank node shared, cyclic, or of a wrong class | None |
| PLG-3208 | F | error | One IRI has incompatible roles (for example Domain and Tool) | None |
| PLG-3209 | F | error | Two Tool nodes have the same ToolName | None |
| PLG-3210 | F | error | Invalid JSON text literal | None |
| PLG-3211 | F | warning | Orphan value object | None |
| PLG-3212 | F | error | Fragment or pack not applicable to the kind; malformed profile | None |
| PLG-3213 | F | error | A Policy has both `plg:rulesOrdered` and `plg:inPolicy` members | None |
| PLG-3214 | F | warning | `plg:priority` on a rule in an ordered list (no effect) | None |
| PLG-4001 | F, C | error | {Kind} "{name}" referenced at {keyPath} does not exist | define it or fix the name; defined: {candidates} |
| PLG-4002 | F, C | error | {Kind} "{name}" is defined in {fileA} and {fileB} | None |
| PLG-4003 | F, C | error | "{name}" referenced at {keyPath} is a {actualKind}, expected {expectedKind} | None |
| PLG-4004 | F, C | error | domain "{id}" referenced at {keyPath} is not declared | add it to Project.spec.domains |
| PLG-4005 | C | error | secret "{ref}" of connector "{connector}" is not mapped in Blueprint "{blueprint}" | add it to secrets.{connector} |
| PLG-4006 | C | error | Secret reference `{ref}` of connector `{connector}` is not known to the secret backend (found at `plan`) | Define the secret in the backend or fix the reference |
| PLG-4007 | C | error | A `Watch` alarm names metric `{name}`, which is not in the metric catalog | Use a metric of the catalog |
| PLG-5001 | F | error | cannot merge {typeA} from {layerA} with {typeB} from {layerB} at {keyPath} | None |
| PLG-5002 | F | error | $append or $prepend at {keyPath} needs a list | None |
| PLG-5003 | F | error | rules {ruleA} and {ruleB} conflict for target {target}: {conditionA} against {conditionB} | change one rule; file order does not resolve conflicts |
| PLG-5004 | F | warning | A rule edits a resource that other Blueprints also use. | Give the target its own resource, or accept the effect on all users. |
| PLG-5101 | C | error | {Kind}/{name} {keyPath} = {value} exceeds limit {limitPath} = {limit} (set at {limitOrigin}) | lower the value or raise the limit in Project.spec.limits |
| PLG-5102 | C | error | {Kind}/{name} has no {bound}, but limit {limitPath} exists | define the bound |
| PLG-5201 | F | error | inference did not reach a fixed point in {steps} steps | None |
| PLG-5202 | F | error | unsupported construct {construct} at {subject} in a policy or target position | use a construct of the profile |
| PLG-5203 | F | error | rules {ruleA} and {ruleB} derive different values for {keyPath} | None |
| PLG-5204 | F | warning | Type of a kind class by domain or range ignored | None |
| PLG-5205 | F | warning | Class-level rule matches no tool | None |
| PLG-5206 | F | warning | Unsupported construct in a vocabulary position, ignored | None |
| PLG-5207 | F | warning | Two policy rules with different decisions, equal priority, and overlapping targets were ordered by strictness alone | None |
| PLG-5301 | F | error | Forbidden SPARQL construct | None |
| PLG-5302 | F | error | SPARQL limit or timeout | None |
| PLG-5303 | F | error | SPARQL syntax error | None |
| PLG-6001 | C | error | Blueprint "{blueprint}" has fence.fs read_only but lists write tool "{tool}" | remove "{tool}" from tools, or set fence.fs to workcell |
| PLG-6002 | C | error | tools entry "{value}" at {keyPath} contains wildcard "{char}" | list each tool by its exact name |
| PLG-6003 | C | warning | rule "{policyJ}/{ruleJ}" is shadowed by "{policyI}/{ruleI}" and is never evaluated | move rule "{ruleJ}" before "{ruleI}" or remove it |
| PLG-6004 | C | warning | allow rule "{policy}/{rule}" accepts any command of tool "{tool}" | name the commands in argv, for example ["git", "status", "**"] |
| PLG-6005 | C | error | value at {keyPath} looks like a plaintext secret ({reason}); the value is not shown | store the value in the secret store and write secret://<name> |
| PLG-6006 | C | error | link cycle: {a} -> {b} -> ... -> {a} | remove one link of the cycle |
| PLG-6007 | C | error | connector tool "{connector}.{tool}" accepts a free {sql\|url\|command\|path} argument ({reason}) | `use a fixed statement with :name parameters` (sql); `fix the destination in base_url and bind only values` (http); `write the program name literally in argv[0]` (command); `start path with a fixed directory name` (file) |
| PLG-6008 | C | error | Blueprint "{blueprint}" requires {k} {blueprintLevel}, below the Project value {projectLevel} | remove requires.{k} from the Blueprint or raise it to {projectLevel} |
| PLG-6009 | C | warning | {kind} "{name}" is defined but never referenced | remove the resource or reference it from a Blueprint |
| PLG-6010 | C | error | Blueprint "{blueprint}" has {web on\|fence.net egress} but no egress reference | add egress: <name> or set web off |
| PLG-6011 | C | error | domains "{a}" and "{b}" overlap at "{path}" | make the Domain paths disjoint |
| PLG-6012 | C | error | Blueprint "{blueprint}" lists shell tool "{tool}" but fence.shell is off | set fence.shell on or remove the tool |
| PLG-6013 | C | warning | rule "{policy}/{rule}" uses {matcher} on tool "{tool}", which has no {matcher} input; the condition never matches | use arg with a JSON pointer, or match another tool |
| PLG-6014 | C | warning | write tool "{connector}.{tool}" has no {idempotency\|status} declaration | declare idempotency.key and status, or start the tool with an ask rule in Policy |
| PLG-6015 | C | error | handle "{handle}" {is used by "{other}"\|names domain "{domain}" outside the Blueprint domains} | give each Blueprint a unique handle in one of its domains |
| PLG-6016 | C | error | Budget "{budget}" has no price for model "{model}" of class "{class}" | add the model to pricing.models |
| PLG-6017 | C | error | variable "{name}" is used in Brief "{brief}" but not declared | add "{name}" to required or optional |
| PLG-6018 | C | error | egress allow entry "{value}" is an IP address | put IP addresses in allow_ip |
| PLG-6019 | C | error | lease {lease} is shorter than 3 x heartbeat {heartbeat} | raise lease or lower heartbeat |
| PLG-6020 | C | error | Blueprint "{blueprint}" uses cache "{cache}" but is not read-only | use a read-only fence and no write tool, or remove cache |
| PLG-6021 | C | warning | extension "{name}" has no code_sha256; its code is not pinned | add code_sha256 with the hash of the extension directory (Annex C Section 8.3) |
| PLG-6022 | C | error | more than one {Operations\|Watch} resource: {names} | keep one resource |
| PLG-6023 | C | error | delegate "{to}" in Blueprint "{blueprint}" grants "{tool}", which "{to}" does not list | remove "{tool}" or add it to "{to}" |
| PLG-6024 | C | error | Knowledge "{name}" needs an index adapter for mode {mode} | declare backends.index.extension or use mode keyword |
| PLG-6025 | C | error | Shield "{name}" has a classifier but no classifier backend is declared | declare backends.classifier.extension or remove classifier |
| PLG-6026 | C | error | A path in `fence.fs: paths` is outside the project root and outside the declared shared paths after normalization and resolution of symbolic links and junctions. A path that does not satisfy the `ProjectPath` type (absolute, drive letter, `..` segment) is reported first as PLG-3107 at the schema stage; PLG-6026 is reported for a valid `ProjectPath` that leaves the root after link resolution | Move the path below the project root or declare a shared path |
| PLG-6027 | C | error | More than one Domain entry has `default: true` | Keep one default Domain |
| PLG-6028 | C | error | A Blueprint without `delegate` lists a delegation tool in `tools` | Add `delegate` or remove the tool |
| PLG-6029 | C | warning | The `window` of an alarm is shorter than the alarm evaluation cycle (60 s), so the alarm cannot fire twice per window | Lengthen the window |
| PLG-6030 | C | error | A static section of the system prompt contains a volatile value (time, random, or per-session data), which breaks the shared byte prefix (DR-RCH-03) | Move the value to a per-session section |
| PLG-7001 | C | error | {component} requires {required} but host {host} can achieve {achievable} | lower the requirement, change host, or provide an isolated environment |
| PLG-7002 | C | error | measured level {measured} of {component} is below the required {required} | run plugness doctor |
| PLG-7003 | C | warning | declared level {declared} of {component} differs from the measured level {measured} | None |
| PLG-7004 | C | warning | host {host} version {version} is outside {range} | install a supported version |
| PLG-7005 | C | error | no capability manifest for host "{host}" | None |
| PLG-7006 | C | error | hooks.timeout {value} is above the host hook timeout {limit} | lower hooks.timeout |
| PLG-7007 | C | error | tool "{tool}" of Blueprint "{blueprint}" is not available in host "{host}" | None |
| PLG-7008 | C | info | argument-level control of "{tool}" is not possible on Codex built-in tools; turn off the shell tool and provide the action as a Private Connector | None |
| PLG-7009 | C | warning | instruction block uses {percent} % of the limit | shorten the instructions |
| PLG-7010 | C | error | control {component} has no mechanism that passes its probe on {host} | see plugness doctor |
| PLG-7011 | C | error | A Class names a model or an effort level that the host manifest does not list (found at `plan`) | Use a model and effort of the manifest |
| PLG-7012 | C | error | A Blueprint has `knowledge` but no index exists; the session does not start (DR-KIX-01) | Run `plugness knowledge build` |
| PLG-8001 | C | error | value at {keyPath} cannot be canonicalized: {reason} | None |
| PLG-8002 | C | error | frontend output exceeds {limit} bytes | None |
| PLG-8003 | C | error | cannot write snapshot file "{path}": {reason} | check disk space and permissions |
| PLG-8004 | C | error | cannot write origin file "{path}": {reason} | None |
| PLG-8005 | C | error | cannot replace the active snapshot: {reason} | None |
| PLG-8101 | C | error | compile is not reproducible: snapshot ids {idA} and {idB} differ | fix the nondeterminism in the frontend |
| PLG-8102 | C | error | frontend "{name}" hash {actual} differs from frontends.lock ({expected}) | reinstall the frontend or update the lock after review |
| PLG-8103 | C | error | frontend "{name}" speaks protocol {protocol} and IR {irRange}; the core needs {needed} | None |
| PLG-8104 | C | error | frontend "{name}" exceeded the time limit {limit} | None |
| PLG-8201 | C | error | golden image {id} differs from the sources | run plugness freeze |
| PLG-8202 | C | error | golden image {id} is incomplete: {missing} | None |
| PLG-8301 | C | error | {none\|several} frontends found an entry file: {names} | pass --frontend |
| PLG-8302 | C | error | frontend "{name}" failed: {reason} | None |
| PLG-8401 | C | error | The Workcell cannot be set up: invalid path segment, unusable or too long root, unresolvable `base_commit`, worktree mode on a non-git path, copy error, or reuse mismatch | Fix the root, base commit, or mode |
| PLG-8402 | C | error | The Workcell diff or artifact could not be saved; the Workcell is kept | Free disk space; the Workcell is kept until retention ends |
| PLG-8403 | C | error | The tool list reported by the host differs from the Blueprint Tool Port (missing and extra names listed) | Fix the host options or the Blueprint tools |
| PLG-8404 | C | error | The host could not be started or its options could not be applied (including a user-global file read) | See `plugness doctor` |
| PLG-8405 | C | error | The Egress Proxy, connector gateway, or Credential Broker could not start (for example the port is taken) | Free the port or change the setting |
| PLG-8406 | C | error | The hash of connector `{name}` differs from `packs.lock` or from its declared pin; the connector is not loaded | Review the change, then run `plugness pack lock` |
| PLG-8407 | C | error | The Brief cannot be rendered or lacks a required field at session start step 7 | Fix the Brief template or variables |
| PLG-8408 | C | error | The adapter of backend `{backend}` failed `plugness backend test` and is not loaded | Run `plugness backend test` and fix the adapter |
| PLG-9001 | C | error | plugness hook unreachable; denied by fail-closed | None |
| PLG-9002 | C | error | snapshot missing or invalid; all calls are denied | None |
| PLG-9003 | C | error | configuration changed since the snapshot; run plugness apply | None |
| PLG-9004 | C | error | live configuration is corrupt; all calls are denied | None |
| PLG-9005 | C | error | decision record could not be written; denied | None |
| PLG-9006 | C | error | extension "{name}" {timed out\|failed\|answered deny} | None |
| PLG-9007 | C | error | no policy rule matches tool "{tool}" | None |
| PLG-9008 | C | error | measured level {measured} is below the required {required}; all calls are denied | None |
| PLG-9009 | C | error | request domain "{request}" differs from target domain "{target}" | None |
| PLG-9010 | C | error | session is not attached to a Plugness session | None |
| PLG-9011 | C | error | plugness internal error; denied | None |
| PLG-9012 | C | error | session was stopped | None |
| PLG-9013 | C | error | schema of tool "{tool}" differs from the pinned schema | None |
| PLG-9014 | C | error | approval request {id} timed out; denied | None |
| PLG-9015 | C | error | denied by rule {policy}/{rule} | None |
| PLG-9016 | C | error | tool "{tool}" is not in the Tool Port | None |
| PLG-9017 | C | error | tool call is outside the fence: {detail} | None |
| PLG-9018 | C | error | web access is off | None |
| PLG-9019 | C | error | delegation to "{to}" is not allowed | None |
| PLG-9020 | C | error | input was flagged by the Input Shield; the decision is raised | None |
| PLG-9021 | C | error | domain could not be determined and no default domain exists | None |
| PLG-9022 | C | error | A resource write without a Domain ID was rejected by the storage layer | Report this as a defect of the caller |
| PLG-9023 | C | error | A start value (Domain, Blueprint, Brief, Workcell path, base commit, index version, snapshot ID) was changed in a running session (`immutable_start_value`) | Start a new session |
| PLG-9024 | C | error | Update of the Handle mapping conflicted after the retry limit | Retry the call |
| PLG-9025 | C | error | Handle `{handle}` is already attached to an active session (`handle_in_use`) | End the active session first |
| PLG-9026 | C | error | Handle `{handle}` is unknown or inactive (`unknown_handle`) | Start the target session |
| PLG-9027 | C | error | A delegation requests more than the delegator may give (`delegation_exceeds_authority`) | Lower the requested values |
| PLG-9028 | C | error | The input of a connector tool violates its schema (`schema_violation`); the call is not executed | Fix the arguments |
| PLG-9029 | C | error | A connector call exceeded `Connector.spec.timeout` (`connector_timeout`) | Retry, or raise the timeout within the limit |
| PLG-9030 | C | error | A secret needed by a connector call is not available (`secret_unavailable`); fail closed | Provide the secret in the backend |
| PLG-9031 | C | error | The Hub queue limit is reached; the message is not stored (`backpressure`) | Retry later |
| PLG-9032 | C | error | The Input Shield classifier failed, timed out, or returned an invalid score; the input is blocked (`classifier_error`) | Check the classifier backend |
| PLG-9033 | C | error | The Input Shield blocked the user input; the turn is not started | Change the input |
| PLG-9034 | C | error | The external scanner of the Output Shield failed, timed out, or answered in a wrong form; the result is a violation | Run `plugness backend test scanner` |
| PLG-9035 | C | error | Output Shield violations remain at the retry limit (`output_shield_block`) | Remove the flagged content |
| PLG-9036 | C | error | The delivery content changed after the check more often than the re-check limit (`unstable_content`) | Stop editing during delivery |
| PLG-9037 | C | error | `trail verify` found a hash, `prev_hash`, or sequence mismatch (`TRAIL_CHAIN_BROKEN`) | See the reported Domain and seq |
| PLG-9038 | C | error | The control command is not one of the five names (`CONTROL_UNKNOWN_COMMAND`) | Use one of the five commands |
| PLG-9039 | C | error | The issuer is not allowed to give this control command (`CONTROL_ISSUER_DENIED`) | Use an issuer listed in `Project.control.issuers` (ADR-019) |
| PLG-9040 | C | error | The control command is not valid in the current session state (`CONTROL_BAD_STATE`); when the stop flag is set the reason is `already_stopping` or `already_stopped` | Check the session state |
| PLG-9041 | C | error | Approval request `{id}` does not exist (`APPROVAL_NOT_FOUND`) | Check the request ID |
| PLG-9042 | C | error | Approval request `{id}` is already decided (`APPROVAL_ALREADY_DECIDED`) | None |
| PLG-9043 | C | error | The caller is not an operator and may not decide approval request `{id}` (`APPROVAL_NOT_AUTHORIZED`) | Use the operator token |
| PLG-9044 | C | error | A Live Config change targets an immutable or unannotated field (`LIVE_IMMUTABLE_FIELD`) | Change the source and run `plugness apply` |
| PLG-9045 | C | error | A Live Config change would relax a value beyond the start value (`LIVE_RELAXATION_REJECTED`) | Tighten the value instead |
| PLG-9046 | C | error | A Live Config change of grade `approval` has no valid approval ID (`LIVE_APPROVAL_REQUIRED`) | Request approval first |
| PLG-9047 | C | error | The Live Config lock was not acquired in time (`LIVE_LOCK_TIMEOUT`) | Retry |
| PLG-9048 | C | error | The Live Config file could not be replaced after bounded retry (`LIVE_WRITE_FAILED`) | Check file permissions |
| PLG-9049 | C | error | An operator operation was called without the operator token (`OPERATOR_TOKEN_REQUIRED`) | Provide the operator token |
| PLG-9050 | C | error | A change targets a session that has ended (`SESSION_ENDED`) | None |
| PLG-9051 | C | error | The usage row of a turn could not be written (`USAGE_WRITE_FAILED`) | Check the database |
| PLG-9052 | C | error | A delegation budget is larger than the headroom of the delegating agent (`BUDGET_EXCEEDS_PARENT`) | Lower the delegated budget |
| PLG-9053 | C | error | Reader cause `absent`: the requested item is not present (`READER_ABSENT`) | None |
| PLG-9054 | C | error | Reader cause `config_error`: the configuration cannot be read (`READER_CONFIG_ERROR`) | None |
| PLG-9055 | C | error | Reader cause `access_denied`: the caller may not read the item (`READER_ACCESS_DENIED`) | None |
| PLG-9056 | C | error | Reader cause `reader_failure`: internal failure of the Reader (`READER_FAILURE`) | None |
| PLG-9057 | C | error | The Live Config read failed after the allowed retries or passes (`live_read_failed`) | Check the Live Config file |
| PLG-9058 | C | error | A Ledger transition was rejected (`transition_rejected`, with a `cause`) | See the `cause` |
| PLG-9059 | C | error | A coordinator request carries an epoch that differs from the root task epoch (`stale_coordinator`) | Re-read the task epoch |
| PLG-9060 | C | error | The Run Fingerprint cannot be computed at session start step 4 (`fingerprint_failed`); the task stays `queued` | Check the host binary |
| PLG-9061 | C | error | The task could not be claimed at step 5: no row changed, or the concurrency or budget gate is closed | Retry later |
| PLG-9062 | C | error | The lease was lost or expired at the move to `running` | None |
| PLG-9063 | C | error | Artifacts or the Workcell diff could not be stored at the end of a session (`cleanup_failed`) | Free disk space |
| PLG-9064 | C | error | The task row could not be inserted at the end of step 3 | Check the database |
| PLG-9065 | C | error | Recovery routine R0 failed at daemon start; the daemon does not start | See the daemon log |
| PLG-9066 | C | error | Resume refused: the task is `queued` and has no stored session ID (`resume_no_session_id`); exit 3, the task is unchanged (DR-SVL-01) | Start a new attempt |
| PLG-9067 | C | error | Resume refused: the recomputed Blueprint hash differs from the stored hash (`blueprint_hash_mismatch`); the host is not started (DR-BPT-02) | Start a new session |
| PLG-9068 | C | error | A `steer` would make the active Steering exceed its limit (`steer_limit`); no Live Config change (DR-WKC-05) | Clear a Steering directive first |
| PLG-9069 | C | error | An artifact key breaks the key rules (`invalid_artifact_key`); nothing is written (DR-ART-01, DR-ART-06) | Fix the key |
| PLG-9070 | C | error | The checksum of an artifact read differs from the stored checksum (`checksum_mismatch`); no content is returned (DR-ART-03) | Restore the artifact or write a new version |
| PLG-9071 | C | error | A write to an existing artifact key was rejected (`already_exists`) (DR-ART-05) | Write a new version (`@v2`) |
| PLG-9072 | C | error | Removal of a Knowledge index version that a session has pinned was refused (`index_version_pinned`) (DR-KIX-04) | Remove it after the sessions end |
| PLG-9073 | C | error | A hash chain break was found in a shared notes file; later calls of the Agent are denied (`notes_chain_broken`) (DR-SWS-02) | Run `plugness trail verify` and review the notes |
| PLG-9074 | C | error | A hook call carried input that is not valid JSON, lacks a required field, or is larger than `hook.max_input` (`invalid_hook_input`); the call is denied (IF-HOST-03) | Check the host hook configuration |
| PLG-9075 | C | error | A hook call named an event that Plugness does not know (`unknown_event`); the call is denied (IF-HOST-03) | Check the host version and the generated hook entries |

### Conditional MCP directive transport

The core exposes the session-bound MCP resource `plugness://directive` via `resources/list` and `resources/read`. The resource is the current audited WorkingContext block, not a caller-supplied URI or alternate file loader. The default host adapter continues native context injection. A trusted integration may explicitly select `session_driver::McpContext` after qualifying that host version's resource-read and prompt-boundary behavior. In that mode, delivery progress advances only after an authenticated resource read; each new injection invalidates the previous read receipt. The next prompt must pass the core read guard. This source implementation does not replace the required host capability probe or claim that an unqualified host supports Plan C.
