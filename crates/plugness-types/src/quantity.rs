use crate::InvalidValue;
use std::{fmt, str::FromStr};

const UNITS: [(&str, u64); 5] = [
    ("d", 86_400_000),
    ("h", 3_600_000),
    ("m", 60_000),
    ("s", 1000),
    ("ms", 1),
];

/// RS-TYPE-06; exact integer milliseconds, bounded to 3650 days.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Duration(u64);
impl Duration {
    pub const MAX_MILLIS: u64 = 3650 * 86_400_000;
    pub fn as_millis(self) -> u64 {
        self.0
    }
}
impl FromStr for Duration {
    type Err = InvalidValue;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidValue("expected duration from 1ms through 3650d");
        let split = value.bytes().take_while(u8::is_ascii_digit).count();
        let (digits, unit) = value.split_at(split);
        if digits.is_empty() || digits.starts_with('0') {
            return Err(invalid());
        }
        let factor = UNITS
            .iter()
            .find(|(name, _)| *name == unit)
            .ok_or_else(invalid)?
            .1;
        let millis = digits
            .parse::<u64>()
            .ok()
            .and_then(|v| v.checked_mul(factor))
            .ok_or_else(invalid)?;
        if millis > Self::MAX_MILLIS {
            return Err(invalid());
        }
        Ok(Self(millis))
    }
}
impl fmt::Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (unit, factor) = UNITS
            .iter()
            .find(|(_, factor)| self.0 % factor == 0)
            .expect("milliseconds divide exactly");
        write!(f, "{}{unit}", self.0 / factor)
    }
}

/// RS-TYPE-07. Decimal text stays exact even beyond machine-integer range.
/// Runtime conversion is checked rather than silently rounding or overflowing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsdAmount(String);
impl Ord for UsdAmount {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let (a, af) = self.0.split_once('.').unwrap_or((&self.0, ""));
        let (b, bf) = other.0.split_once('.').unwrap_or((&other.0, ""));
        a.len()
            .cmp(&b.len())
            .then_with(|| a.cmp(b))
            .then_with(|| af.cmp(bf))
    }
}
impl PartialOrd for UsdAmount {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl FromStr for UsdAmount {
    type Err = InvalidValue;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let invalid =
            || InvalidValue("expected nonnegative decimal USD with at most six fractional digits");
        let (whole, fraction) = value
            .split_once('.')
            .map_or((value, None), |(a, b)| (a, Some(b)));
        if whole.is_empty()
            || !whole.bytes().all(|c| c.is_ascii_digit())
            || (whole.len() > 1 && whole.starts_with('0'))
        {
            return Err(invalid());
        }
        if fraction
            .is_some_and(|f| f.is_empty() || f.len() > 6 || !f.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err(invalid());
        }
        let fraction = fraction.unwrap_or("").trim_end_matches('0');
        Ok(Self(if fraction.is_empty() {
            whole.to_owned()
        } else {
            format!("{whole}.{fraction}")
        }))
    }
}
impl UsdAmount {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn checked_micro_usd(&self) -> Option<u64> {
        let (whole, fraction) = self.0.split_once('.').unwrap_or((&self.0, ""));
        let micros = whole.parse::<u64>().ok()?.checked_mul(1_000_000)?;
        let fraction = if fraction.is_empty() {
            0
        } else {
            fraction.parse::<u64>().ok()? * 10_u64.pow(6 - fraction.len() as u32)
        };
        micros.checked_add(fraction)
    }
}
impl fmt::Display for UsdAmount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// RS-TYPE-16; classifier scores do not use floating point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Permille(u16);
impl TryFrom<u16> for Permille {
    type Error = InvalidValue;
    fn try_from(value: u16) -> Result<Self, Self::Error> {
        if value > crate::parameters::defaults::PERMILLE_MAX {
            Err(InvalidValue("permille must be between 0 and 1000"))
        } else {
            Ok(Self(value))
        }
    }
}
impl Permille {
    pub fn get(self) -> u16 {
        self.0
    }
}

/// RS-TYPE-14; declared and measured levels can be compared without strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    L0,
    L1,
    L2,
    L3,
}
impl FromStr for Level {
    type Err = InvalidValue;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "L0" => Ok(Self::L0),
            "L1" => Ok(Self::L1),
            "L2" => Ok(Self::L2),
            "L3" => Ok(Self::L3),
            _ => Err(InvalidValue("expected enforcement level L0, L1, L2, or L3")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn durations_normalize_exactly_and_check_boundaries() {
        for (input, expected) in [
            ("120s", "2m"),
            ("1500ms", "1500ms"),
            ("24h", "1d"),
            ("1ms", "1ms"),
            ("3650d", "3650d"),
        ] {
            let parsed: Duration = input.parse().unwrap();
            assert_eq!(parsed.to_string(), expected);
            assert_eq!(parsed, parsed.to_string().parse().unwrap());
        }
        for input in [
            "0ms",
            "01s",
            "+1s",
            "1.5s",
            "1",
            "1S",
            "3651d",
            "315360000001ms",
            "999999999999999999999d",
            "18446744073709551615d",
        ] {
            assert!(input.parse::<Duration>().is_err(), "accepted {input}");
        }
        assert_eq!(
            "315360000000ms".parse::<Duration>().unwrap().as_millis(),
            Duration::MAX_MILLIS
        );
    }
    #[test]
    fn money_is_exact_with_no_floating_point() {
        for (input, canonical, micros) in [
            ("2.00", "2", 2_000_000),
            ("0.000001", "0.000001", 1),
            ("0.100000", "0.1", 100_000),
            ("0", "0", 0),
        ] {
            let parsed: UsdAmount = input.parse().unwrap();
            assert_eq!(parsed.as_str(), canonical);
            assert_eq!(parsed.checked_micro_usd(), Some(micros));
        }
        for input in [
            "",
            "00",
            "01.2",
            "-1",
            "+1",
            ".1",
            "1.",
            "1.0000001",
            "1e3",
            "NaN",
        ] {
            assert!(input.parse::<UsdAmount>().is_err());
        }
        assert_eq!(
            "18446744073709.551615"
                .parse::<UsdAmount>()
                .unwrap()
                .checked_micro_usd(),
            Some(u64::MAX)
        );
        assert_eq!(
            "18446744073709.551616"
                .parse::<UsdAmount>()
                .unwrap()
                .checked_micro_usd(),
            None
        );
        assert_eq!(
            "999999999999999999999999999"
                .parse::<UsdAmount>()
                .unwrap()
                .checked_micro_usd(),
            None
        );
    }
    #[test]
    fn scores_and_enforcement_levels_have_explicit_bounds() {
        assert_eq!(Permille::try_from(0).unwrap().get(), 0);
        assert!(Permille::try_from(1000).is_ok());
        assert!(Permille::try_from(1001).is_err());
        assert!(Level::L0 < Level::L1 && Level::L1 < Level::L2 && Level::L2 < Level::L3);
        assert!("L4".parse::<Level>().is_err());
    }
}
