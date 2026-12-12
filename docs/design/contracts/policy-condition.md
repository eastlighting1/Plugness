# Policy condition primitives

WBS 3.4 / RS-POLICY-08–27. `plugness_ir::policy_condition` is pure and reads no
clock, environment, filesystem, random source or network.

`evaluate(condition, input, argv)` validates the full structured condition using
the existing Policy schema before evaluating it. Malformed or over-limit branches
are errors even if another branch would determine the logical result. Normative
condition limits remain depth 8 and 256 nodes. A preliminary resource guard limits
the JSON inspected before schema validation to 100,000 JSON values, depth 32 and
8 MiB of string/key bytes. These extra limits are implementation bounds, not
additional Policy grammar. Errors do not echo input content.

`Truth::{True,False,Unknown}` implements the specified three-valued conjunction,
disjunction and negation. Only `Truth::True.matches()` returns true. Missing
extractor evidence therefore cannot become a match by wrapping it in `not`.

Implemented condition branches:

- `argv`: caller-supplied tokens represent exactly one parsed simple command.
  None means unavailable extraction or unsupported shell syntax and yields
  Unknown. Literal comparison is exact; program paths/extensions are not stripped.
  `*` consumes one token, final `**` consumes zero or more remaining tokens, and
  `any` entries are literals even when they contain `*`.
- `arg`: RFC6901 pointer lookup; a missing pointer is False. `equals` and `in`
  preserve string/integer/boolean type distinctions. Null, objects, arrays and
  floating representations do not equal integer operands.
- `glob`: fixed RS-TYPE-12 slash-segment semantics. `*` and `?` stay in one
  segment, `**` consumes zero or more segments; `?` consumes one Unicode scalar.
  No platform-dependent case folding or path normalization is performed.
- `matches`: the existing restricted Regex dialect, anchored to the entire
  string. Failure to compile the anchored form yields Unknown, never False that
  could be negated into a match.
- `all`, `any`, `not`: specified three-valued composition.

`path` and `url` conditions currently return Unknown, including structurally
valid forms. Host input extractors, symbolic-link/junction-aware path
normalization, normalized path evidence, URL normalization/evaluation and a shell
tokenizer remain outstanding. This module is not complete Action Policy
enforcement, and callers must not claim path/URL predicates were checked.

`first_match(tool, rules, input, argv)` validates one ordered Policy rule list
before returning its first matching index. It compares exact tool names, treats
an absent `match` as true and skips False/Unknown predicates. Empty rules return
None. Invalid later rules are errors even if an earlier rule would match. The
shared resource bounds apply across this rule list. Blueprint Policy ordering,
Project `limits.deny_rules` precedence, policy-name/rule-ID qualification and
start/Live decision combination remain separate integration responsibilities.

Focused tests cover unknown-preserving negation and truth tables, argv wildcard
and literal behavior, exact program names, escaped pointers, scalar types,
whole-string Regex and segment Glob boundaries, malformed unused branches,
condition limits, first-rule ordering and invalid trailing rules.

## URL extractor evidence

`evaluate_with_url(condition,input,argv,url)` and `first_match_with_url(tool,rules,input,argv,url)` add an explicit optional extracted URL. Original entry points remain compatible wrappers with no URL evidence. The module does not infer an arbitrary input property as a URL or read host metadata. Missing or invalid URL evidence makes URL predicates Unknown, including under not.

RS-POLICY-17/18 normalization uses the existing URL parser plus IDNA host parsing: scheme/host lowercase, IDNA A-label host, one trailing DNS dot removed, explicit numeric ports preserved, HTTP/HTTPS absent ports default80/443, and path percent-decoded exactly once as UTF-8 with query/fragment excluded. Other absent ports remain unavailable. Missing URL components such as the host of mailto produce Unknown when requested. Invalid percent escapes or non-UTF-8 decoded paths yield Unknown, avoiding replacement-character matches. Input above1MiB or requiring whitespace/control cleanup is treated as unavailable; this is a fail-closed implementation bound. URL parsing can normalize standard URL syntax such as dot segments; this does not perform DNS resolution or network authorization.

Every specified URL field must match using typed value matchers. Host glob uses HostPattern semantics: *.example.com matches one or more subdomain labels, never the apex or a suffix lookalike. It does not reuse slash-segment Glob matching. Other URL fields use the existing whole-string Regex/Glob/scalar operators. URL conditions work within all/any/not and ordered rule selection. Tests cover IDNA, trailing dots, default and explicit ports, percent decoding, type mismatch, host wildcard boundaries, malformed/missing extraction and combined first-match behavior.

## Normalized path evidence

`Paths` holds explicit normalized absolute targets (`Vec<Option<String>>`), an optional workcell root, exact `within` operand to optional resolved root map, and a case-insensitive comparison flag. `evaluate_with_paths` and `first_match_with_paths` add this evidence alongside URL and argv. Older wrappers supply no path evidence. The module performs no filesystem operations and never guesses paths from tool input. Targets and roots must already have dot segments, symlinks/junctions, long-path prefixes and separators resolved by the core normalizer. Observations are not authorization certificates or protection against later filesystem races.

Every extracted target must match a path condition. Empty extraction, unavailable normalization, invalid normalized path form or unresolved within root produces Unknown, including under not. All targets are inspected before matching, so an unresolved target cannot be concealed by a different failing target. Root equality is inside; string prefix lookalikes such as /work-other are outside. `within: ./...` looks up the exact operand in the resolved-root map rather than lexically joining it to a project path, because the operand can traverse symbolic links. An explicit map entry None overrides a workcell fallback and remains Unknown.

Relative globs are evaluated only on target paths contained by the observed workcell, using their workcell-relative names. Outside targets do not match relative patterns. Slash-leading globs compare directly to normalized absolute names. Targets combine with all; patterns combine with any. Windows mode folds ASCII case and preserves uncased Unicode characters (such as Korean) exactly before boundary/Glob checks. A non-ASCII character whose Unicode lowercase and uppercase sequences differ causes Unknown in a target or relevant root/pattern, including under not, until native Windows ordinal case evidence is available. This allows Korean workspace paths with ASCII case variation without approximating cased Unicode comparison. Unicode lowercase is deliberately not used to transform filenames because it can conflate filesystem-distinct names. Linux mode preserves case. No invented /C:/ alias is introduced for Windows drive paths: a slash-leading pattern is compared to the actual C:/... spelling and will not implicitly mean that drive root. Absolute Windows Glob syntax needs specification clarification; within and relative Glob work for drive paths. UNC slash paths are compared as supplied.

Implementation bounds are4096 targets and32768 bytes per normalized path. These are explicit fail-closed observation limits rather than filesystem normalization. Tests cover root equality, separator boundary, all targets, resolved project-relative/shared roots, relative versus absolute glob, Windows case mode, unresolved/malformed observations and ordered rule selection without inferred input fields.
