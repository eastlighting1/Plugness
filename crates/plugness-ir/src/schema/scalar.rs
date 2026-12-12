use plugness_types::{DomainId, Duration, Handle, Name, ProjectPath, Sha256, UsdAmount};

#[derive(Debug, Clone, Copy)]
pub enum Scalar {
    ConnectorTemplate,
    ConnectorWholeValue,
    ReturnField,
    EnvName,
    HeaderName,
    BriefTemplate,
    VarName,
    FileUri,
    HandlePattern,
    Regex,
    MimeType,
    Semver,
    Url,
    FreeKey,
    RuleId,
    Glob,
    HostPattern,
    IpOrCidr,
    Name,
    Domain,
    Handle,
    Tool,
    TaskType,
    Secret,
    Path,
    Segment,
    Duration,
    Money,
    Level,
    Hash,
}

impl Scalar {
    pub(super) fn valid(self, value: &str) -> bool {
        match self {
            Self::ConnectorTemplate => {
                !value.contains('\0') && super::connector_template::parse(value).is_ok()
            }
            Self::ConnectorWholeValue => {
                !value.contains('\0') && super::connector_template::whole_value(value)
            }
            Self::ReturnField => {
                (1..=128).contains(&value.len())
                    && (value.as_bytes()[0].is_ascii_alphabetic() || value.starts_with('_'))
                    && value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.'))
            }
            Self::EnvName => {
                (1..=64).contains(&value.len())
                    && (value.as_bytes()[0].is_ascii_uppercase() || value.starts_with('_'))
                    && value
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
            }
            Self::HeaderName => {
                (1..=64).contains(&value.len())
                    && value.as_bytes()[0].is_ascii_alphabetic()
                    && value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            }
            Self::BriefTemplate => {
                (1..=plugness_types::parameters::defaults::BRIEF_TEMPLATE_MAX_BYTES)
                    .contains(&value.len())
                    && !value.contains('\0')
                    && super::brief_template::parse(value).is_ok()
            }
            Self::VarName => super::brief_template::variable_name(value),
            Self::FileUri => value
                .strip_prefix("file://")
                .is_some_and(|path| Self::Path.valid(path)),
            Self::HandlePattern => value.split_once('@').is_some_and(|(name, domain)| {
                (name == "*" || Self::Name.valid(name))
                    && (domain == "*" || Self::Domain.valid(domain))
            }),
            Self::Regex => crate::pattern::valid_regex(value),
            Self::MimeType => value.split_once('/').is_some_and(|(a, b)| {
                !a.is_empty()
                    && !b.is_empty()
                    && a.bytes().all(|c| c.is_ascii_lowercase())
                    && b.bytes().all(|c| {
                        c.is_ascii_lowercase()
                            || c.is_ascii_digit()
                            || matches!(c, b'.' | b'+' | b'-')
                    })
            }),
            Self::Semver => value.parse::<crate::version::Version>().is_ok(),
            Self::Url => {
                let Some((_, remainder)) = value.split_once("://") else {
                    return false;
                };
                if value.chars().any(|c| c.is_control() || c.is_whitespace())
                    || value.contains('\\')
                    || remainder
                        .split(['/', '?', '#'])
                        .next()
                        .is_none_or(|s| s.is_empty() || s.contains('@'))
                {
                    return false;
                }
                url::Url::parse(value).is_ok_and(|url| {
                    matches!(url.scheme(), "http" | "https")
                        && url.has_host()
                        && url.username().is_empty()
                        && url.password().is_none()
                })
            }
            Self::FreeKey => !value.contains('\0'),
            Self::RuleId => {
                (1..=64).contains(&value.len())
                    && value.as_bytes()[0].is_ascii_alphanumeric()
                    && value.bytes().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-'
                    })
            }
            Self::Glob => {
                (1..=512).contains(&value.chars().count())
                    && !value.contains(['[', ']', '{', '}', '\\', '\0'])
                    && value
                        .split('/')
                        .all(|part| !part.contains("**") || part == "**")
            }
            Self::HostPattern => valid_host(value),
            Self::IpOrCidr => valid_ip(value),
            Self::Name => value.parse::<Name>().is_ok(),
            Self::Domain => value.parse::<DomainId>().is_ok(),
            Self::Handle => value.parse::<Handle>().is_ok(),
            Self::Tool => {
                (1..=128).contains(&value.chars().count())
                    && !value.chars().any(|c| c.is_whitespace() || c.is_control())
            }
            Self::TaskType => {
                (1..=64).contains(&value.len())
                    && value.as_bytes()[0].is_ascii_lowercase()
                    && value.bytes().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-'
                    })
            }
            Self::Secret => value.strip_prefix("secret://").is_some_and(|name| {
                (1..=64).contains(&name.len())
                    && name.as_bytes()[0].is_ascii_alphanumeric()
                    && name.bytes().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-'
                    })
            }),
            Self::Path => value.parse::<ProjectPath>().is_ok(),
            Self::Segment => {
                value != "." && !value.contains('/') && value.parse::<ProjectPath>().is_ok()
            }
            Self::Duration => value.parse::<Duration>().is_ok(),
            Self::Money => value.parse::<UsdAmount>().is_ok(),
            Self::Level => matches!(value, "L0" | "L1" | "L2" | "L3"),
            Self::Hash => value.parse::<Sha256>().is_ok(),
        }
    }
    pub(super) fn normalize(self, value: &str) -> String {
        match self {
            Self::Duration => value
                .parse::<Duration>()
                .expect("validated duration")
                .to_string(),
            Self::Money => value
                .parse::<UsdAmount>()
                .expect("validated money")
                .to_string(),
            Self::Path => value
                .parse::<ProjectPath>()
                .expect("validated path")
                .as_str()
                .to_owned(),
            _ => value.to_owned(),
        }
    }
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::ConnectorTemplate => "ConnectorTemplate",
            Self::ConnectorWholeValue => "ConnectorWholeValue",
            Self::ReturnField => "ReturnField",
            Self::EnvName => "EnvName",
            Self::HeaderName => "HeaderName",
            Self::BriefTemplate => "BriefTemplate",
            Self::VarName => "VarName",
            Self::FileUri => "FileUri",
            Self::HandlePattern => "HandlePattern",
            Self::Regex => "Regex",
            Self::MimeType => "MimeType",
            Self::Semver => "Semver",
            Self::Url => "Url",
            Self::FreeKey => "string",
            Self::RuleId => "RuleId",
            Self::Glob => "Glob",
            Self::HostPattern => "HostPattern",
            Self::IpOrCidr => "IpOrCidr",
            Self::Name => "Name",
            Self::Domain => "DomainId",
            Self::Handle => "Handle",
            Self::Tool => "ToolName",
            Self::TaskType => "TaskType",
            Self::Secret => "SecretRef",
            Self::Path => "ProjectPath",
            Self::Segment => "PathSegment",
            Self::Duration => "Duration",
            Self::Money => "UsdAmount",
            Self::Level => "Level",
            Self::Hash => "Sha256",
        }
    }
}

fn valid_host(value: &str) -> bool {
    // IP literals are recognized here but rejected by CHK-6018 at stage 6,
    // preserving the specified diagnostic instead of a schema pattern error.
    if crate::semantic::is_ip_literal(value) {
        return true;
    }
    let host = value.strip_prefix("*.").unwrap_or(value);
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
}
fn valid_ip(value: &str) -> bool {
    let (address, prefix) = value
        .split_once('/')
        .map_or((value, None), |(address, prefix)| (address, Some(prefix)));
    let Ok(ip) = address.parse::<std::net::IpAddr>() else {
        return false;
    };
    if ip.to_string() != address {
        return false;
    }
    prefix.is_none_or(|prefix| {
        !prefix.is_empty()
            && prefix.bytes().all(|c| c.is_ascii_digit())
            && prefix
                .parse::<u8>()
                .is_ok_and(|p| p <= if ip.is_ipv4() { 32 } else { 128 })
    })
}
