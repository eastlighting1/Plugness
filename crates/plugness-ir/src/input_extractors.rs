//! Configured RS-POLICY-27 input extraction, without host field assumptions.
//!
//! Bindings are an internal adapter representation, not a replacement host
//! manifest serialization. Each exact tool/matcher pair selects one RFC 6901
//! JSON pointer into the normalized tool input. A manifest loader must supply
//! the bindings and optional formats explicitly. Only PosixCommand format runs
//! the pure shell tokenizer; no execution, URL normalization, filesystem
//! resolution, environment lookup or default host field selection occurs here.
use crate::semantic_extractors::ExtractorTable;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Matcher {
    Argv,
    Path,
    Url,
}

pub struct Binding {
    pub tool: String,
    pub matcher: Matcher,
    pub pointer: String,
}

/// Explicit representation of the selected input value. No shape inference is
/// performed: a command string never silently becomes an argv array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Argv,
    PosixCommand,
    PowerShellCommand,
    CmdCommand,
    Path,
    Paths,
    Url,
}
impl Format {
    fn default_for(matcher: Matcher) -> Self {
        match matcher {
            Matcher::Argv => Self::Argv,
            Matcher::Path => Self::Path,
            Matcher::Url => Self::Url,
        }
    }
    fn supports(self, matcher: Matcher) -> bool {
        matches!(
            (self, matcher),
            (
                Self::Argv | Self::PosixCommand | Self::PowerShellCommand | Self::CmdCommand,
                Matcher::Argv
            ) | (Self::Path | Self::Paths, Matcher::Path)
                | (Self::Url, Matcher::Url)
        )
    }
}

