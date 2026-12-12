//! Evidence counters for Check.no_progress (B RS-CHECK-09/10). The distinct
//! defaults 3/4 belong to Check normalization, not E's generic illustrative N=5.
//! Caller supplies actual ordered observations; no host authentication/grant.
use crate::{canonical, schema};
use plugness_types::Sha256;
use serde_json::Value;

pub const MAX_ARGUMENT_BYTES: usize = 1024 * 1024;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidLimits,
    NotNormalized,
    InvalidTool,
    InvalidArguments,
    ArgumentLimit,
    CounterOverflow,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    same_call: u64,
    idle_turns: u64,
}
impl Limits {
    /// Both values must already be explicit; no generic shared-N default.
    pub fn compile(value: &Value) -> Result<Self, Error> {
        let fields = value.as_object().ok_or(Error::InvalidLimits)?;
        if fields.len() != 2 {
            return Err(Error::InvalidLimits);
        }
        let same_call = value["same_call"]
            .as_u64()
            .filter(|n| (2..=1000).contains(n))
            .ok_or(Error::InvalidLimits)?;
        let idle_turns = value["idle_turns"]
            .as_u64()
            .filter(|n| (1..=1000).contains(n))
            .ok_or(Error::InvalidLimits)?;
        Ok(Self {
            same_call,
            idle_turns,
        })
    }
    pub fn from_check(name: &str, spec: &Value) -> Result<Self, Error> {
        let normalized = schema::normalize_spec("Check", name, spec, &Value::Null)
            .map_err(|_| Error::InvalidLimits)?;
        if normalized.value != *spec {
            return Err(Error::NotNormalized);
        }
        Self::compile(&spec["no_progress"])
    }
    pub fn same_call(&self) -> u64 {
        self.same_call
    }
    pub fn idle_turns(&self) -> u64 {
        self.idle_turns
    }
    pub fn tighten(self, live: Self) -> Self {
        Self {
            same_call: self.same_call.min(live.same_call),
            idle_turns: self.idle_turns.min(live.idle_turns),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assessment {
    pub same_call: bool,
    pub idle_turns: bool,
}
impl Assessment {
    pub fn exhausted(&self) -> bool {
        self.same_call || self.idle_turns
    }
}
/// Stores tool name and digest only. A completed turn is not a tool-call reset;
/// an intervening different call resets the consecutive-call run to one.
pub struct Tracker {
    previous_call: Option<(String, Sha256)>,
    same_calls: u64,
    previous_diff: Sha256,
    idle_turns: u64,
}
impl Tracker {
    /// Baseline must be the observed Workcell diff before the first tracked turn.
    pub fn new(baseline: Sha256) -> Self {
        Self {
            previous_call: None,
            same_calls: 0,
            previous_diff: baseline,
            idle_turns: 0,
        }
    }
    pub fn same_call_count(&self) -> u64 {
        self.same_calls
    }
    pub fn idle_turn_count(&self) -> u64 {
        self.idle_turns
    }
    pub fn observe_call(&mut self, tool: &str, args: &Value) -> Result<(), Error> {
        if tool.is_empty() || tool.len() > 4096 || tool.chars().any(char::is_control) {
            return Err(Error::InvalidTool);
        }
        let mut remaining = MAX_ARGUMENT_BYTES;
        argument_bound(args, 0, &mut remaining)?;
        let digest = canonical::hash(args)
            .map_err(|_| Error::InvalidArguments)?
            .parse::<Sha256>()
            .map_err(|_| Error::InvalidArguments)?;
        let count = if self
            .previous_call
            .as_ref()
            .is_some_and(|(name, prior)| name == tool && prior == &digest)
        {
            increment(self.same_calls)?
        } else {
            1
        };
        self.previous_call = Some((tool.into(), digest));
        self.same_calls = count;
        Ok(())
    }
    pub fn complete_turn(&mut self, diff: Sha256) -> Result<(), Error> {
        let count = if self.previous_diff == diff {
            increment(self.idle_turns)?
        } else {
            0
        };
        self.previous_diff = diff;
        self.idle_turns = count;
        Ok(())
    }
    pub fn check(&self, limits: &Limits) -> Assessment {
        Assessment {
            same_call: self.same_calls >= limits.same_call,
            idle_turns: self.idle_turns >= limits.idle_turns,
        }
    }
}
fn increment(value: u64) -> Result<u64, Error> {
    value
        .checked_add(1)
        .filter(|n| *n <= canonical::MAX_SAFE_INTEGER as u64)
        .ok_or(Error::CounterOverflow)
}
// Conservative escaped-JSON upper bound, checked before canonical allocation.
// At most 33 recursion frames; oversized scalar data cannot allocate a digest buffer.
fn argument_bound(value: &Value, depth: usize, left: &mut usize) -> Result<(), Error> {
    if depth > 32 {
        return Err(Error::ArgumentLimit);
    }
    fn charge(left: &mut usize, size: usize) -> Result<(), Error> {
        *left = left.checked_sub(size).ok_or(Error::ArgumentLimit)?;
        Ok(())
    }
    charge(left, 2)?;
    match value {
        Value::String(s) => charge(left, s.len().checked_mul(6).ok_or(Error::ArgumentLimit)?)?,
        Value::Array(values) => {
            for value in values {
                charge(left, 1)?;
                argument_bound(value, depth + 1, left)?
            }
        }
        Value::Object(values) => {
            for (key, value) in values {
                charge(
                    left,
                    key.len()
                        .checked_mul(6)
                        .and_then(|n| n.checked_add(4))
                        .ok_or(Error::ArgumentLimit)?,
                )?;
                argument_bound(value, depth + 1, left)?
            }
        }
        _ => charge(left, 24)?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn overflow_never_changes_observation() {
        let hash = "0".repeat(64).parse::<Sha256>().unwrap();
        let mut tracker = Tracker::new(hash.clone());
        tracker.observe_call("tool", &json!({})).unwrap();
        tracker.same_calls = canonical::MAX_SAFE_INTEGER as u64;
        assert_eq!(
            tracker.observe_call("tool", &json!({})),
            Err(Error::CounterOverflow)
        );
        assert_eq!(
            tracker.same_call_count(),
            canonical::MAX_SAFE_INTEGER as u64
        );
        tracker.idle_turns = canonical::MAX_SAFE_INTEGER as u64;
        assert_eq!(tracker.complete_turn(hash), Err(Error::CounterOverflow));
        assert_eq!(
            tracker.idle_turn_count(),
            canonical::MAX_SAFE_INTEGER as u64
        );
    }
}
