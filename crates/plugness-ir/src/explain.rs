//! IR-52 explanations, including frontend and runtime conditions. Existing
//! curated core prose is preserved; explicit supplements use the normative
//! catalog condition as cause plus separately curated corrections/examples.
//! Unknown codes have no generic fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Explanation {
    pub code: &'static str,
    pub cause: &'static str,
    pub fix: &'static str,
    /// Examples identify fragments where they are not complete IR documents.
    pub example: &'static str,
}

const ENTRIES: &[Explanation] = &[
    Explanation {
        code: "PLG-3001",
        cause: "The IR version is not supported by this core.",
        fix: "Use a frontend that emits the supported version; do not merely relabel an incompatible document.",
        example: r#"Supported top-level fragment: {"irVersion":"plugness.dev/ir/v1alpha1"}. Recompile older or newer input with a compatible frontend."#,
    },
    Explanation {
        code: "PLG-3002",
        cause: "A required top-level IR member is missing, or an unknown member is present.",
        fix: "The root must contain exactly irVersion, frontend, inputs and resources. Put resource fields inside the appropriate resource spec.",
        example: "Remove a root-level description member. Descriptions are not a fifth IR root member; this explanation does not describe JSON syntax errors.",
    },
    Explanation {
        code: "PLG-3003",
        cause: "The IR exceeds the size, nesting or collection limit named by the diagnostic.",
        fix: "Reduce the indicated quantity to the reported limit. Project configuration cannot raise the parser's hard limits.",
        example: "An IR file larger than 8 MiB must be reduced to at most 8 MiB; changing Project.limits does not enlarge that input cap.",
    },
    Explanation {
        code: "PLG-3004",
        cause: "An IR number is fractional or outside the JSON safe integer range.",
        fix: "Use an integer from -9007199254740991 through 9007199254740991. Money fields that require decimal strings must remain strings.",
        example: r#"Class fragment: replace {"max_turns":2.5} with {"max_turns":2}. For a money field use its specified decimal-string type, not a floating-point JSON number."#,
    },
    Explanation {
        code: "PLG-3005",
        cause: "JSON null occurs in the IR, where null is forbidden even for optional fields.",
        fix: "Omit an unset optional member. Required members need a value of their specified type.",
        example: r#"Blueprint.spec fragment: omit "check":null entirely when no Check is selected; do not replace it with an empty name."#,
    },
    Explanation {
        code: "PLG-3101",
        cause: "A required envelope member is missing or invalid.",
        fix: "Use the envelope of the input format: source resources have apiVersion, kind, metadata.name and spec; compiled IR resources have kind, name, spec and optional origin.",
        example: "In compiled IR, use a resource fragment {\"kind\":\"Policy\",\"name\":\"review\",\"spec\":{\"rules\":[]}} rather than a source-format metadata object.",
    },
    Explanation {
        code: "PLG-3103",
        cause: "A resource kind is not one of the supported kind names.",
        fix: "Choose the exact case-sensitive kind from the reported list; a resource name does not define a new kind.",
        example: "Use kind Policy for a policy resource, not kind policy or Policies.",
    },
    Explanation {
        code: "PLG-3104",
        cause: "A resource spec contains a key that its schema does not define.",
        fix: "Correct the spelling using the resource schema, or remove the unsupported key. Do not move it to another arbitrary level.",
        example: r#"Blueprint.spec fragment: rename "instruction":"Review changes" to "instructions":"Review changes"."#,
    },
    Explanation {
        code: "PLG-3105",
        cause: "A resource spec lacks a required field.",
        fix: "Add the named field with the type and constraints required by that resource's schema.",
        example: r#"A minimal Blueprint.spec is {"instructions":"Review changes","tools":[],"shield":[]}; omitting instructions is invalid."#,
    },
    Explanation {
        code: "PLG-3106",
        cause: "A value has the wrong JSON type for its schema field.",
        fix: "Use the indicated type without implicit coercion between strings, numbers, lists and objects.",
        example: r#"Blueprint.spec fragment: replace "tools":"Read" with "tools":["Read"]. The latter is a list, not a comma-separated string."#,
    },
    Explanation {
        code: "PLG-3107",
        cause: "A value has the right general shape but violates an enum, pattern, range or other field constraint.",
        fix: "Follow the constraint and hint attached to the diagnostic; changing JSON type alone is not sufficient.",
        example: r#"Blueprint.spec.fence fragment: replace {"fs":"readonly"} with {"fs":"read_only"}."#,
    },
    Explanation {
        code: "PLG-3108",
        cause: "A resource name violates the Name syntax or its 64-character length bound.",
        fix: "Use a valid lowercase name and update references to the renamed resource.",
        example: "Rename Review_Main to review-main and update references that used Review_Main.",
    },
    Explanation {
        code: "PLG-3109",
        cause: "Two resources have the same kind and name in the compiled resource set.",
        fix: "Merge the intended definition or rename one resource and update its references.",
        example: "Two Policy resources named review conflict; rename the distinct second policy to review-extra.",
    },
    Explanation {
        code: "PLG-3110",
        cause: "A collection declared as a set contains a repeated element.",
        fix: "Keep each set member only once. Do not deduplicate an ordered list unless its schema also requires uniqueness.",
        example: "Replace a Blueprint tools fragment [\"Read\",\"Read\"] with [\"Read\"].",
    },
    Explanation {
        code: "PLG-3111",
        cause: "A field contains a value outside its enumerated vocabulary.",
        fix: "Use an exact allowed value, including its spelling and case.",
        example: "For Blueprint fence.fs, use read_only instead of readonly.",
    },
    Explanation {
        code: "PLG-3112",
        cause: "An IR key path lacks the required source origin coverage.",
        fix: "Correct the frontend to emit an origin entry covering the reported key path, preserving its real source location.",
        example: "When a frontend expands a source shorthand into a Policy, retain the shorthand source location for the generated fields instead of inventing a location in the IR output.",
    },
    Explanation {
        code: "PLG-3113",
        cause: "The IR resource set contains zero Projects or more than one Project.",
        fix: "Provide exactly one Project and combine intended project settings into that definition.",
        example: "A document containing two Project resources is invalid even if their names differ; retain one Project with the intended combined settings.",
    },
    Explanation {
        code: "PLG-3114",
        cause: "A field's presence or absence contradicts its conditional requirement.",
        fix: "Satisfy the condition for that field or remove it when the condition forbids it.",
        example: "With approvals.notify set to stdout, omit notify_target; with notify set to file, supply a valid project-relative notify_target.",
    },
    Explanation {
        code: "PLG-3115",
        cause: "A rule relating multiple fields or elements is violated.",
        fix: "Correct the relationship named by the diagnostic, not just the individual field types.",
        example: "For a Shield classifier, block_threshold 400 with flag_threshold 500 is invalid; choose block_threshold at least 500.",
    },
    Explanation {
        code: "PLG-4001",
        cause: "A named resource reference has no target of the required kind.",
        fix: "Define that resource or correct the reference to an existing resource of the required kind.",
        example: r#"If Blueprint.spec.policy is ["review"], include a Policy named review, for example {"kind":"Policy","name":"review","spec":{"rules":[]}}."#,
    },
    Explanation {
        code: "PLG-4002",
        cause: "Definitions from different source files conflict for the same resource identity.",
        fix: "Keep one effective definition or rename the distinct resource and its references; do not depend on file loading order.",
        example: "If two files both define Policy/review, remove the accidental duplicate or give the second policy a distinct name.",
    },
    Explanation {
        code: "PLG-4003",
        cause: "The referenced name exists, but it belongs to the wrong resource kind.",
        fix: "Point the field to a resource of the kind required by that field; a matching name alone is insufficient.",
        example: "A Blueprint's budget reference must name a Budget. A Policy named budget-main cannot satisfy budget: budget-main.",
    },
    Explanation {
        code: "PLG-4004",
        cause: "A Domain ID used by a resource is not declared in Project.spec.domains.",
        fix: "Declare the intended Domain in the Project or correct the reference to an existing Domain ID.",
        example: r#"Project.spec fragment: {"domains":[{"id":"team"}]}; a Blueprint using "domains":["team"] now refers to a declared Domain."#,
    },
    Explanation {
        code: "PLG-4005",
        cause: "A Connector SecretRef is not mapped in a Blueprint that exposes a tool of that Connector.",
        fix: "Include the referenced secret in that Blueprint's secrets mapping for the Connector, without embedding its plaintext value.",
        example: "If Connector database uses secret://database, every Blueprint exposing its tools must map that SecretRef under secrets.database.",
    },
    Explanation {
        code: "PLG-4006",
        cause: "A Connector SecretRef is not known to the configured secret backend during planning.",
        fix: "Provision the intended secret in the backend or correct the reference; a Blueprint mapping alone does not create the secret.",
        example: "Mapping secret://database in a Blueprint still requires the database secret to exist in the configured backend.",
    },
    Explanation {
        code: "PLG-4007",
        cause: "A Watch alarm names a metric outside the metric catalog.",
        fix: "Choose an actual catalog metric with the meaning and unit needed for the alarm.",
        example: "Correct an invented metric name using the metric catalog instead of adding an arbitrary metric string to Watch.",
    },
    Explanation {
        code: "PLG-5101",
        cause: "A resource value exceeds the applicable Project limit.",
        fix: "Reduce the resource value to the bound, or have the authorized configuration owner deliberately change the Project limit.",
        example: "With a session budget limit of 10 USD, a 12 USD Budget exceeds the limit; reduce that Budget to at most 10 USD.",
    },
    Explanation {
        code: "PLG-5102",
        cause: "A Project limit applies to a bound that the resource leaves unset.",
        fix: "Declare the missing bound within the limit; an omitted bound is not treated as zero or unlimited permission.",
        example: "When a Project session budget limit exists, attach a Budget with a session bound to a Blueprint that otherwise has no budget.",
    },
    Explanation {
        code: "PLG-6001",
        cause: "A read-only filesystem fence is combined with a write-class tool in a Blueprint.",
        fix: "Remove the write tool or deliberately choose the workcell filesystem mode when writes are intended.",
        example: r#"Read-only Blueprint.spec fragment: {"instructions":"Review only","tools":["Read"],"shield":[],"fence":{"fs":"read_only"}}. Do not add Write to this tool list."#,
    },
    Explanation {
        code: "PLG-6002",
        cause: "A tool reference contains a wildcard, although tool names must be listed exactly.",
        fix: "Replace the wildcard entry with the exact names of the tools that are intended to be available.",
        example: r#"Blueprint.spec fragment: replace "tools":["Read*"] with "tools":["Read"] when Read is the intended tool."#,
    },
    Explanation {
        code: "PLG-6003",
        cause: "An earlier rule in the same evaluation list covers a later rule, so the later rule cannot be reached.",
        fix: "Place the intended exception before the broader rule, or remove the unreachable rule.",
        example: "If an unconditional deny for Reader precedes a Reader allow for operation=read, move the narrow allow first only when that exception is intended.",
    },
    Explanation {
        code: "PLG-6004",
        cause: "An allow rule for a shell tool has no effective positive command restriction.",
        fix: "Restrict the allowed executable and arguments using an available argv extractor. A matcher inside not is not a positive command restriction.",
        example: r#"For a tool with an argv extractor, constrain the intended command with an argv pattern such as ["git","status","**"] instead of allowing every command."#,
    },
    Explanation {
        code: "PLG-6005",
        cause: "The static secret scan identified a value that resembles a plaintext credential. The value is deliberately not printed.",
        fix: "Remove the credential from configuration, store it in the secret store, and use a SecretRef only in fields that permit one.",
        example: r#"In a Connector field that accepts SecretRef, use "target":"secret://database" and keep the credential in the secret store. Do not paste the credential into instructions or diagnostic messages."#,
    },
    Explanation {
        code: "PLG-6006",
        cause: "Resource links form a cycle where an acyclic relationship is required.",
        fix: "Remove or redirect an edge in the cycle shown by the diagnostic.",
        example: "For the reported cycle a -> b -> a, remove b -> a if b does not need that dependency; merely renaming a preserves the cycle.",
    },
    Explanation {
        code: "PLG-6007",
        cause: "A Connector exposes a free-form SQL, URL, command or path argument instead of constraining the operation.",
        fix: "Use fixed SQL with named value parameters, a fixed HTTP base URL, a literal executable, or a fixed initial path directory as appropriate. Parameter binding alone is not a guarantee of runtime authorization or SQL safety.",
        example: "Replace a caller-supplied entire SQL statement with a fixed SELECT statement containing :customer_id and expose only the customer_id value as an argument.",
    },
    Explanation {
        code: "PLG-6008",
        cause: "A Blueprint requirement lowers a requirement established by the Project.",
        fix: "Remove the Blueprint override to inherit the Project requirement, or choose an equal or stronger level.",
        example: "If the Project requires a stronger policy enforcement level, omit the Blueprint's weaker policy requirement rather than weakening the Project to accommodate it.",
    },
    Explanation {
        code: "PLG-6009",
        cause: "A resource of a checked kind is defined but never referenced.",
        fix: "Reference the resource from the intended consumer, or remove the unused definition.",
        example: "A Policy named review intended for a Blueprint must appear in that Blueprint's policy list; defining the Policy alone does not attach it.",
    },
    Explanation {
        code: "PLG-6010",
        cause: "A Blueprint enables web access or egress networking without referencing an Egress resource.",
        fix: "Reference an appropriate Egress resource, or disable both web access and egress networking when neither is needed.",
        example: "Turning web off alone does not resolve the error if fence.net remains egress; provide the Egress reference or turn that networking mode off too.",
    },
    Explanation {
        code: "PLG-6011",
        cause: "Paths assigned to different Domains overlap.",
        fix: "Give the Domains disjoint path trees, including avoiding parent and child directory overlaps.",
        example: "Use separate directories team-a and team-b instead of assigning src to one Domain and src/private to another.",
    },
    Explanation {
        code: "PLG-6012",
        cause: "A Blueprint lists a shell tool while its shell fence is off.",
        fix: "Remove the shell tool, or explicitly enable the shell fence when shell execution is intended.",
        example: "For a review-only Blueprint with fence.shell off, remove the listed shell tool and retain only the required non-shell tools.",
    },
    Explanation {
        code: "PLG-6013",
        cause: "A rule uses an argv, path or url matcher without an available extractor for that exact tool and matcher kind.",
        fix: "Configure an appropriate extractor, select another tool, or use arg with a JSON pointer that matches the documented tool input. Missing extraction stays unknown, including under not.",
        example: r#"When a tool input actually has an operation field, a condition fragment can be {"arg":{"pointer":"/operation","equals":"read"}} instead of guessing that the tool supports an argv matcher."#,
    },
    Explanation {
        code: "PLG-6014",
        cause: "A Connector write tool lacks idempotency or status metadata needed to reason about retries and completion.",
        fix: "Declare a meaningful idempotency key and status operation supported by the service. Asking for approval does not itself supply this metadata.",
        example: "For a payment creation tool, bind a stable request identifier as the idempotency key and provide an operation that queries the resulting payment status before retrying an uncertain result.",
    },
    Explanation {
        code: "PLG-6015",
        cause: "A Blueprint handle is duplicated, or its Domain is outside the Blueprint's declared Domains.",
        fix: "Make handles unique and assign each handle to a Domain allowed by that Blueprint.",
        example: "Rename one of two handles named reviewer, and ensure a handle assigned to team uses a Blueprint whose domains list includes team.",
    },
    Explanation {
        code: "PLG-6016",
        cause: "The selected class model has no pricing entry in the applicable Budget.",
        fix: "Add accurate pricing for that model under Budget pricing.models, or select a class with a priced model.",
        example: "When the standard class selects model m, include an entry for m in the referenced Budget's pricing.models; pricing only model n does not cover m.",
    },
    Explanation {
        code: "PLG-6017",
        cause: "A Brief uses a template variable or instance value key that is absent from its variable declarations.",
        fix: "Declare each intended variable in required or optional, or correct the template or value key to match a declaration.",
        example: "If a template uses customer_name, declare customer_name as required when every instance must supply it; a declaration for customer does not cover customer_name.",
    },
    Explanation {
        code: "PLG-6018",
        cause: "Egress.allow contains an IP literal, but that list is for host names.",
        fix: "Move intended IP permissions to allow_ip and retain host names in allow.",
        example: r#"Egress.spec fragment: use "allow_ip":["192.0.2.10"] instead of putting "192.0.2.10" in allow."#,
    },
    Explanation {
        code: "PLG-6019",
        cause: "The Operations lease is shorter than three heartbeat intervals.",
        fix: "Set the lease to at least three times the heartbeat, or reduce the heartbeat while preserving that relationship.",
        example: "A 10s heartbeat requires a lease of at least 30s; a 20s lease is too short.",
    },
    Explanation {
        code: "PLG-6020",
        cause: "A Blueprint uses caching without the required read-only filesystem and absence of write tools.",
        fix: "Make the Blueprint read-only and remove write tools, or remove caching when it must perform writes.",
        example: "A cached Blueprint that lists Write must stop using Write and use fence.fs read_only, or have its cache configuration removed.",
    },
    Explanation {
        code: "PLG-6021",
        cause: "An Extension does not declare code_sha256 to pin its code contents.",
        fix: "Compute and record the Extension directory hash using the specified Annex C.8.3 directory-hashing procedure.",
        example: "For an Extension containing main and helper files, hash the directory by the defined procedure; the hash of main alone is not the Extension code_sha256.",
    },
    Explanation {
        code: "PLG-6022",
        cause: "More than one Operations resource or more than one Watch resource is defined.",
        fix: "Keep at most one resource of each singleton kind, merging the intended settings without duplicate identifiers.",
        example: "Combine alarms from two Watch resources into one Watch; a single Operations and a single Watch may coexist.",
    },
    Explanation {
        code: "PLG-6023",
        cause: "A delegation entry grants a tool that the target Blueprint does not list.",
        fix: "Remove the unsupported grant or deliberately add the tool to the target Blueprint when it should have that capability.",
        example: "If worker lists only Read, a delegation to worker must not grant Write; reduce the grant to Read when the worker should remain read-only.",
    },
    Explanation {
        code: "PLG-6024",
        cause: "The selected Knowledge mode needs an index backend that the Project has not configured.",
        fix: "Configure Project.backends.index.extension to reference a suitable Extension, or use keyword mode when indexing is not needed.",
        example: "For keyword-only retrieval, select keyword mode instead of retaining an index-dependent mode without an index backend.",
    },
    Explanation {
        code: "PLG-6025",
        cause: "A Shield uses a classifier without a configured classifier backend.",
        fix: "Configure Project.backends.classifier.extension with a suitable Extension, or remove the classifier-dependent Shield condition.",
        example: "A classifier condition cannot run merely because an index backend exists; configure the separate classifier backend for that condition.",
    },
    Explanation {
        code: "PLG-6026",
        cause: "A syntactically valid ProjectPath in fence.fs paths resolves through links or junctions outside both the project root and declared shared paths.",
        fix: "Move the resolved target under an allowed root or declare the intended shared path. Absolute paths, drive letters and .. segments instead fail the schema first.",
        example: "A project-relative data directory that is a junction to an undeclared external directory still escapes the root; replace the junction with an in-root directory or configure the permitted shared path.",
    },
    Explanation {
        code: "PLG-6027",
        cause: "The catalog describes multiple Domain entries marked default. The current Project IR instead represents the default with a single default_domain field.",
        fix: "Select one declared Domain as Project.default_domain. Do not add default flags to Domain entries in the current IR schema.",
        example: r#"Project.spec fragment: {"domains":[{"id":"team"}],"default_domain":"team"}. Domain entries with "default":true are not accepted by the current schema."#,
    },
    Explanation {
        code: "PLG-6028",
        cause: "A Blueprint lists a delegation tool without any delegation targets.",
        fix: "Add the intended nonempty delegate table or remove delegation tools when delegation is not needed.",
        example: r#"If delegate is absent or [], remove plugness_delegate from tools. An empty delegate list does not enable that tool."#,
    },
    Explanation {
        code: "PLG-6029",
        cause: "An alarm window is shorter than the 60-second alarm evaluation cycle.",
        fix: "Lengthen the window to accommodate evaluation of the intended alarm condition.",
        example: "Replace a 30s alarm window with 120s when two evaluations within the window are intended.",
    },
    Explanation {
        code: "PLG-6030",
        cause: "A static prompt section contains time, randomness or session-specific data that changes the shared byte prefix.",
        fix: "Keep static sections stable and move volatile values into the designated per-session section.",
        example: "Move the current session timestamp out of a shared static instruction block into the session-specific context.",
    },
    Explanation {
        code: "PLG-7001",
        cause: "The required enforcement level exceeds the maximum level the selected host can achieve.",
        fix: "Choose a host or isolation mechanism that can meet the requirement; lower the requirement only after deliberately accepting the weaker guarantee.",
        example: "A component requiring L2 cannot be satisfied by a host whose maximum for that component is L1.",
    },
    Explanation {
        code: "PLG-7002",
        cause: "Measured enforcement for a component is below its required level.",
        fix: "Diagnose the failed or weak mechanism, restore the required protection and repeat the capability probes.",
        example: "If the requirement is L2 but a probe measures L1, changing the declared level to L2 does not supply the missing protection.",
    },
    Explanation {
        code: "PLG-7003",
        cause: "A component's declared enforcement level differs from the measured level.",
        fix: "Review the declaration and probe evidence, then correct the declaration or the underlying mechanism.",
        example: "A declaration of L2 with a measured L1 remains a discrepancy even when the required level is only L1.",
    },
    Explanation {
        code: "PLG-7004",
        cause: "The observed host version is outside the capability manifest's supported range.",
        fix: "Use a supported host version or obtain a reviewed manifest that covers the actual version and mechanisms.",
        example: "After a host upgrade beyond the manifest range, install a supported version or validate an updated manifest; do not relabel the observed version.",
    },
    Explanation {
        code: "PLG-7005",
        cause: "No capability manifest is available for the selected host.",
        fix: "Install the matching bundled host manifest before planning; unknown capabilities cannot be assumed to pass.",
        example: "Selecting a host without its hosts/<host>.yaml data does not justify copying a different host's manifest and changing its name.",
    },
    Explanation {
        code: "PLG-7006",
        cause: "The configured hook timeout exceeds the selected host's hook timeout.",
        fix: "Reduce Project hooks.timeout to the host limit and ensure hook work fits within that deadline.",
        example: "For a host with a 2s hook limit, configure hooks.timeout to at most 2s instead of 5s.",
    },
    Explanation {
        code: "PLG-7007",
        cause: "A Blueprint requests a tool that the selected host does not provide.",
        fix: "Use a tool supported by that host, remove the unnecessary tool or choose an appropriate host.",
        example: "A Blueprint listing a tool present only on another host must change its tool list before planning for the current host.",
    },
    Explanation {
        code: "PLG-7008",
        cause: "The host's built-in tool does not support the requested argument-level control.",
        fix: "Disable the broad built-in shell tool and expose the required bounded action through a Private Connector with an enforceable interface.",
        example: "Expose a fixed repository-status action rather than retaining a general shell tool and assuming its arguments can be filtered.",
    },
    Explanation {
        code: "PLG-7009",
        cause: "The generated instruction block consumes a large fraction of the host's instruction limit.",
        fix: "Shorten repetitive or unnecessary instructions while preserving the rules the agent needs.",
        example: "Remove repeated copies of the same guidance before the instruction block reaches the host size cap.",
    },
    Explanation {
        code: "PLG-7010",
        cause: "No mechanism for a required control has passed its capability probe.",
        fix: "Run the relevant diagnostics, correct the mechanism and obtain passing probe evidence before relying on that control.",
        example: "A configured firewall that fails the egress probe is not a passing egress mechanism merely because its configuration file exists.",
    },
    Explanation {
        code: "PLG-7011",
        cause: "A Class selects a model or effort level absent from the host manifest.",
        fix: "Choose a model and effort combination listed by that host's manifest.",
        example: "A model listed for one host does not make it available on a second host whose manifest omits it.",
    },
    Explanation {
        code: "PLG-7012",
        cause: "A Blueprint needs a Knowledge index but no usable index exists at session start.",
        fix: "Build the required index with plugness knowledge build before starting the session.",
        example: "Adding a Knowledge reference to a Blueprint does not create its index; build that index before launching the session.",
    },
    Explanation {
        code: "PLG-8001",
        cause: "An IR value cannot be represented by the required canonical JSON encoding.",
        fix: "Correct the value at the reported path, revalidate the IR, and canonicalize again before hashing.",
        example: "Replace a fractional max_turns value with a valid integer and validate it again; hashing the original noncanonical JSON is not a recovery procedure.",
    },
    Explanation {
        code: "PLG-8002",
        cause: "Frontend output exceeds the protocol output limit enforced by the core.",
        fix: "Reduce the emitted response to the reported limit and keep human-readable logging out of protocol stdout.",
        example: "Stop emitting repeated copies of the compiled resources in a response; emit the required result once within the configured output bound.",
    },
    Explanation {
        code: "PLG-8003",
        cause: "The core could not write the compiled snapshot file.",
        fix: "Resolve the reported storage or permission failure and retry through the core; do not edit a content-addressed snapshot in place.",
        example: "Free space on the snapshot volume after a disk-full error, then rerun compilation so the complete snapshot is written before activation.",
    },
    Explanation {
        code: "PLG-8004",
        cause: "The core could not write the origin sidecar associated with the compiled snapshot.",
        fix: "Restore writable storage for the origin file and retry the operation through the core.",
        example: "Correct a read-only origin output directory and rerun; a snapshot without its required origin sidecar is not a completed publication.",
    },
    Explanation {
        code: "PLG-8005",
        cause: "The core could not atomically replace the active references file after preparing publication.",
        fix: "Resolve the reported filesystem failure and retry the atomic publication. Do not manually switch only part of the active references.",
        example: "If a Windows sharing lock prevents replacement, close the process holding that file and retry through the core while retaining the previous active references.",
    },
    Explanation {
        code: "PLG-8101",
        cause: "Two fresh frontend compilations produced different canonical resources hashes for the same inputs.",
        fix: "Remove unrecorded time, randomness or unstable ordering from resource generation and repeat the determinism check.",
        example: "Do not insert the current timestamp into a generated resource on every compile. JSON object key order alone is normalized by canonicalization.",
    },
    Explanation {
        code: "PLG-8102",
        cause: "The frontend executable hash differs from the pinned frontend lock entry.",
        fix: "Restore the pinned executable or review the replacement and update the lock using the supported locking workflow.",
        example: "After an unintended executable replacement, reinstall the pinned build; do not copy the observed hash into the lock merely to silence the mismatch.",
    },
    Explanation {
        code: "PLG-8103",
        cause: "The frontend protocol or supported IR version range is incompatible with this core.",
        fix: "Install a frontend build whose handshake declares a compatible protocol and IR version range.",
        example: "A frontend that only emits a newer unsupported IR version needs a compatible build; relabeling its output as the current version does not make its schema compatible.",
    },
    Explanation {
        code: "PLG-8104",
        cause: "The frontend did not complete the requested operation within its timeout.",
        fix: "Remove hangs or unnecessary work in the frontend and ensure the operation completes within the configured deadline.",
        example: "A compile waiting indefinitely for network input must terminate or use bounded work; retrying the same hang does not fix the timeout.",
    },
    Explanation {
        code: "PLG-8201",
        cause: "The frozen golden image differs from the current sources.",
        fix: "Review the source changes, then create the intended new frozen image with plugness freeze, or restore the sources matching the existing image.",
        example: "After deliberately changing a Policy, review the resulting configuration before freezing a replacement image; do not edit the recorded hash to hide the difference.",
    },
    Explanation {
        code: "PLG-8202",
        cause: "A golden image is missing a required part.",
        fix: "Recreate a complete frozen image from the intended sources and dependencies; do not fill missing evidence with invented values.",
        example: "An image missing a required locked dependency must be rebuilt with that dependency available before it can be verified.",
    },
    Explanation {
        code: "PLG-8301",
        cause: "Frontend detection found no matching frontend or more than one matching frontend.",
        fix: "Provide a supported entry file and installed frontend; when detection is ambiguous, explicitly select the intended frontend.",
        example: "If both YAML and Onto entry files are detected, select the intended frontend with --frontend rather than relying on detection order.",
    },
    Explanation {
        code: "PLG-8302",
        cause: "The frontend process or protocol exchange failed for the reason reported by the diagnostic.",
        fix: "Correct the reported process or protocol failure. Emit only valid protocol messages on stdout and send human-readable logs to stderr.",
        example: "A startup banner on stdout corrupts the JSON protocol stream; move the banner to stderr and leave stdout for protocol messages.",
    },
    Explanation {
        code: "PLG-8401",
        cause: "Workcell setup failed because its path, root, base commit, mode, copy or reuse state was invalid.",
        fix: "Correct the specific setup cause while keeping the Workcell root and base revision consistent with the requested mode.",
        example: "Worktree mode requires a Git repository and a resolvable base commit; use an actual repository revision rather than an unknown commit name.",
    },
    Explanation {
        code: "PLG-8402",
        cause: "The Workcell diff or artifact could not be saved, so the Workcell is retained.",
        fix: "Restore writable storage or free space, then recover the retained Workcell's output before retention expires.",
        example: "After a disk-full failure, free space and save the retained diff instead of deleting the only remaining Workcell copy.",
    },
    Explanation {
        code: "PLG-8403",
        cause: "The host-reported tools differ from the Blueprint Tool Port's exact list.",
        fix: "Correct host tool options or the intended Blueprint list, then verify that both missing and extra tools are resolved.",
        example: "If the Blueprint grants only Read but the host also exposes Write, disable Write before accepting that host tool inventory.",
    },
    Explanation {
        code: "PLG-8404",
        cause: "The host failed to start or its required options could not be applied, including isolation from user-global configuration.",
        fix: "Inspect host diagnostics and correct startup or controlled-option handling before starting the session.",
        example: "If the host reads a user-global configuration despite the controlled launch settings, fix that isolation failure instead of accepting the launch as configured.",
    },
    Explanation {
        code: "PLG-8405",
        cause: "An Egress Proxy, connector gateway or Credential Broker could not start.",
        fix: "Resolve the service startup cause, such as an occupied port, and verify that the intended service starts.",
        example: "If a required port is in use, release it or select a permitted free port rather than running without the gateway.",
    },
    Explanation {
        code: "PLG-8406",
        cause: "A Connector's observed hash differs from its declared pin or packs.lock, so it is not loaded.",
        fix: "Restore the expected connector or review the changed contents and update the lock through plugness pack lock.",
        example: "An unexpected connector replacement should be restored; copying its new hash into a lock without reviewing the replacement does not establish trust.",
    },
    Explanation {
        code: "PLG-8407",
        cause: "The Brief could not be rendered or a required value was missing during session startup.",
        fix: "Correct the template and supply all required declared values before starting the session.",
        example: "If customer_name is a required Brief variable, supply that value in the instance rather than leaving its template substitution unresolved.",
    },
    Explanation {
        code: "PLG-8408",
        cause: "A backend adapter failed its contract tests and cannot be loaded.",
        fix: "Run plugness backend test for that backend and fix the reported adapter behavior before loading it.",
        example: "An adapter returning a malformed response must implement the required response shape and pass the backend tests; renaming the adapter does not resolve the failure.",
    },
];

