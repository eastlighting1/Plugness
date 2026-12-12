//! Project retention decoding and clock-derived expiry thresholds, without I/O.
use crate::canonical::MAX_SAFE_INTEGER;
use plugness_types::{Duration, parameters::defaults};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadMode {
    Full,
    Redacted,
    HashOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub trail: Duration,
    pub ledger: Duration,
    pub sessions: Duration,
    pub payload: PayloadMode,
}

/// UTC millisecond thresholds. Only records strictly older than a threshold
/// have exceeded its retention period; equality remains retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cutoffs {
    pub trail: i64,
    pub ledger: i64,
    pub sessions: i64,
}

impl Policy {
    /// Decode only the retention member of a Project spec. Other spec members
    /// are intentionally left to the full resource schema validator.
    pub fn from_spec(spec: &Value) -> Result<Self, &'static str> {
        let spec = spec.as_object().ok_or("invalid_project_spec")?;
        let retention = spec
            .get("retention")
            .map(|value| value.as_object().ok_or("invalid_retention"))
            .transpose()?;
        if retention.is_some_and(|map| {
            map.keys()
                .any(|key| !matches!(key.as_str(), "trail" | "ledger" | "sessions" | "payload"))
        }) {
            return Err("invalid_retention");
        }
        let text = |key: &str, default: &'static str| {
            retention
                .and_then(|map| map.get(key))
                .map(|value| value.as_str().ok_or("invalid_retention"))
                .transpose()
                .map(|value| value.unwrap_or(default))
        };
        let duration = |key, default| {
            text(key, default)?
                .parse::<Duration>()
                .map_err(|_| "invalid_retention_duration")
        };
        let policy = Self {
            trail: duration("trail", defaults::RETENTION_TRAIL)?,
            ledger: duration("ledger", defaults::RETENTION_LEDGER)?,
            sessions: duration("sessions", defaults::RETENTION_SESSIONS)?,
            payload: match text("payload", defaults::RETENTION_PAYLOAD)? {
                "full" => PayloadMode::Full,
                "redacted" => PayloadMode::Redacted,
                "hash_only" => PayloadMode::HashOnly,
                _ => return Err("invalid_retention_payload"),
            },
        };
        policy.validate()?;
        Ok(policy)
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.trail < self.ledger {
            return Err("trail_retention_shorter_than_ledger");
        }
        Ok(())
    }

    /// The supplied clock and resulting thresholds must fit the Trail's exact
    /// JSON integer range. Never clamp an underflow or silently wrap it.
    pub fn cutoffs(&self, clock_ms: i64) -> Result<Cutoffs, &'static str> {
        self.validate()?;
        let valid = |value| (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&value);
        if !valid(clock_ms) {
            return Err("invalid_retention_clock");
        }
        let cutoff = |duration: Duration| {
            i64::try_from(duration.as_millis())
                .ok()
                .and_then(|millis| clock_ms.checked_sub(millis))
                .filter(|value| valid(*value))
                .ok_or("retention_cutoff_out_of_range")
        };
        Ok(Cutoffs {
            trail: cutoff(self.trail)?,
            ledger: cutoff(self.ledger)?,
            sessions: cutoff(self.sessions)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_and_partial_overrides_use_normative_milliseconds() {
        let policy = Policy::from_spec(&json!({})).unwrap();
        assert_eq!(policy, Policy::from_spec(&json!({"retention":{}})).unwrap());
        assert_eq!(policy.payload, PayloadMode::Redacted);
        assert_eq!(policy.trail.as_millis(), 365 * 86_400_000);
        assert_eq!(policy.ledger, policy.trail);
        assert_eq!(policy.sessions.as_millis(), 30 * 86_400_000);
        let custom = Policy::from_spec(
            &json!({"retention":{"sessions":"1ms","payload":"full"},"name":"ignored"}),
        )
        .unwrap();
        assert_eq!(custom.trail, policy.trail);
        assert_eq!(custom.sessions.as_millis(), 1);
        assert_eq!(custom.payload, PayloadMode::Full);
        assert_eq!(
            Policy::from_spec(&json!({"retention":{"payload":"hash_only"}}))
                .unwrap()
                .payload,
            PayloadMode::HashOnly
        );
    }

    #[test]
    fn malformed_values_and_shorter_trail_are_rejected() {
        for value in [
            json!(null),
            json!([]),
            json!({"retention":null}),
            json!({"retention":[]}),
            json!({"retention":{"unknown":"1d"}}),
            json!({"retention":{"trail":1}}),
            json!({"retention":{"ledger":null}}),
            json!({"retention":{"sessions":"0ms"}}),
            json!({"retention":{"trail":"3651d"}}),
            json!({"retention":{"sessions":"999999999999999999999999d"}}),
            json!({"retention":{"payload":"FULL"}}),
        ] {
            assert!(Policy::from_spec(&value).is_err());
        }
        assert_eq!(
            Policy::from_spec(&json!({"retention":{"trail":"30d"}})),
            Err("trail_retention_shorter_than_ledger")
        );
    }

    #[test]
    fn exact_cutoffs_accept_epoch_crossing_and_reject_overflow() {
        let policy = Policy::from_spec(
            &json!({"retention":{"trail":"2ms","ledger":"1ms","sessions":"1ms"}}),
        )
        .unwrap();
        assert_eq!(
            policy.cutoffs(1).unwrap(),
            Cutoffs {
                trail: -1,
                ledger: 0,
                sessions: 0
            }
        );
        assert_eq!(
            policy.cutoffs(MAX_SAFE_INTEGER).unwrap().trail,
            MAX_SAFE_INTEGER - 2
        );
        assert_eq!(
            policy.cutoffs(-MAX_SAFE_INTEGER + 2).unwrap().trail,
            -MAX_SAFE_INTEGER
        );
        assert_eq!(
            policy.cutoffs(-MAX_SAFE_INTEGER + 1),
            Err("retention_cutoff_out_of_range")
        );
        for clock in [i64::MIN, i64::MAX, MAX_SAFE_INTEGER + 1] {
            assert_eq!(policy.cutoffs(clock), Err("invalid_retention_clock"));
        }
        let mut inconsistent = policy;
        inconsistent.ledger = "3ms".parse().unwrap();
        assert_eq!(
            inconsistent.cutoffs(100),
            Err("trail_retention_shorter_than_ledger")
        );
    }
}
