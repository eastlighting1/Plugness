//! Dependency-free value types. Parsing performs no I/O (NFR-DC-01).
use std::{fmt, str::FromStr};
pub mod errors;
pub mod parameters;
mod quantity;
pub use quantity::{Duration, Level, Permille, UsdAmount};

pub use parameters::defaults::{API_VERSION, FRONTEND_PROTOCOL, IR_VERSION};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidValue(pub &'static str);

impl fmt::Display for InvalidValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for InvalidValue {}

/// RS-TYPE-01 / RS-ENV-06. Construction always checks the ASCII grammar.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Name(String);
impl FromStr for Name {
    type Err = InvalidValue;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty()
            || value.len() > parameters::defaults::NAME_MAX_CHARS
            || value.starts_with('-')
            || !value
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return Err(InvalidValue("expected a Name (RS-TYPE-01)"));
        }
        Ok(Self(value.into()))
    }
}
impl Name {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Separate from Name so storage APIs can require an explicit Domain.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DomainId(Name);
impl FromStr for DomainId {
    type Err = InvalidValue;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.parse().map(Self)
    }
}
impl DomainId {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// RS-TYPE-03; no implicit or default domain.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Handle {
    pub name: Name,
    pub domain: DomainId,
}
impl FromStr for Handle {
    type Err = InvalidValue;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (name, domain) = value
            .split_once('@')
            .ok_or(InvalidValue("expected name@domain"))?;
        Ok(Self {
            name: name.parse()?,
            domain: domain.parse()?,
        })
    }
}

/// RS-TYPE-15: hashes are represented in lowercase hexadecimal only.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sha256(String);
impl FromStr for Sha256 {
    type Err = InvalidValue;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.len() != parameters::defaults::HASH_HEX_CHARS
            || !value
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err(InvalidValue("expected 64 lowercase hexadecimal characters"));
        }
        Ok(Self(value.into()))
    }
}
impl Sha256 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// RS-TYPE-09. Lexical validation only; filesystem containment belongs to I/O.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProjectPath(String);
impl FromStr for ProjectPath {
    type Err = InvalidValue;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidValue("expected a relative portable ProjectPath (RS-TYPE-09)");
        if value.chars().count() > parameters::defaults::PROJECT_PATH_MAX_CHARS
            || value.contains('\\')
            || value.chars().any(char::is_control)
        {
            return Err(invalid());
        }
        let normalized = value.strip_suffix('/').unwrap_or(value);
        if normalized == "." {
            return Ok(Self(normalized.into()));
        }
        if normalized.is_empty() || normalized.contains(':') {
            return Err(invalid());
        }
        for segment in normalized.split('/') {
            let stem = segment.split('.').next().unwrap_or("").to_ascii_uppercase();
            let reserved = parameters::defaults::WINDOWS_RESERVED_NAMES.contains(&stem.as_str());
            if segment.is_empty()
                || segment == "."
                || segment == ".."
                || segment.ends_with(['.', ' '])
                || reserved
            {
                return Err(invalid());
            }
        }
        Ok(Self(normalized.into()))
    }
}
impl ProjectPath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn name_boundaries_and_grammar() {
        for value in ["a", "0", "a-b", &"a".repeat(64)] {
            assert!(value.parse::<Name>().is_ok());
        }
        for value in ["", "-a", "A", "a_b", "한글", &"a".repeat(65)] {
            assert!(value.parse::<Name>().is_err());
        }
    }
    #[test]
    fn handles_require_both_valid_parts() {
        assert_eq!(
            "worker@team".parse::<Handle>().unwrap().domain.as_str(),
            "team"
        );
        for value in ["worker", "@team", "worker@", "a@b@c", "a@-b"] {
            assert!(value.parse::<Handle>().is_err());
        }
    }
    #[test]
    fn hashes_reject_wrong_case_length_and_non_hex() {
        assert!("ab".repeat(32).parse::<Sha256>().is_ok());
        for value in [
            "A".repeat(64),
            "g".repeat(64),
            "a".repeat(63),
            "a".repeat(65),
        ] {
            assert!(value.parse::<Sha256>().is_err());
        }
    }
    #[test]
    fn paths_normalize_and_reject_cross_platform_hazards() {
        assert_eq!(
            "src/code/".parse::<ProjectPath>().unwrap().as_str(),
            "src/code"
        );
        assert_eq!(".".parse::<ProjectPath>().unwrap().as_str(), ".");
        for value in [
            "",
            "/",
            "/a",
            "../a",
            "a/../b",
            "a/./b",
            "a//b",
            "a//",
            "C:/a",
            "a\\b",
            "a/NUL.txt",
            "com1",
            "LpT9.log",
            "a.",
            "a ",
            "a\n",
            &"a".repeat(241),
        ] {
            assert!(value.parse::<ProjectPath>().is_err(), "accepted {value:?}");
        }
        for value in [
            "COM0",
            "LPT0",
            "COM10",
            "LPT10",
            "auxiliary",
            "한글/문서",
            &"a".repeat(240),
        ] {
            assert!(value.parse::<ProjectPath>().is_ok());
        }
        for name in ["CON", "PRN", "AUX", "NUL"]
            .into_iter()
            .map(str::to_owned)
            .chain((1..=9).flat_map(|n| [format!("COM{n}"), format!("LPT{n}")]))
        {
            for value in [
                name.clone(),
                name.to_lowercase(),
                format!("src/{name}.txt"),
                format!("{name}.one.two"),
            ] {
                assert!(
                    value.parse::<ProjectPath>().is_err(),
                    "accepted reserved path {value}"
                );
            }
        }
    }
}
