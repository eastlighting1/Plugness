# Pure Live control decoding

`live_control` decodes reserved values, computes a control view, and validates
individual proposed values. It performs no IPC, issuer authorization, host
termination, Ledger transitions, rendering, authenticated approval, or writes.
Successful `validate_write` means value validity only. Scope identity matching
belongs to the caller. Resource keys in the values map belong to Live Schema.

Stop and pause decode as booleans. Reads permit false for initial/older state;
every attempt to write stop=false fails with StopReset (RT-LIV-23). Effective
stop is OR across start, Domain and session: RT-DEC-03 explicitly says stop set
for session **or its Domain**, so a session=false cannot bypass Domain=true.
This specific safety rule takes precedence over generic E4.2 scope selection.

Pause uses E4.2/E4.3: session if present, otherwise Domain, tightened by OR with
start. A3 DR-CTL catalog calls pause free while E calls it bool_strict; this
implementation explicitly follows E's current runtime merge rule. Resume state
transitions and clearing the start pause are not implemented or implied.

Steering uses the selected session list, then Domain, then start; an empty list
is an explicit withdrawal of that scope's active directives. Each record has
exactly id/text/rev. ID is canonical steer-N with positive safe-integer N,
unique within the list, sorted by numeric counter (E5.4 ascending ID and
RT-INS-12 per-session counter). Revisions are positive safe integers; checking
against actual history and enforcing per-session issuance require integration.
Text is raw operator data and must be escaped by the renderer before insertion.
The PD-E07 limit is 2048 UTF-8 bytes per directive; no generated defaults
constant exists for it yet. A local bound limits lists to 256 directives.

Class values must be objects to decode but are never interpreted. Raw objects
remain available through Controls::pending_class(), bounded to 64 KiB canonical
JSON, 4096 nodes and depth 32 before storage. Presence at
any supplied scope yields class_pending=true; writes return UnsupportedClass.
The class object schema and authenticated receipt are not invented here.
Unknown control keys fail. These APIs are not a full command implementation;
the reserved storage representation remains PROPOSED under RT-LIV-23.
