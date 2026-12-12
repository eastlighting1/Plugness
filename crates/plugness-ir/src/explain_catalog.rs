//! Explicit catalog-wide IR-52 supplements. Cause is the normative error
//! catalog condition, not a guessed fallback. Each known code has a separately
//! curated correction and example; unknown codes still have no explanation.
use crate::explain::Explanation;

pub(super) const SUPPLEMENTS: &[(&str, &str, &str)] = &[
    ("PLG-9001","Restore the protected hook connection or repair the direct core failure; do not bypass the denied action.","A stopped daemon with an unavailable state store cannot authorize Read; restore the store and retry through Plugness."),
    ("PLG-9002","Rebuild and apply a validated snapshot before retrying the session.","A snapshot file no longer matches its digest; run validation and plugness apply instead of editing the stored snapshot."),
    ("PLG-9003","Review the changed configuration, validate it, and run plugness apply.","Changing a tracked policy source after apply invalidates freshness until a new snapshot is applied."),
    ("PLG-9004","Restore Live state from verified history or repair its integrity through operator recovery.","A truncated Live document must not be interpreted as an absent override."),
    ("PLG-9005","Restore writable, healthy Trail storage before retrying the action.","A full disk prevents a decision record; free space and retry rather than execute an unrecorded allow."),
    ("PLG-9006","Inspect the named extension failure and repair or replace the pinned extension before retrying.","A policy extension times out; its missing answer cannot become allow."),
    ("PLG-9007","Review the requested action and add a narrowly matching policy rule only when authorized.","Read of src/a.rs has no matching rule; an unrelated Bash rule does not authorize it."),
    ("PLG-9008","Use a host with verified enforcement meeting the configured requirement.","A session requiring FNC L2 cannot attach with a measured FNC L1 host."),
    ("PLG-9009","Select the session's intended Domain and avoid cross-Domain requests.","A payments session rejects a request labelled billing."),
    ("PLG-9010","Start or attach the host through the trusted Plugness lifecycle before sending hooks.","A host-provided session string without a protected attach record is not an authenticated session."),
    ("PLG-9011","Inspect the internal failure and retry only after the core is healthy.","A panic during policy evaluation returns a denial instead of assuming a successful decision."),
    ("PLG-9012","Respect the stop and start a new authorized session if more work is needed.","A stopped session cannot resume tool execution by clearing a local host flag."),
    ("PLG-9013","Review the connector tool schema change and apply a newly validated configuration.","A connector adds a required input field after pinning; the previous schema does not authorize the changed tool."),
    ("PLG-9014","Request fresh operator approval if the action is still needed.","An unanswered approval past its deadline is denied and cannot be consumed later."),
    ("PLG-9015","Follow the named policy denial; an operator may review a narrow configuration change.","A protected-path Write matches policy/no-secrets and is denied."),
    ("PLG-9016","Use a tool exposed by the admitted Blueprint or request an authorized configuration change.","A Read-only Tool Port cannot invoke Write even if a policy would allow it."),
    ("PLG-9017","Keep the action inside the declared filesystem, network and shell fence.","A write outside the Workcell remains blocked even when its policy rule matches."),
    ("PLG-9018","Keep the request offline or obtain an authorized configuration allowing Web access.","WebFetch remains denied while the Blueprint's web setting is off."),
    ("PLG-9019","Delegate only to a declared target within the allowed delegation chain.","A worker cannot delegate to an undeclared admin Blueprint."),
    ("PLG-9020","Review the flagged input and the Shield action before proceeding.","A flagged write under on_flag deny is blocked; the host must not strip the flag."),
    ("PLG-9021","Select an explicit valid Domain or configure one unambiguous default.","A project with several Domains and no default requires an explicit Domain at session start."),
    (
        "PLG-1001",
        "Select the project root or create an entry file with plugness init.",
        "Starting in an unrelated directory finds no plugness.yaml; run from the intended project.",
    ),
    (
        "PLG-1002",
        "Keep resolved references inside the project root.",
        "A reference to ../outside/policy.yaml escapes the root; move the resource below the root and reference it there.",
    ),
    (
        "PLG-1003",
        "Remove a reference edge from the reported cycle.",
        "a.yaml includes b.yaml and b.yaml includes a.yaml; keep only one direction.",
    ),
    (
        "PLG-1004",
        "Restore the referenced file and ensure it is readable by the process.",
        "An include names deleted rules.yaml; restore it or remove the include.",
    ),
    (
        "PLG-1005",
        "Split the oversized input into smaller supported resources.",
        "A file above the configured byte limit must be reduced before parsing; retrying unchanged bytes does not help.",
    ),
    (
        "PLG-1006",
        "Replace the escaping link or junction with content inside the project.",
        "config/rules is a junction to another drive outside the root; copy the intended rules into the project.",
    ),
    (
        "PLG-1007",
        "Use a project-relative POSIX path without parent traversal or Windows reserved names.",
        "Use config/policy.yaml rather than ../policy.yaml or config/CON.yaml.",
    ),
    (
        "PLG-1101",
        "Pin the pack reference to an explicit integer version.",
        "Use plugness:pack/starter@1 rather than plugness:pack/starter.",
    ),
    (
        "PLG-1102",
        "Choose a pack listed by plugness pack list.",
        "A misspelled starterr pack is unknown; select the available starter pack.",
    ),
    (
        "PLG-1103",
        "Choose an available version of the named pack.",
        "When starter is available only at version 1, starter@99 cannot be resolved.",
    ),
    (
        "PLG-1201",
        "Review the changed pack content, then explicitly refresh packs.lock with plugness pack lock.",
        "Replacing a bundled pack while keeping the old lock requires review; validation must not silently rewrite the lock.",
    ),
    (
        "PLG-1301",
        "Correct the include pattern or provide a matching file.",
        "spec.include names rules/*.yaml but the directory is empty; add the intended files or remove the include.",
    ),
    (
        "PLG-1401",
        "Map the import through the local catalog instead of fetching a remote resource.",
        "An https ontology import must resolve to an approved local file through the catalog.",
    ),
    (
        "PLG-1402",
        "Add an explicit local catalog mapping for the imported IRI.",
        "An import of urn:example:tools has no mapping; map that exact IRI to its local ontology file.",
    ),
    (
        "PLG-2001",
        "Keep one value for the duplicated YAML mapping key.",
        "Two class keys in one Blueprint mapping are ambiguous; remove the unintended key.",
    ),
    (
        "PLG-2002",
        "Replace YAML aliases with the supported use mechanism.",
        "A value written as *shared is rejected; define reuse through the frontend's use syntax.",
    ),
    (
        "PLG-2003",
        "Remove the unsupported YAML tag.",
        "A !!python/object tag is not a resource value; write ordinary permitted YAML data.",
    ),
    (
        "PLG-2004",
        "Replace the YAML merge key with supported resource composition.",
        "A mapping containing <<: *base must be expressed through use rather than YAML merge semantics.",
    ),
    (
        "PLG-2005",
        "Correct the YAML syntax at the reported location.",
        "An unclosed quoted instructions string needs its closing quote before validation can continue.",
    ),
    (
        "PLG-2006",
        "Reduce the reported input size, nesting depth or node count.",
        "A document beyond the nesting bound must be flattened; splitting unrelated documents does not fix a deeply nested value.",
    ),
    (
        "PLG-2007",
        "Save the file as valid UTF-8.",
        "A byte sequence from a legacy encoding must be decoded correctly and saved as UTF-8, not merely relabeled.",
    ),
    (
        "PLG-2008",
        "Make each YAML document a resource mapping.",
        "A document consisting only of a string is invalid; supply the resource apiVersion, kind, metadata and spec mapping.",
    ),
    (
        "PLG-2101",
        "Correct the Turtle syntax at the reported location.",
        "An unterminated IRI or literal must be closed before the graph can be parsed.",
    ),
    (
        "PLG-2102",
        "Use the supported local catalog XML structure without DTDs, entities or foreign elements.",
        "Remove a DOCTYPE declaration rather than enabling external entity resolution.",
    ),
    (
        "PLG-2103",
        "Rewrite the JSON-LD using the supported local profile.",
        "A feature outside the documented JSON-LD subset must be expressed with supported explicit terms; do not fetch a remote context to bypass the restriction.",
    ),
    (
        "PLG-2104",
        "Keep the file unchanged or rewrite the ambiguous comment placement manually.",
        "A comment whose attachment cannot be preserved causes formatting to skip that file instead of deleting the comment.",
    ),
    (
        "PLG-3102",
        "Migrate the resource to the supported apiVersion using plugness migrate.",
        "A resource labeled plugness/v99 needs a compatible migration; changing only the version label does not migrate its fields.",
    ),
    (
        "PLG-3201",
        "Correct the property reported by the violated shape.",
        "A shape requiring a single name cannot accept two names on the same resource subject.",
    ),
    (
        "PLG-3202",
        "Give resource nodes stable IRIs.",
        "A Blueprint represented by an anonymous blank node must be named before it can have stable resource identity.",
    ),
    (
        "PLG-3203",
        "Make the subject satisfy the named invariant.",
        "If an invariant forbids two incompatible fields together, remove one rather than relying on triple order.",
    ),
    (
        "PLG-3204",
        "Use a defined term from the plg namespace.",
        "Correct a misspelled plg property; an unknown namespace term is not an extension field.",
    ),
    (
        "PLG-3205",
        "Repair the RDF list so it has a valid finite first/rest chain.",
        "A list whose rdf:rest points back to itself must terminate at rdf:nil instead.",
    ),
    (
        "PLG-3206",
        "Disambiguate the node's kind or use a property valid for the intended kind.",
        "A multiply typed node with conflicting property meanings must be separated into distinct resources.",
    ),
    (
        "PLG-3207",
        "Use an unshared acyclic value node of the required class.",
        "A value blank node reused by incompatible resource properties should be replaced with separate correctly typed nodes.",
    ),
    (
        "PLG-3208",
        "Use separate IRIs for incompatible roles.",
        "A Domain and a Tool cannot share one identity; assign distinct IRIs.",
    ),
    (
        "PLG-3209",
        "Give distinct Tool nodes distinct ToolName values or merge duplicate identities.",
        "Two Tool IRIs both named Read conflict even though the IRIs differ.",
    ),
    (
        "PLG-3210",
        "Correct the JSON literal using the accepted JSON grammar.",
        "A literal containing {x:1} is not JSON; quote the member name as {\"x\":1}.",
    ),
    (
        "PLG-3211",
        "Attach the value object to the resource that owns it, or remove it.",
        "An unreferenced structured value node cannot silently become a standalone resource.",
    ),
    (
        "PLG-3212",
        "Apply only a fragment or pack compatible with the resource kind and repair its profile.",
        "A Blueprint-only fragment cannot be applied to a Budget resource.",
    ),
    (
        "PLG-3213",
        "Choose either an ordered rule list or inPolicy membership for the Policy.",
        "A Policy with both plg:rulesOrdered and plg:inPolicy members must use one ordering model.",
    ),
    (
        "PLG-3214",
        "Remove priority from a rule in an explicitly ordered list, or choose membership-based ordering.",
        "Moving a rule in rulesOrdered changes its order; changing its ignored priority does not.",
    ),
    (
        "PLG-5001",
        "Make the merged values compatible at the reported key path.",
        "A scalar from one layer cannot be merged as an object from another; fix the type conflict explicitly.",
    ),
    (
        "PLG-5002",
        "Apply append/prepend only to a list value.",
        "Appending to a scalar class name is invalid; replace the scalar or append to an actual list.",
    ),
    (
        "PLG-5003",
        "Resolve the contradictory rules explicitly; file order is not a tie-breaker.",
        "Two rules assigning incompatible values to the same target must be changed so their conditions or effects no longer conflict.",
    ),
    (
        "PLG-5004",
        "Give the target a separate resource or intentionally accept the change for all users.",
        "Editing a Policy shared by two Blueprints changes both; clone it when only one should change.",
    ),
    (
        "PLG-5201",
        "Reduce the input graph or relation-chain depth so the fixed inference profile reaches its supported bound. Projects cannot modify the embedded rules.",
        "A relation chain requiring more than 1024 inference rounds must be shortened; reordering statements does not increase the fixed round limit.",
    ),
    (
        "PLG-5202",
        "Use a construct supported by the policy/target profile.",
        "An unsupported expression in a policy target must be rewritten into a supported explicit target.",
    ),
    (
        "PLG-5203",
        "Make the conflicting derivations agree or apply to disjoint targets.",
        "Two rules deriving different class values for the same Blueprint cannot both define the effective value.",
    ),
    (
        "PLG-5204",
        "Declare the resource kind explicitly instead of relying on domain/range inference.",
        "A property's domain declaration alone does not turn its subject into an accepted Blueprint resource.",
    ),
    (
        "PLG-5205",
        "Correct the class-level target or remove the ineffective rule.",
        "A rule targeting a class with no tools has no matching tool; add the intended membership or change the target.",
    ),
    (
        "PLG-5206",
        "Use supported vocabulary constructs when their meaning is needed.",
        "An ignored vocabulary axiom must not be treated as enforcement evidence for a policy.",
    ),
    (
        "PLG-5207",
        "Set deliberate priority or make the rule targets disjoint when strictness-only ordering is unintended.",
        "Equal-priority allow and deny rules overlap; deny wins by strictness, so explicitly revise priority or target scope.",
    ),
    (
        "PLG-5301",
        "Restrict the query to the supported read-only SPARQL subset.",
        "A forbidden query construct cannot be enabled by a longer timeout; rewrite the query within the allowed profile.",
    ),
    (
        "PLG-5302",
        "Reduce query work or result size within the configured bounds.",
        "A query that exceeds its result or execution limit needs a narrower pattern or bounded result, not a partial result treated as complete.",
    ),
    (
        "PLG-5303",
        "Correct SPARQL syntax before executing the query.",
        "An unclosed WHERE group needs its closing brace; this is a syntax failure, not an empty result.",
    ),
    (
        "PLG-9022",
        "Fix the storage caller to supply its Domain ID.",
        "A resource write without domain=default must be rejected rather than silently assigned to default.",
    ),
    (
        "PLG-9023",
        "Start a new session for changes to immutable start values.",
        "Changing the Blueprint of a running session is not a Live Config edit; begin a new session.",
    ),
    (
        "PLG-9024",
        "Retry after inspecting competing Handle updates.",
        "Repeated concurrent attempts to attach the same mapping can exhaust the bounded retry count.",
    ),
    (
        "PLG-9025",
        "End the active session using that Handle before reusing it.",
        "worker@default already names an active session; a second active session cannot take it over.",
    ),
    (
        "PLG-9026",
        "Start or select an active target session and re-read its Handle mapping.",
        "A message to worker@default after its session ended cannot be routed through a stale mapping.",
    ),
    (
        "PLG-9027",
        "Reduce delegated authority to a subset of the delegator's authority.",
        "A read-only delegator cannot grant a child a write-class tool.",
    ),
    (
        "PLG-9028",
        "Correct connector arguments to satisfy the declared input schema.",
        "Supplying a string to an integer connector argument is rejected before execution.",
    ),
    (
        "PLG-9029",
        "Inspect the timed-out operation before retrying; adjust timeout only within allowed limits.",
        "A timed-out write may require status reconciliation before another attempt to avoid duplicate effects.",
    ),
    (
        "PLG-9030",
        "Provide the required secret through the configured secret backend.",
        "A connector needing secret://db cannot run until that reference resolves; do not paste the secret into configuration.",
    ),
    (
        "PLG-9031",
        "Wait for queue capacity and retry the unaccepted message.",
        "A full Hub queue rejects the new message instead of reporting it as stored.",
    ),
    (
        "PLG-9032",
        "Repair or restore the classifier backend and retry the input check.",
        "A classifier score outside 0..1000 is an error, not a low-risk score.",
    ),
    (
        "PLG-9033",
        "Remove the blocked input content and submit an acceptable input.",
        "A blocked user input must not be forwarded to start a turn despite a generated model response.",
    ),
    (
        "PLG-9034",
        "Run plugness backend test scanner and repair the scanner response or availability.",
        "A scanner timeout is a violation; it cannot be treated as a clean output.",
    ),
    (
        "PLG-9035",
        "Remove the reported output violations before delivering the result.",
        "Output still containing flagged secrets after the retry limit cannot be delivered.",
    ),
    (
        "PLG-9036",
        "Stop editing the delivery content and rerun the check on stable bytes.",
        "Content changed after each successful check exhausts rechecks; an earlier hash does not approve the latest bytes.",
    ),
    (
        "PLG-9037",
        "Inspect the reported Domain and sequence and restore trustworthy Trail data before continuing.",
        "An entry whose prev_hash does not match its predecessor breaks verification; do not splice it out to hide the break.",
    ),
    (
        "PLG-9038",
        "Use stop, pause, resume, steer, or change-class.",
        "A control named restart is not one of the five supported commands.",
    ),
    (
        "PLG-9039",
        "Use an issuer allowed by Project.control.issuers.",
        "A model-origin request cannot impersonate an operator issuer.",
    ),
    (
        "PLG-9040",
        "Read the current state and issue only a control valid in that state.",
        "A resume request after the session stopped cannot revive that session; an already-stopping stop remains terminal.",
    ),
    (
        "PLG-9041",
        "Check the approval request ID and its Domain.",
        "A decision for an ID absent from the pending approval store cannot create approval implicitly.",
    ),
    (
        "PLG-9042",
        "Read the existing decision; create a new request if a new operation needs approval.",
        "A previously denied request cannot be changed to approved by replaying a decision call.",
    ),
    (
        "PLG-9043",
        "Authenticate as an authorized operator before deciding the request.",
        "An agent cannot decide its own approval by passing an operator label without the operator token.",
    ),
    (
        "PLG-9044",
        "Edit the source and run plugness apply for immutable configuration changes.",
        "An unannotated field cannot become mutable merely by sending it to the Live endpoint.",
    ),
    (
        "PLG-9045",
        "Keep the live value within the session-start authority ceiling.",
        "A live tool list cannot add a tool absent from the start list.",
    ),
    (
        "PLG-9046",
        "Obtain an approval bound to the requested change before applying it.",
        "An approval-grade class change without a valid approval ID is rejected even if the value is syntactically valid.",
    ),
    (
        "PLG-9047",
        "Allow the lock holder to finish and retry after the bounded wait.",
        "A second Live writer must not bypass the lock when the first writer is still active.",
    ),
    (
        "PLG-9048",
        "Check permissions and filesystem availability, then retry the failed replacement.",
        "A locked or unwritable Live file must retain its previous committed content after bounded retries fail.",
    ),
    (
        "PLG-9049",
        "Supply the configured operator token through the supported authentication channel.",
        "Calling an operator endpoint without authentication is rejected, even from a process using the operator's name.",
    ),
    (
        "PLG-9050",
        "Target an active session or start a new one.",
        "A steer operation sent after session_end cannot update the old session.",
    ),
    (
        "PLG-9051",
        "Restore database availability and reconcile usage before advancing the turn.",
        "Disk-full during turn usage persistence is not permission to omit the usage row.",
    ),
    (
        "PLG-9052",
        "Lower the delegated budget to the parent's remaining headroom.",
        "A parent with one dollar of headroom cannot grant a child a two-dollar budget.",
    ),
    (
        "PLG-9053",
        "Check the requested identifier or create the item through its supported operation.",
        "Reading an absent task returns absent; it is different from an inaccessible existing task.",
    ),
    (
        "PLG-9054",
        "Fix the reported configuration error before reading again.",
        "Malformed configuration must not be replaced with a silent empty result.",
    ),
    (
        "PLG-9055",
        "Use an authorized caller and the correct Domain for the requested item.",
        "A caller from another Domain cannot read an item merely by knowing its identifier.",
    ),
    (
        "PLG-9056",
        "Restore the Reader's dependencies and retry within the documented bounds.",
        "Repeated unstable reads that exhaust retries are a Reader failure, not a fresh snapshot.",
    ),
    (
        "PLG-9057",
        "Repair the Live Config file or stop concurrent modification and retry.",
        "A file that keeps changing during all allowed read passes cannot supply authoritative live values.",
    ),
    (
        "PLG-9058",
        "Inspect the transition cause and re-read the task before attempting a legal transition.",
        "A compare-and-swap state mismatch must not be retried using stale expected state indefinitely.",
    ),
    (
        "PLG-9059",
        "Re-read the root task epoch before issuing a new coordinator request.",
        "A request from epoch 3 cannot control a task already advanced to epoch 4.",
    ),
    (
        "PLG-9060",
        "Restore the required host/build/configuration observations and recompute the Fingerprint before claiming the task.",
        "Failure to obtain the host binary version at step 4 leaves the task queued; a fabricated version must not permit step 5.",
    ),
    (
        "PLG-9061",
        "Retry only after the task and concurrency/budget gates permit a claim.",
        "A zero-row task claim is not a successful lease acquisition.",
    ),
    (
        "PLG-9062",
        "Stop the stale attempt and obtain a valid lease through the normal claim flow.",
        "A lease expiring before transition to running cannot authorize host startup.",
    ),
    (
        "PLG-9063",
        "Free space or restore artifact storage and inspect cleanup evidence.",
        "An unstored Workcell diff must not be reported as a successfully preserved artifact.",
    ),
    (
        "PLG-9064",
        "Restore database availability before creating the task again.",
        "A failed task-row insert at step 3 cannot be followed by a claim for a nonexistent task.",
    ),
    (
        "PLG-9065",
        "Inspect the daemon recovery log and repair the failed recovery condition before restarting.",
        "R0 failure prevents the daemon from accepting work; bypassing recovery would leave stale state authoritative.",
    ),
    (
        "PLG-9066",
        "Start a new attempt for a queued task without a stored host session ID.",
        "Resume exits 3 and leaves the task unchanged when no previous session ID exists.",
    ),
    (
        "PLG-9067",
        "Start a new session with the changed Blueprint configuration.",
        "A changed referenced Policy changes the Blueprint hash and prevents resuming the old host session.",
    ),
    (
        "PLG-9068",
        "Clear an active Steering directive or reduce its size before adding another.",
        "A steer operation that exceeds the active Steering limit leaves Live Config unchanged.",
    ),
    (
        "PLG-9069",
        "Use an artifact key satisfying the declared key grammar.",
        "A key containing parent traversal is rejected before any artifact is written.",
    ),
    (
        "PLG-9070",
        "Restore trusted artifact bytes or publish a new verified version.",
        "An artifact whose bytes no longer match the stored checksum must not be returned as valid content.",
    ),
    (
        "PLG-9071",
        "Write a new version rather than overwriting an immutable existing key.",
        "If report@v1 already exists, publish report@v2 through the supported versioning operation.",
    ),
    (
        "PLG-9072",
        "Wait until sessions release the pinned Knowledge index version before removing it.",
        "A session pinned to index version 4 keeps that version available even after version 5 is built.",
    ),
    (
        "PLG-9073",
        "Verify the Trail and investigate the shared notes chain before permitting further calls.",
        "Editing a past notes entry breaks the hash chain; later agent calls must remain denied.",
    ),
    (
        "PLG-9074",
        "Correct the hook JSON envelope and keep it within hook.max_input.",
        "A missing required hook field or oversized input is denied before decision evaluation.",
    ),
    (
        "PLG-9075",
        "Match the generated hook entries to the supported host version and event names.",
        "An unknown event name is denied rather than guessed to be an existing security event.",
    ),
];

pub(super) fn lookup(code: &str) -> Option<Explanation> {
    let &(code, fix, example) = SUPPLEMENTS.iter().find(|entry| entry.0 == code)?;
    let definition = plugness_types::errors::lookup(code)?;
    Some(Explanation {
        code,
        cause: definition.message,
        fix,
        example,
    })
}
