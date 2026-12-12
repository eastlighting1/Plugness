# Trail record hashing

`trail_record` implements Annex E 9.1 and RT-TRL-02 through RT-TRL-07 as pure
functions. `build` emits all fourteen schema-1 fields, including explicit nullable
session/task/attempt fields. Digests are unprefixed lowercase hexadecimal SHA-256.
The payload digest hashes canonical payload JSON; the record hash hashes canonical
JSON with `payload` and `hash` removed, retaining `payload_digest`.

The core canonicalizer supports the project RFC8785 safe-integer subset. Sequence,
time and revision must fit that subset; sequence begins at one, and genesis has
64 zero previous-hash characters. Kinds are exactly the 22 Annex E kinds; actors
are agent/operator/plugness/host. Optional IDs are nonempty control-free text.
No new host-specific ID length limit is invented.

`verify_record` rejects unknown/missing fields and validates shape and hashes.
Nonnull payloads must match their digest. Null bodies cannot be rehashed after
retention or in hash_only mode and therefore retain their committed digest.
`verify_chain` requires one complete ordered Domain chain from genesis, checks
contiguous sequence, previous hashes, record/payload hashes and optional expected
head. A redaction record with a retained body must target an earlier existing
sequence; a deleted redaction body cannot independently prove that relationship.
Empty chains have the zero genesis head.

This module does not mask secrets, summarize personal data, choose payload modes,
validate all kind-specific payload fields, read clocks, append rows, or replay
decisions. `Event.payload` must already be masked by its caller. It is a hashing
primitive, not a complete production Trail append authorization. `build` currently
creates full-body records; hash_only body selection requires a separate caller
stage that retains the digest. Retention transaction atomicity is the store's
responsibility.

## SQLite append and verification

`Store::append_masked_event(domain,event)` performs BEGIN IMMEDIATE, reads and
validates the Domain's prior head, allocates next sequence, builds the record,
inserts bound SQL parameters and commits before returning. Errors roll back;
callers must not execute a tool when append fails. The method name is deliberate:
credential masking, payload-mode preparation and kind-specific payload validation
are upstream obligations, not performed by this storage primitive.

`Store::verify_trail(domain,max_records,expected_head)` reads and verifies a full
Domain chain in one SQLite read transaction. Too many records returns an error,
not partial success. Tests interleave two Domains, reject wrong-Domain access and
invalid events without consuming sequence numbers, and run eight concurrent
connections appending64 records with a verified gap-free chain. Raw connection
access remains crate-internal; public operations require DomainId.

This does not yet implement Trail replay CLI output, record-before-execute
integration, default redacted summaries/PII,
replay or cryptographic golden vectors across language implementations.

## Atomic body redaction and known-secret storage

`redact_trail_payload(domain,target_seq,reason,clock,live_revision)` validates the
existing record, clears only its payload, and appends a redaction event containing
its sequence/reason/deleted_digest inside the same BEGIN IMMEDIATE transaction.
A missing target fails; an already absent body is a no-op. Injected failure after
clearing rolls back both effects. Original hashes/digests stay unchanged and chain
verification succeeds after deletion. Selecting expired records from retention
policy and scheduling retention are still separate work.

`append_event_with_secrets` masks supplied known secrets before hashing or opening
the writer transaction. Full storage retains the masked object. HashOnly builds
its digest from that same full masked object then omits the body without changing
the record hash. This API does not silently treat Full as the Project default:
the default Redacted summary mode and personal-data pattern pipeline still need
implementation. Credential Broker inventory, kind-specific payload validation
and runtime record-before-execute integration remain separate.

## Bounded retention batches

WBS 3.5.1 / 3.6.5.2; RT-TRL-10/16. `retain_trail_with_policy` derives the Trail cutoff from the decoded Project policy and explicit UTC millisecond clock. `retain_trail_payloads` is the lower-level supplied-cutoff operation. It requires 1..1024 records per batch (an implementation resource limit), valid safe-integer times/revision and cutoff <= clock. Expiry is strictly `time < cutoff`; equality remains retained.

BEGIN IMMEDIATE selects non-null bodies in Domain sequence order before any changes. Every selected body is cleared and its redaction appended in the same transaction; the entire bounded batch commits or rolls back. Newly appended audit bodies cannot be selected recursively. Old redaction bodies are eligible under the same retention rule. Returned sequences describe committed changes; `remaining` reflects the transaction snapshot. Repeated calls skip null bodies and can drain further batches, including late inserts with old timestamps. Concurrent work after commit can change the remaining result.

Tests cover exact-cutoff/nonexpired preservation, Domain isolation, bounded repeats, chain integrity and injected failure of the second redaction rolling back the first too. Ledger/session deletion, scheduling, CLI and referenced-artifact handling remain pending. A null payload cannot by itself distinguish valid hash_only storage from unaudited deletion; full detection of missing redaction audit evidence is not claimed. Detailed Annex E uses `deleted_digest` while older Annex A3 uses `payload_digest` for the redaction body; implementation follows Annex E.

## Clock regression metadata

Annex E section3.6 C6 (PROPOSED) is applied by the SQLite append primitive after reading the verified same-Domain head under the writer transaction. It compares against that immediately preceding record, not the historical maximum. A lower supplied UTC millisecond clock is preserved unchanged and adds `clock_regressed: true` before payload digest and record hash computation. Equality and genesis do not add a flag. Known secrets are masked before this core-generated Boolean is inserted. HashOnly then removes the body while retaining its flagged masked digest. Redaction audit events use the same append path. No system clock is read or clamped.

