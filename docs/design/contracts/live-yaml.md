# Live restricted YAML decoding

WBS 3.5.1 / Annex E 4.8 and 13.3.1 syntax foundation.

`core::live_yaml::decode(&[u8])` returns a `serde_json::Value` for exactly one UTF-8 YAML document. It reuses the bounded event decoder in `manifest_yaml`: aliases, anchors, tags, merge keys (including quoted `<<` keys), duplicate mapping keys, non-string keys, multiple documents and malformed input are rejected. Empty and comment-only streams are rejected; an explicit null document remains a syntactically valid value.

Every failure maps to the exact static reason `live_corrupt`. Optional parser line and column coordinates are preserved unchanged. Neither the reason nor the error contains source keys, values, parser messages or file paths. This module does no I/O and cannot distinguish an absent file from a corrupt file: callers must keep absence separate from an empty byte buffer.

The shared decoder accepts strings, booleans, null, arrays, string-keyed objects and integers in the inclusive range `-(2^53 - 1)` through `2^53 - 1`. Quoted numbers remain strings. Floating-point scalars are rejected; fractional money therefore uses decimal strings as in Annex B IR-09 / RS-TYPE-07 and the Live example in E 13.3.1. YAML scalar spellings follow the existing decoder, including hexadecimal/octal integers. This is a restricted JSON-compatible YAML data model, not general YAML support.

The exported `MAX_BYTES` (1 MiB), `MAX_DEPTH` (32 nested collections) and `MAX_NODES` (10,000 including mapping keys) are shared implementation resource bounds, not normative Live format constants. The byte bound matches the existing scope-file capture limit. Reusing the parser also rejects anchors even when unreferenced and reserves the merge key spelling even when quoted; these conservative restrictions exceed the explicit aliases/tags/merge examples in E 4.8. Changes to the manifest decoder affect this adapter and must retain these Live tests.

Success establishes syntax only. Envelope keys and types, schema/mutability, scope/path matching, checksum, revisions/history recovery, approvals and effective values require separate validation. Writer key ordering in E 13.3.1 is not checked or represented as source ordering by this decoder. No decision or storage integration is claimed here.

Unit tests cover typed Live values, syntax-only acceptance, restricted constructs, static sanitized error mapping with coordinate preservation, and acceptance/rejection at each resource boundary.
