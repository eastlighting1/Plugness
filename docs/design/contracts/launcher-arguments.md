# Launcher argument inspection

IF-HOST-43 uses capability-manifest controlled option names. The manifest adapter
now validates canonical ASCII option spellings: single-letter short options or
long names starting with a letter followed by letters, digits or hyphens.
Aliases must be listed explicitly; option names cannot embed values or whitespace.

`launcher_arguments::inspect` identifies exact spelling, long `--name=value`,
and short attached forms such as `-cvalue`. Findings carry argument index and
declared option name, never the possibly sensitive value. Original arguments
are not reconstructed, quoted or executed. The core manifest wrapper uses raw
encoded OsString bytes, preserving non-UTF8 positional values.

This is lexical evidence, not complete grammar validation or permission to launch.
The `--` terminator ends option inspection. Unrecognized short bundles/attached
forms remain explicit unresolved indices: `-vs` might hide a controlled `-s`.
Host option arities are still needed to distinguish standalone options from
option-looking values, including prompt values. An actual launcher must interpret
those arities and resolve ambiguity before deciding which arguments to reject.
The empty controlled list does not certify a complete host option inventory.

The real executable resolver is separate (`host-executable.md`). Neither helper
implements managed host startup, session gates, Fingerprint, or run/shim parity;
they never fall back to launching the host unwrapped.

## Declared arity parser

`inspect_with_grammar` consumes a map from option spelling to `Flag` or `Value`.
Every controlled spelling must appear in that map. It parses long options with
optional `=value` syntax and short flag bundles; a short value option consumes
the remaining token bytes or the entire next argument. A required value may look
like an option, including `--`; it is opaque data and is not inspected as an
option. `--` outside a consumed value terminates parsing. Missing required values
and values attached to flags are errors. Empty explicit values are present values;
validating their meaning remains the host adapter's responsibility.

The first unknown option records its argument index and stops parsing. Its arity
is unknown, so inspecting later arguments would risk mistaking values for options.
Known controlled options earlier in that token or argv remain reported. Findings
are sorted by argument index and option name and deduplicated; no value is echoed.
A caller must reject or resolve unknown indices, not treat them as acceptance.

This grammar describes only zero-or-one-required-value options. Optional values,
subcommand-dependent grammars, abbreviations and any special host token syntax
need explicit adapters. Declared grammar and aliases still require version-specific
validation. The old `inspect` function remains lexical-only compatibility API.