The prepared-event API reserves the top-level `clock_regressed` member and rejects any caller-supplied value before inserting a row. This collision policy is an implementation contract, not an extra normative schema requirement; replay reconstruction must separate derived metadata from source event payloads. A null prepared payload becomes a metadata-only object on regression for compatibility with the permissive low-level API. Production HashOnly callers must supply the full masked body, not an already omitted body. Existing stored records are not rewritten and pure historical chain verification does not require this new derived flag.

Tests cover genesis/equality/regression/recovery against immediate head, independent Domains, unmodified caller events, all reserved-field collisions, invalid-clock rollback, HashOnly masked digest, null payload conversion, redaction audit events and subsequent chain verification.

## First mismatch reporting

`trail_record::verify_chain_detailed` returns a typed failure with `seq`, `checked` and a static cause. `checked` counts verified prefix records; a gap names the first expected missing ordinal. A pinned-head mismatch names the final sequence and counts the entire checked chain; for an empty chain its sequence is null. The original verify_chain API remains a cause-only compatibility wrapper. Defensive domain/schema/redaction-target causes supplement Annex E9.5's listed corruption vocabulary; they do not contain payload data.

`Store::inspect_trail(domain,max_records,expected_head)` exposes `{ok,checked,first_mismatch_seq,cause}` through VerificationReport::to_value. Count, ordered reads and verification use one consistent read transaction. Resource-limit, wrong-Domain and operational database failures remain errors rather than successful partial reports. Row decoding failures stop loading; the already decoded prefix is checked first so an earlier cryptographic mismatch is not hidden by later malformed JSON. A malformed body is reported as invalid_record (or gap if its sequence already skips an expected position). No repair or row modification occurs. Store::verify_trail retains its original count-or-error interface.

Tests deliberately bypass update/delete guards to simulate external database corruption: tampered second body plus malformed third body reports seq2 payload_mismatch; repairing only the second body reveals seq3 invalid_record; removed middle row reports the missing seq; wrong pinned head and empty chain have defined counts. IPC routing and replay remain pending.

## Trail verify CLI

Annex C51/756/1153 and IF-CLI-45: `plugness trail verify [--domain ID] [--head sha256:<lowercase hex>]` uses shared root resolution and explicit Domain before PLUGNESS_DOMAIN. With no Domain selector it discovers existing Trail Domains in lexical order; it does not invent empty chains from source Project configuration. Each Domain is verified in its own consistent read transaction. Discovery and different Domains are not one global snapshot, so concurrent new Domains can be observed by a subsequent invocation.

The JSON envelope data is `{ok,domains:[{domain,records,head_hash,first_mismatch_seq,cause,pinned_head_matches}]}`. Wire head hashes have the required sha256 prefix; stored hashes remain plain hexadecimal. records is stored row count, not verified-prefix count. Pin comparison is null when no pin was supplied and otherwise compares the observed head even when a different integrity error was found. An unparseable corrupt head is null rather than a fabricated Hash. Empty explicitly selected Domains use the genesis head. An empty all-Domain discovery with a supplied pin returns ok:false because there is no selected chain to certify.

Success exits0; mismatch/database failure/resource limit exits1; invalid syntax exits2. Domain-independent verification invokes no frontend or host. Implementation limits are4096 discovered Domains and1,000,000 records per Domain; exceeding a bound fails explicitly, never certifies partial success. The additional defensive corruption causes documented above remain visible. Replay, IPC and streaming verification of larger chains remain future work.

Store::open_readonly requires an existing database and valid supported schema. It never creates project directories, initializes empty DBs, runs migrations or changes journal mode. SQLite READ_ONLY sees committed live WAL data (immutable mode is deliberately avoided). SQLite may access/create WAL/SHM coordination sidecars, so read-only refers to SQL/main-data access rather than zero filesystem activity under all circumstances. Tests cover missing/foreign/empty/future schema, live WAL visibility, SQL write refusal, and actual executable verification preserving main DB bytes without repairing corruption.

## Filtered query and pagination

Annex C757/1153: `trail query` requires a resolved Domain (explicit --domain takes precedence over PLUGNESS_DOMAIN). CLI filters are --type, --session, --task, --from-seq and --limit. The core Query additionally supports attempt, as specified by the common operation, while no undocumented --attempt CLI flag is accepted. Kinds use the shared exact22-kind validator. Start sequence defaults1 and is inclusive; positive safe-integer bounds are required. Limit defaults100 and is restricted to1..1000. Session/task/attempt selectors must be nonempty control-free text.

Store::query_trail executes bound SQL in a single read transaction, filters before limit and sorts by sequence. It reads limit+1 matches to determine complete, returns at most limit rows, and validates every returned record independently. A filtered page does not establish continuity or prove the whole chain; use trail verify for that. Continue with last returned seq+1 and the same filters. Each page has its own snapshot, so later appends can appear in later pages.

Result data is `{records,complete}` and retains the full Annex E14-field record, including schema and payload_digest omitted by the compact Annex C synopsis. Stored record hashes remain plain lowercase hex as required by Annex E. CLI output applies the existing output-secret scan and never recomputes committed hashes; output masking may make displayed content unsuitable for independent digest recomputation. No Credential Broker inventory is loaded by the CLI yet. Non-JSON output writes one record JSON per line and a continuation note when incomplete. Missing Domain/invalid syntax returns2; DB/query corruption returns1; successful query returns0 even when more pages exist. Missing databases are not initialized.

Store tests cover combined filters, attempt matching, injection-like selectors as literal values, Domain isolation, inclusive start, exact and partial pages, invalid bounds and corrupt returned payload rejection. Actual CLI tests cover environment selection, filters, pagination, HashOnly null bodies and usage rejection. Replay, IPC and runtime recording remain pending.