#[derive(Debug, Default, Clone)]
pub struct Table {
    bindings: BTreeMap<String, BTreeMap<Matcher, String>>,
    formats: BTreeMap<(String, Matcher), Format>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Extracted {
    Argv(Vec<String>),
    /// A shell line of several simple commands, each decided on its own.
    Commands(Vec<Vec<String>>),
    Path(String),
    Paths(Vec<String>),
    Url(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownReason {
    NoExtractor,
    MissingValue,
    WrongType,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Extraction {
    Known(Extracted),
    /// Never replace unavailable or malformed evidence with an empty string or
    /// empty argv. Policy evaluation must preserve unknown through negation.
    Unknown(UnknownReason),
    /// A configured POSIX command could not be parsed. Preserve the static
    /// construct for the unsupported-command ask floor and audit metadata.
    UnsupportedCommand(&'static str),
}

fn valid_pointer(pointer: &str) -> bool {
    if !pointer.is_empty() && !pointer.starts_with('/') {
        return false;
    }
    let mut bytes = pointer.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'~' && !matches!(bytes.next(), Some(b'0' | b'1')) {
            return false;
        }
    }
    true
}

impl Table {
    /// The adapter declares command grammar; never infer it from host platform.
    pub fn format(&self, tool: &str, matcher: Matcher) -> Option<Format> {
        self.bindings.get(tool)?.get(&matcher)?;
        Some(
            self.formats
                .get(&(tool.to_owned(), matcher))
                .copied()
                .unwrap_or_else(|| Format::default_for(matcher)),
        )
    }
    /// Reject duplicate pairs rather than silently allowing later manifest
    /// entries to override earlier ones. Empty JSON pointer selects the root.
    pub fn new(bindings: impl IntoIterator<Item = Binding>) -> Result<Self, &'static str> {
        Self::with_formats(bindings, BTreeMap::new())
    }

    pub fn with_formats(
        bindings: impl IntoIterator<Item = Binding>,
        formats: BTreeMap<(String, Matcher), Format>,
    ) -> Result<Self, &'static str> {
        let mut table = Self::default();
        for binding in bindings {
            if binding.tool.trim().is_empty() || binding.tool.chars().any(char::is_control) {
                return Err("invalid extractor tool identity");
            }
            if !valid_pointer(&binding.pointer) {
                return Err("invalid extractor JSON pointer");
            }
            if table
                .bindings
                .entry(binding.tool)
                .or_default()
                .insert(binding.matcher, binding.pointer)
                .is_some()
            {
                return Err("duplicate tool matcher extractor");
            }
        }
        for ((tool, matcher), format) in &formats {
            if !table
                .bindings
                .get(tool)
                .is_some_and(|bindings| bindings.contains_key(matcher))
            {
                return Err("format without extractor binding");
            }
            if !format.supports(*matcher) {
                return Err("extractor format does not match matcher");
            }
        }
        table.formats = formats;
        Ok(table)
    }

    /// Support on at least one of two hosts. Use it only to ask whether a tool
    /// has an input at all: the pointers of both hosts may differ.
    pub fn or(mut self, other: Self) -> Self {
        for (tool, bindings) in other.bindings {
            let own = self.bindings.entry(tool.clone()).or_default();
            for (matcher, pointer) in bindings {
                if own.contains_key(&matcher) {
                    continue;
                }
                own.insert(matcher, pointer);
                if let Some(format) = other.formats.get(&(tool.clone(), matcher)) {
                    self.formats.insert((tool.clone(), matcher), *format);
                }
            }
        }
        self
    }

    /// Inventory of actual configured implementations, not a guessed default
    /// table or evidence that the host really emits the configured fields.
    pub fn inventory(&self) -> ExtractorTable {
        let mut result = ExtractorTable::default();
        for (tool, bindings) in &self.bindings {
            for matcher in bindings.keys() {
                match matcher {
                    Matcher::Argv => &mut result.argv_tools,
                    Matcher::Path => &mut result.path_tools,
                    Matcher::Url => &mut result.url_tools,
                }
                .insert(tool.clone());
            }
        }
        result
    }

    pub fn extract(&self, tool: &str, matcher: Matcher, input: &Value) -> Extraction {
        let Some(pointer) = self
            .bindings
            .get(tool)
            .and_then(|bindings| bindings.get(&matcher))
        else {
            return Extraction::Unknown(UnknownReason::NoExtractor);
        };
        let Some(value) = input.pointer(pointer) else {
            return Extraction::Unknown(UnknownReason::MissingValue);
        };
        let format = self
            .formats
            .get(&(tool.to_owned(), matcher))
            .copied()
            .unwrap_or_else(|| Format::default_for(matcher));
        let extracted = match format {
            Format::Argv => value
                .as_array()
                .filter(|values| {
                    !values.is_empty() && values.len() <= crate::shell_command::MAX_TOKENS
                })
                .and_then(|values| {
                    values
                        .iter()
                        .map(|value| value.as_str().map(str::to_owned))
                        .collect::<Option<Vec<_>>>()
                        .filter(|tokens| {
                            !tokens[0].is_empty()
                                && tokens.iter().all(|token| !token.contains('\0'))
                        })
                        .map(Extracted::Argv)
                }),
            Format::PosixCommand | Format::PowerShellCommand | Format::CmdCommand => {
                let Some(command) = value.as_str() else {
                    return Extraction::Unknown(UnknownReason::WrongType);
                };
                let parsed = match format {
                    Format::PowerShellCommand => {
                        crate::shell_command::parse_powershell_list(command)
                    }
                    Format::CmdCommand => {
                        crate::shell_command::parse_cmd(command).map(|tokens| vec![tokens])
                    }
                    _ => crate::shell_command::parse_list(command),
                };
                return match parsed {
                    Ok(mut commands) if commands.len() == 1 => {
                        Extraction::Known(Extracted::Argv(commands.remove(0)))
                    }
                    Ok(commands) => Extraction::Known(Extracted::Commands(commands)),
                    Err(error) => Extraction::UnsupportedCommand(error.construct),
                };
            }
            Format::Path => value
                .as_str()
                .filter(|value| !value.is_empty() && !value.contains('\0'))
                .map(|value| Extracted::Path(value.into())),
            Format::Paths => value
                .as_array()
                .filter(|values| !values.is_empty() && values.len() <= 4096)
                .and_then(|values| {
                    values
                        .iter()
                        .map(|value| {
                            value
                                .as_str()
                                .filter(|value| !value.is_empty() && !value.contains('\0'))
                                .map(str::to_owned)
                        })
                        .collect::<Option<Vec<_>>>()
                        .map(Extracted::Paths)
                }),
            Format::Url => value.as_str().map(|value| Extracted::Url(value.into())),
        };
        extracted.map_or(
            Extraction::Unknown(UnknownReason::WrongType),
            Extraction::Known,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn binding(tool: &str, matcher: Matcher, pointer: &str) -> Binding {
        Binding {
            tool: tool.into(),
            matcher,
            pointer: pointer.into(),
        }
    }

    #[test]
    fn configured_pointers_extract_exact_typed_values_without_normalization() {
        let table = Table::new([
            binding("Tool", Matcher::Argv, "/nested/0/a~1b/~0key"),
            binding("Tool", Matcher::Path, "/nested/0/path"),
            binding("Tool", Matcher::Url, "/nested/0/url"),
            binding("Root", Matcher::Argv, ""),
            binding("Escaped", Matcher::Path, "/~01"),
        ])
        .unwrap();
        let input = json!({"nested":[{"a/b":{"~key":["echo","a b","$HOME"]},
            "path":"../raw path", "url":"https://EXAMPLE.test/a%2fb?q=1"}], "~1":"literal"});
        assert_eq!(
            table.extract("Tool", Matcher::Argv, &input),
            Extraction::Known(Extracted::Argv(vec![
                "echo".into(),
                "a b".into(),
                "$HOME".into()
            ]))
        );
        assert_eq!(
            table.extract("Tool", Matcher::Path, &input),
            Extraction::Known(Extracted::Path("../raw path".into()))
        );
        assert_eq!(
            table.extract("Tool", Matcher::Url, &input),
            Extraction::Known(Extracted::Url("https://EXAMPLE.test/a%2fb?q=1".into()))
        );
        assert_eq!(
            table.extract("Root", Matcher::Argv, &json!([])),
            Extraction::Unknown(UnknownReason::WrongType)
        );
        assert_eq!(
            table.extract("Escaped", Matcher::Path, &input),
            Extraction::Known(Extracted::Path("literal".into()))
        );
        let inventory = table.inventory();
        assert_eq!(inventory.argv_tools, ["Root".into(), "Tool".into()].into());
        assert_eq!(
            inventory.path_tools,
            ["Escaped".into(), "Tool".into()].into()
        );
        assert_eq!(inventory.url_tools, ["Tool".into()].into());
    }

    #[test]
    fn unsupported_missing_and_malformed_inputs_remain_distinct_unknowns() {
        let table = Table::new([
            binding("Tool", Matcher::Argv, "/args"),
            binding("Tool", Matcher::Path, "/path"),
            binding("Tool", Matcher::Url, "/url"),
            binding("Index", Matcher::Path, "/items/01"),
        ])
        .unwrap();
        for tool in ["tool", "Tool.extra", "Other"] {
            assert_eq!(
                table.extract(tool, Matcher::Argv, &json!({"args":[]})),
                Extraction::Unknown(UnknownReason::NoExtractor)
            );
        }
        assert_eq!(
            table.extract("Index", Matcher::Argv, &json!({})),
            Extraction::Unknown(UnknownReason::NoExtractor)
        );
        assert_eq!(
            table.extract("Tool", Matcher::Argv, &json!({})),
            Extraction::Unknown(UnknownReason::MissingValue)
        );
        for value in [
            json!("echo unsafe"),
            json!(["echo", 1]),
            json!(null),
            json!({"0":"echo"}),
        ] {
            assert_eq!(
                table.extract("Tool", Matcher::Argv, &json!({"args":value})),
                Extraction::Unknown(UnknownReason::WrongType)
            );
        }
        for matcher in [Matcher::Path, Matcher::Url] {
            assert_eq!(
                table.extract("Tool", matcher, &json!({"path":[],"url":42})),
                Extraction::Unknown(UnknownReason::WrongType)
            );
        }
        assert_eq!(
            table.extract("Index", Matcher::Path, &json!({"items":["first","second"]})),
            Extraction::Unknown(UnknownReason::MissingValue)
        );
        assert_eq!(
            table.extract(
                "Index",
                Matcher::Path,
                &json!({"items":{"01":"literal key"}})
            ),
            Extraction::Known(Extracted::Path("literal key".into()))
        );
    }

    #[test]
    fn explicit_formats_parse_posix_and_keep_path_arrays_without_guessing() {
        let table = Table::with_formats(
            [
                binding("Shell", Matcher::Argv, "/command"),
                binding("Files", Matcher::Path, "/targets"),
                binding("Tokens", Matcher::Argv, "/args"),
            ],
            BTreeMap::from([
                (("Shell".into(), Matcher::Argv), Format::PosixCommand),
                (("Files".into(), Matcher::Path), Format::Paths),
            ]),
        )
        .unwrap();
        assert_eq!(
            table.extract("Shell", Matcher::Argv, &json!({"command":"git 'status'"})),
            Extraction::Known(Extracted::Argv(vec!["git".into(), "status".into()]))
        );
        assert!(matches!(
            table.extract(
                "Shell",
                Matcher::Argv,
                &json!({"command":"git status $(cat)"})
            ),
            Extraction::UnsupportedCommand(_)
        ));
        assert_eq!(
            table.extract(
                "Shell",
                Matcher::Argv,
                &json!({"command":"git status | cat"})
            ),
            Extraction::Known(Extracted::Commands(vec![
                vec!["git".into(), "status".into()],
                vec!["cat".into()]
            ]))
        );
        assert_eq!(
            table.extract("Shell", Matcher::Argv, &json!({"command":["git","status"]})),
            Extraction::Unknown(UnknownReason::WrongType)
        );
        assert_eq!(
            table.extract("Files", Matcher::Path, &json!({"targets":["one","../two"]})),
            Extraction::Known(Extracted::Paths(vec!["one".into(), "../two".into()]))
        );
        assert_eq!(
            table.extract("Files", Matcher::Path, &json!({"targets":"one"})),
            Extraction::Unknown(UnknownReason::WrongType)
        );
        assert_eq!(
            table.extract(
                "Tokens",
                Matcher::Argv,
                &json!({"args":["echo","$HOME","|"]})
            ),
            Extraction::Known(Extracted::Argv(vec![
                "echo".into(),
                "$HOME".into(),
                "|".into()
            ]))
        );
        assert_eq!(
            table.extract("Shell", Matcher::Argv, &json!({"args":["git","status"]})),
            Extraction::Unknown(UnknownReason::MissingValue)
        );
        assert_eq!(table.inventory().path_tools, ["Files".into()].into());
    }
    #[test]
    fn invalid_formats_and_unusable_extracted_arrays_fail_closed() {
        assert!(
            Table::with_formats(
                [binding("Tool", Matcher::Argv, "/args")],
                BTreeMap::from([(("Tool".into(), Matcher::Argv), Format::Paths)])
            )
            .is_err()
        );
        assert!(
            Table::with_formats(
                [binding("Tool", Matcher::Argv, "/args")],
                BTreeMap::from([(("Other".into(), Matcher::Argv), Format::PosixCommand)])
            )
            .is_err()
        );
        let table = Table::with_formats(
            [
                binding("Tool", Matcher::Argv, "/args"),
                binding("Tool", Matcher::Path, "/paths"),
            ],
            BTreeMap::from([(("Tool".into(), Matcher::Path), Format::Paths)]),
        )
        .unwrap();
        for args in [
            json!([]),
            json!([""]),
            json!(["echo", "a\0b"]),
            json!(["echo", 3]),
            json!(vec!["x"; crate::shell_command::MAX_TOKENS + 1]),
        ] {
            assert_eq!(
                table.extract("Tool", Matcher::Argv, &json!({"args":args})),
                Extraction::Unknown(UnknownReason::WrongType)
            );
        }
        for paths in [
            json!([]),
            json!([""]),
            json!(["safe", 3]),
            json!(["a\0b"]),
            json!(vec!["x"; 4097]),
        ] {
            assert_eq!(
                table.extract("Tool", Matcher::Path, &json!({"paths":paths})),
                Extraction::Unknown(UnknownReason::WrongType)
            );
        }
        assert_eq!(
            table.extract("Tool", Matcher::Argv, &json!({"args":["echo",""]})),
            Extraction::Known(Extracted::Argv(vec!["echo".into(), "".into()]))
        );
    }
    #[test]
    fn invalid_configuration_is_rejected_without_last_wins_behavior() {
        for pointer in ["args", "#/args", "/~", "/~2", "/~a"] {
            assert!(Table::new([binding("Tool", Matcher::Argv, pointer)]).is_err());
        }
        for tool in ["", "   ", "Tool\n"] {
            assert!(Table::new([binding(tool, Matcher::Argv, "/args")]).is_err());
        }
        assert!(
            Table::new([
                binding("Tool", Matcher::Argv, "/first"),
                binding("Tool", Matcher::Argv, "/second")
            ])
            .is_err()
        );
        assert_eq!(Table::default().inventory(), ExtractorTable::default());
    }
}
