# Known-secret Trail masking

`trail_mask::mask(payload, secrets)` implements literal replacement for the
credential values supplied by its caller. Names use the existing RS-TYPE-01
`Name` grammar. Empty secret values, duplicate names and duplicate values are
rejected; the latter avoids choosing between multiple secret identities.

All string values and object keys are inspected recursively. At each input
position the longest matching value wins, with deterministic name ordering.
Matches become `[REDACTED:secret://<name>]`. Generated markers are never processed
again, even if a supplied secret is a substring of marker syntax or the name.
Marker text is an identifier, so its coincidental character overlap with a secret
is not treated as a second raw occurrence. The API does not promise idempotence
when an already-masked input contains marker text matching a supplied secret.

Arrays retain order. Booleans, numbers (including JSON fractional values) and
null remain exactly typed; masking does not perform canonical serialization.
If changed keys collide with another output key, the operation fails without
returning partial data. No error contains a secret value, name or payload text,
and `Secret` deliberately has no derived Debug implementation.

Internal processing limits are 8 MiB input/output serialized JSON, depth64 and
1024 secret entries, with an 8 MiB total secret-value budget. Structural/raw-byte
budget checks run before serialization and output expansion is bounded while
building strings. These are implementation limits, not asserted SRS parameters.

The caller must supply the Credential Broker's complete relevant inventory.
This helper does not retrieve credentials, discover unknown secrets, run personal
data patterns, select full/redacted/hash_only modes, or validate event payloads.
RT-TRL-09/Annex E9.3 integration still needs those upstream and downstream steps.
