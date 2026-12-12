//! Semantic-version parsing and precedence without numeric overflow.
use std::cmp::Ordering;

#[derive(Debug, Clone)]
pub struct Version {
    core: [String; 3],
    prerelease: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Range {
    min: Option<Version>,
    max: Option<Version>,
}
impl std::fmt::Display for Version {
    /// Comparison form: build metadata is deliberately excluded.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.core.join("."))?;
        if !self.prerelease.is_empty() {
            write!(f, "-{}", self.prerelease.join("."))?;
        }
        Ok(())
    }
}
impl std::fmt::Display for Range {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (&self.min, &self.max) {
            (Some(min), Some(max)) => write!(f, ">={min}, <={max}"),
            (Some(min), None) => write!(f, ">={min}"),
            (None, Some(max)) => write!(f, "<={max}"),
            (None, None) => write!(f, "any version"),
        }
    }
}
impl Range {
    pub fn new(min: Option<&str>, max: Option<&str>) -> Result<Self, &'static str> {
        let min = min.map(str::parse::<Version>).transpose()?;
        let max = max.map(str::parse::<Version>).transpose()?;
        if matches!((&min,&max), (Some(min),Some(max)) if min.precedence(max) == Ordering::Greater)
        {
            return Err("version range is inverted");
        }
        Ok(Self { min, max })
    }
    pub fn contains(&self, version: &Version) -> bool {
        self.min
            .as_ref()
            .is_none_or(|min| version.precedence(min) != Ordering::Less)
            && self
                .max
                .as_ref()
                .is_none_or(|max| version.precedence(max) != Ordering::Greater)
    }
}

fn numeric(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}
fn valid_number(value: &str) -> bool {
    numeric(value) && (value.len() == 1 || !value.starts_with('0'))
}
fn identifiers(value: &str, prerelease: bool) -> Option<Vec<String>> {
    value
        .split('.')
        .map(|part| {
            (!part.is_empty()
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && (!prerelease || !numeric(part) || valid_number(part)))
            .then(|| part.to_owned())
        })
        .collect()
}
impl std::str::FromStr for Version {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (value, build) = value
            .split_once('+')
            .map_or((value, None), |(a, b)| (a, Some(b)));
        if build.is_some_and(|b| identifiers(b, false).is_none()) {
            return Err("invalid build metadata");
        }
        let (core, pre) = value
            .split_once('-')
            .map_or((value, None), |(a, b)| (a, Some(b)));
        let core: Vec<_> = core.split('.').collect();
        if core.len() != 3 || !core.iter().all(|part| valid_number(part)) {
            return Err("invalid version core");
        }
        Ok(Self {
            core: [core[0].into(), core[1].into(), core[2].into()],
            prerelease: pre
                .map(|p| identifiers(p, true).ok_or("invalid prerelease"))
                .transpose()?
                .unwrap_or_default(),
        })
    }
}
impl Version {
    /// Build metadata does not participate in precedence.
    pub fn precedence(&self, other: &Self) -> Ordering {
        for (a, b) in self.core.iter().zip(&other.core) {
            let order = a.len().cmp(&b.len()).then_with(|| a.cmp(b));
            if order != Ordering::Equal {
                return order;
            }
        }
        match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
            (true, false) => return Ordering::Greater,
            (false, true) => return Ordering::Less,
            _ => {}
        }
        for (a, b) in self.prerelease.iter().zip(&other.prerelease) {
            let order = match (numeric(a), numeric(b)) {
                (true, true) => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
                (true, false) => Ordering::Less,
                (false, true) => Ordering::Greater,
                _ => a.cmp(b),
            };
            if order != Ordering::Equal {
                return order;
            }
        }
        self.prerelease.len().cmp(&other.prerelease.len())
    }
}

#[test]
fn precedence_handles_prereleases_metadata_and_large_numbers() {
    let ordered = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0-rc.1",
        "1.0.0",
        "2.0.0",
        "999999999999999999999999.0.0",
    ];
    for pair in ordered.windows(2) {
        assert_eq!(
            pair[0]
                .parse::<Version>()
                .unwrap()
                .precedence(&pair[1].parse().unwrap()),
            Ordering::Less
        );
    }
    assert_eq!(
        "1.0.0+build.01"
            .parse::<Version>()
            .unwrap()
            .precedence(&"1.0.0+other".parse().unwrap()),
        Ordering::Equal
    );
    for invalid in [
        "1.0",
        "01.0.0",
        "1.0.0-01",
        "1.0.0-",
        "1.0.0+",
        "1.0.0+a+b",
        "1.0.0-a..b",
    ] {
        assert!(invalid.parse::<Version>().is_err(), "{invalid}");
    }
}
