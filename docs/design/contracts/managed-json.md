# Managed JSON entry identity

This internal adapter contract supplements the optional `entries` metadata of
Annex C IF-HOST-54. It does not change the applied-record schema or establish a
runtime host guarantee.

## Claude project MCP server

For host `claude` and exactly the root-relative path `.mcp.json`, this adapter
recognizes one recorded entry ID: `mcp:plugness`. It selects the JSON value at
`/mcpServers/plugness`. The file must have kind `json_entries` and its `entries`
must contain exactly that ID. Unknown IDs, absent metadata, or other paths are
unsupported; the reader must not report them clean by guessing ownership.

The root and `mcpServers` must be objects when present. The selected server value
must be an object. All its fields participate in the hash, including additional
fields the adapter does not interpret. Other servers and other root fields do
not participate. Duplicate JSON keys and malformed actual content are drift,
not a clean observation. An absent managed server is `missing`.

The individual entry hash is SHA-256 of RFC 8785 canonical JSON for the raw
server value. The file's managed hash is SHA-256 of the canonical array holding
that value. Neither hash includes an invented ID/value wrapper. General explicit
selector arrays use lexical entry-ID order; the MCP adapter has only one entry.
Both aggregate and individual recorded hashes must match for `ok`.

The server location follows the official [Claude Code MCP project configuration
documentation](https://code.claude.com/docs/en/mcp), consulted 2026-11-30, and
Annex C's named `plugness` server ownership rule. The live documentation is not
version-pinned to installed Claude Code 2.1.186. This is a declared JSON shape and
file drift comparison, not proof of host acceptance, configuration isolation,
MCP lifecycle behavior, or a passed G0 gate. Hook and permission entry selection
requires its own adapter contract.