pub fn lookup(code: &str) -> Option<Explanation> {
    ENTRIES
        .iter()
        .find(|entry| entry.code == code)
        .copied()
        .or_else(|| crate::explain_catalog::lookup(code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn curated_entries_are_core_owned_and_unknown_codes_have_no_fallback() {
        let mut codes = std::collections::BTreeSet::new();
        for entry in ENTRIES {
            assert!(codes.insert(entry.code));
            let definition = plugness_types::errors::lookup(entry.code).unwrap();
            assert!(definition.owner.split(',').any(|owner| owner.trim() == "C"));
            for text in [entry.cause, entry.fix, entry.example] {
                assert!(!text.trim().is_empty());
            }
            assert_eq!(lookup(entry.code), Some(*entry));
        }
        assert!(lookup("PLG-1001").is_some());
        assert!(lookup("PLG-9999").is_none());
        assert!(lookup("PLG-9022").is_some());
        assert!(ENTRIES.windows(2).all(|pair| pair[0].code < pair[1].code));
    }

    #[test]
    fn every_core_configuration_code_has_a_curated_explanation() {
        for definition in plugness_types::errors::ERROR_CATALOG {
            if definition.code < "PLG-9000"
                && definition.owner.split(',').any(|owner| owner.trim() == "C")
            {
                assert!(lookup(definition.code).is_some(), "{}", definition.code);
            }
            assert!(lookup(definition.code).is_some(), "{}", definition.code);
        }
    }

    #[test]
    fn every_registered_code_has_explicit_cause_fix_and_example_without_duplicates() {
        let mut seen = std::collections::BTreeSet::new();
        for entry in ENTRIES {
            assert!(seen.insert(entry.code));
        }
        for &(code, fix, example) in crate::explain_catalog::SUPPLEMENTS {
            assert!(seen.insert(code), "duplicate explanation {code}");
            assert!(
                plugness_types::errors::lookup(code).is_some(),
                "unknown supplement {code}"
            );
            assert!(!fix.trim().is_empty() && !example.trim().is_empty());
        }
        assert_eq!(seen.len(), plugness_types::errors::ERROR_CATALOG.len());
        for definition in plugness_types::errors::ERROR_CATALOG {
            let explanation = lookup(definition.code).unwrap();
            assert_eq!(explanation.code, definition.code);
            for text in [explanation.cause, explanation.fix, explanation.example] {
                assert!(!text.trim().is_empty(), "{}", definition.code);
            }
        }
        for invalid in ["", "PLG-9999", "PLG-9022extra", "plg-9022"] {
            assert!(lookup(invalid).is_none());
        }
        assert!(lookup("PLG-2007").unwrap().fix.contains("UTF-8"));
        assert!(lookup("PLG-9060").unwrap().example.contains("queued"));
        assert!(lookup("PLG-9070").unwrap().example.contains("checksum"));
    }

    #[test]
    fn envelope_and_conditional_examples_match_the_current_ir() {
        let blueprint = crate::schema::resource_schema("Blueprint").unwrap();
        assert!(blueprint.validate(&json!({"instructions":"Query database", "tools":[], "shield":[], "secrets":{"database":["secret://database"]}})).is_empty());
        let project = crate::schema::resource_schema("Project").unwrap();
        let mut spec = json!({"domains":[{"id":"team"}], "classes":{"standard":{"model":"m","max_turns":20}},"approvals":{"notify":"stdout"}});
        assert!(project.validate(&spec).is_empty());
        spec["approvals"]["notify_target"] = json!("approvals.log");
        assert!(
            crate::schema::validate_spec("Project", "main", &spec)
                .unwrap()
                .iter()
                .any(|error| error.code == "PLG-3114")
        );
        spec["approvals"]["notify"] = json!("file");
        assert!(project.validate(&spec).is_empty());
        assert!(
            crate::schema::validate_spec("Project", "main", &spec)
                .unwrap()
                .is_empty()
        );
        let mut doc = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"0".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"main","spec":spec},{"kind":"Policy","name":"review","spec":{"rules":[]}}]});
        assert!(crate::document::structural_errors(&doc).is_empty());
        doc["resources"][1]["metadata"] = json!({"name":"review"});
        assert!(
            crate::document::structural_errors(&doc)
                .iter()
                .any(|error| error.code == "PLG-3101")
        );
    }

    #[test]
    fn semantic_and_frontend_failure_explanations_are_curated() {
        for number in (6001..=6029)
            .chain(8001..=8005)
            .chain(8101..=8104)
            .chain(8301..=8302)
        {
            assert!(lookup(&format!("PLG-{number}")).is_some());
        }
        let project = crate::schema::resource_schema("Project").unwrap();
        let corrected = json!({"domains":[{"id":"team"}],"default_domain":"team","classes":{"standard":{"model":"m","max_turns":20}}});
        assert!(project.validate(&corrected).is_empty());
        let mut unsupported = corrected;
        unsupported["domains"][0]["default"] = json!(true);
        assert!(!project.validate(&unsupported).is_empty());

        let egress = crate::schema::resource_schema("Egress").unwrap();
        assert!(
            egress
                .validate(&json!({"allow":[],"allow_ip":["192.0.2.10"]}))
                .is_empty()
        );
        let corrected =
            json!({"resources":[{"kind":"Blueprint","spec":{"tools":["Read"],"delegate":[]}}]});
        assert!(crate::semantic::delegation_tool_errors(&corrected).is_empty());
        let mut unsupported = corrected;
        unsupported["resources"][0]["spec"]["tools"] = json!(["plugness_delegate"]);
        assert_eq!(
            crate::semantic::delegation_tool_errors(&unsupported)[0].code,
            "PLG-6028"
        );
    }

    #[test]
    fn documented_corrections_use_actual_schema_shapes() {
        let blueprint = crate::schema::resource_schema("Blueprint").unwrap();
        for spec in [
            json!({"instructions":"Review changes","tools":[],"shield":[]}),
            json!({"instructions":"Review only","tools":["Read"],"shield":[],"fence":{"fs":"read_only"}}),
        ] {
            assert!(blueprint.validate(&spec).is_empty());
        }
        assert!(!blueprint.validate(&json!({"tools":[]})).is_empty());
        assert!(
            !blueprint
                .validate(&json!({"instructions":"Review","tools":"Read"}))
                .is_empty()
        );
        assert!(
            !blueprint
                .validate(&json!({"instructions":"Review","tools":[],"fence":{"fs":"readonly"}}))
                .is_empty()
        );
        let policy = crate::schema::resource_schema("Policy").unwrap();
        assert!(policy.validate(&json!({"rules":[{"id":"read","tool":"Reader","match":{"arg":{"pointer":"/operation","equals":"read"}},"decide":"allow"}]})).is_empty());
        assert!(
            crate::schema::resource_schema("Project")
                .unwrap()
                .validate(&json!({"domains":[{"id":"team"}],"classes":{"standard":{"model":"m","max_turns":20}}}))
                .is_empty()
        );
        assert!(
            lookup("PLG-3001")
                .unwrap()
                .example
                .contains(plugness_types::IR_VERSION)
        );
    }
}
