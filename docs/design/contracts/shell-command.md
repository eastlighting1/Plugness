# Shell command tokenizer

WBS3.4, RS-POLICY09..12 and RT-DEC10. shell_command::parse reads one bounded command string into unquoted argv tokens without execution, filesystem access, environment expansion or PATH resolution. API failure carries only a static construct category, never source text. Input is at most65,536 UTF-8 bytes and output at most4096 tokens; these are implementation resource bounds.

Supported: space/tab separation, single quotes, double quotes, adjacent quoted/unquoted fragments, empty quoted words, outside-quote backslash escapes and backslash-newline continuation. Within double quotes, backslash removes quoting only for dollar, backtick, double quote, backslash and newline; other backslashes remain literal. Single-quoted content is literal. Quoted or escaped operators and expansion characters remain ordinary token content. Program paths are unchanged and case is preserved.

`parse_list` (POSIX) and `parse_powershell_list` also split a line joined by `;`, `&&`, `||`, `|` or, in POSIX, a line break into its simple commands. One unsupported part makes the whole line unsupported. `parse` and `parse_powershell` still accept exactly one simple command.

Unsupported causes include expansion, command substitution, background operators (`&`), redirection, subshells, brace/pathname/tilde expansion, comments, history/negation, shell keywords and leading environment assignment. Unbalanced quotes, trailing escape, NUL and unsupported outside-quote control characters fail the whole parse; no usable prefix is returned. Tilde after equals/colon is refused because declaration builtins may expand assignment arguments. Some otherwise literal unsupported-looking POSIX forms are conservatively refused, including quoted command names equal to reserved keywords or assignments. The caller selects the POSIX, PowerShell or cmd parser by the format of the command extractor. A cmd line is one simple command; its list operators stay unsupported.

A command list is decided per simple command (Annex A1 DR-POL03): every part is matched against the rules on its own and the strictest result is the decision of the call. So `argv: [echo, "**"]` allows `echo a; echo b` and does not allow `echo a | cat`. A parsed prefix never stands for the whole call.

A failure must become unknown for argv conditions, including under not. A1 DR-POL04 additionally requires an ask floor for unsupported syntax even when a non-argv fallback matches allow; the parser itself returns no decision, and its caller must enforce that floor and retain construct in the Trail. Shell execution, alias resolution, host extractor selection, and non-POSIX parsers remain separate.

Tests cover quote concatenation/empty tokens/literal operators, exact double-quote escaping, line continuations, unsupported categories and exact resource boundaries.
