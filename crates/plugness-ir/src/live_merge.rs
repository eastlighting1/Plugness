//! Pure, explicitly directed Live merge primitives (Annex E 4.2).
use crate::canonical;
use plugness_types::UsdAmount;
use serde_json::Value;
use std::collections::BTreeMap;

pub const MAX_VALUE_BYTES: usize = 1024 * 1024;
pub const MAX_VALUE_NODES: usize = 65_536;
pub const MAX_SET_ITEMS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeKind {
    Intersect,
    Union,
    Min,
    Max,
    Free,
    EnumOrder(Vec<String>),
    BoolStrict { strict: bool },
    Approval,
    ApprovalMinUsd,
    ApprovalMinUsdMap,
    StricterPolicy,
    Immutable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidValue,
    BoundExceeded,
    WrongType,
    InvalidOrder,
    UnknownEnumValue,
    ImmutableField,
    UnsupportedPolicy,
    NoStartValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub value: Value,
    /// No approval authentication is performed by this module.
    pub approval_pending: bool,
}

/// Session presence takes precedence even when its value is JSON null.
/// Selection happens before tightening; domain and session are not cumulatively merged.
pub fn effective(
    kind: &MergeKind,
    start: &Value,
    domain: Option<&Value>,
    session: Option<&Value>,
) -> Result<Outcome, Error> {
    bounded(start)?;
    let Some(live) = session.or(domain) else {
        return Ok(Outcome {
            value: start.clone(),
            approval_pending: false,
        });
    };
    bounded(live)?;
    if matches!(kind, MergeKind::Approval) {
        return Ok(Outcome {
            value: start.clone(),
            approval_pending: live != start,
        });
    }
    if matches!(
        kind,
        MergeKind::ApprovalMinUsd | MergeKind::ApprovalMinUsdMap
    ) {
        let outcome = if matches!(kind, MergeKind::ApprovalMinUsd) {
            approval_min_usd(start, live)?
        } else {
            approval_min_usd_map(start, live)?
        };
        bounded(&outcome.value)?;
        return Ok(outcome);
    }
    let value = match kind {
        MergeKind::Intersect | MergeKind::Union => {
            let mut left = set(start)?;
            let right = set(live)?;
            if matches!(kind, MergeKind::Intersect) {
                left.retain(|key, _| right.contains_key(key));
            } else {
                left.extend(right);
            }
            if left.len() > MAX_SET_ITEMS {
                return Err(Error::BoundExceeded);
            }
            Value::Array(left.into_values().collect())
        }
        MergeKind::Min | MergeKind::Max => {
            let left = start.as_i64().ok_or(Error::WrongType)?;
            let right = live.as_i64().ok_or(Error::WrongType)?;
            Value::from(if matches!(kind, MergeKind::Min) {
                left.min(right)
            } else {
                left.max(right)
            })
        }
        MergeKind::Free => live.clone(),
        MergeKind::EnumOrder(order) => {
            if order.is_empty() || order.len() > MAX_SET_ITEMS {
                return Err(Error::InvalidOrder);
            }
            let mut seen = std::collections::BTreeSet::new();
            let mut bytes = 0usize;
            for member in order {
                bytes = bytes
                    .checked_add(member.len())
                    .ok_or(Error::BoundExceeded)?;
                if bytes > MAX_VALUE_BYTES {
                    return Err(Error::BoundExceeded);
                }
                if !seen.insert(member) {
                    return Err(Error::InvalidOrder);
                }
            }
            let left = start.as_str().ok_or(Error::WrongType)?;
            let right = live.as_str().ok_or(Error::WrongType)?;
            let a = order
                .iter()
                .position(|v| v == left)
                .ok_or(Error::UnknownEnumValue)?;
            let b = order
                .iter()
                .position(|v| v == right)
                .ok_or(Error::UnknownEnumValue)?;
            Value::String(order[a.max(b)].clone())
        }
        MergeKind::BoolStrict { strict } => {
            let left = start.as_bool().ok_or(Error::WrongType)?;
            let right = live.as_bool().ok_or(Error::WrongType)?;
            Value::Bool(if left == *strict || right == *strict {
                *strict
            } else {
                !strict
            })
        }
        MergeKind::StricterPolicy => return Err(Error::UnsupportedPolicy),
        MergeKind::Immutable => return Err(Error::ImmutableField),
        MergeKind::Approval | MergeKind::ApprovalMinUsd | MergeKind::ApprovalMinUsdMap => {
            unreachable!("handled before merge")
        }
    };
    bounded(&value)?;
    Ok(Outcome {
        value,
        approval_pending: false,
    })
}

fn usd(value: &Value) -> Result<UsdAmount, Error> {
    value
        .as_str()
        .ok_or(Error::WrongType)?
        .parse()
        .map_err(|_| Error::InvalidValue)
}

fn approval_min_usd(start: &Value, live: &Value) -> Result<Outcome, Error> {
    let start = usd(start)?;
    let live = usd(live)?;
    let approval_pending = live > start;
    let amount = if approval_pending { start } else { live };
    Ok(Outcome {
        value: Value::String(amount.to_string()),
        approval_pending,
    })
}

fn approval_min_usd_map(start: &Value, live: &Value) -> Result<Outcome, Error> {
    let start = start.as_object().ok_or(Error::WrongType)?;
    let live = live.as_object().ok_or(Error::WrongType)?;
    let mut value = serde_json::Map::new();
    // Omitted overrides cannot remove existing caps; validate even omitted caps.
    for (key, cap) in start {
        value.insert(key.clone(), Value::String(usd(cap)?.to_string()));
    }
    let mut approval_pending = false;
    for (key, cap) in live {
        let initial = start.get(key).ok_or(Error::NoStartValue)?;
        let outcome = approval_min_usd(initial, cap)?;
        approval_pending |= outcome.approval_pending;
        value.insert(key.clone(), outcome.value);
    }
    Ok(Outcome {
        value: Value::Object(value),
        approval_pending,
    })
}

fn set(value: &Value) -> Result<BTreeMap<Vec<u8>, Value>, Error> {
    let array = value.as_array().ok_or(Error::WrongType)?;
    if array.len() > MAX_SET_ITEMS {
        return Err(Error::BoundExceeded);
    }
    array
        .iter()
        .map(|v| {
            Ok((
                canonical::to_vec(v).map_err(|_| Error::InvalidValue)?,
                v.clone(),
            ))
        })
        .collect()
}

fn bounded(value: &Value) -> Result<(), Error> {
    fn visit(
        value: &Value,
        depth: usize,
        nodes: &mut usize,
        bytes: &mut usize,
    ) -> Result<(), Error> {
        *nodes += 1;
        if depth > 32 || *nodes > MAX_VALUE_NODES {
            return Err(Error::BoundExceeded);
        }
        match value {
            Value::String(s) => *bytes = bytes.checked_add(s.len()).ok_or(Error::BoundExceeded)?,
            Value::Array(a) => {
                for child in a {
                    visit(child, depth + 1, nodes, bytes)?;
                }
            }
            Value::Object(o) => {
                for (key, child) in o {
                    *bytes = bytes.checked_add(key.len()).ok_or(Error::BoundExceeded)?;
                    if *bytes > MAX_VALUE_BYTES {
                        return Err(Error::BoundExceeded);
                    }
                    visit(child, depth + 1, nodes, bytes)?;
                }
            }
            _ => {}
        }
        if *bytes > MAX_VALUE_BYTES {
            return Err(Error::BoundExceeded);
        }
        Ok(())
    }
    visit(value, 0, &mut 0, &mut 0)?;
    if canonical::to_vec(value)
        .map_err(|_| Error::InvalidValue)?
        .len()
        > MAX_VALUE_BYTES
    {
        return Err(Error::BoundExceeded);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn merge(kind: MergeKind, start: Value, live: Value) -> Value {
        effective(&kind, &start, Some(&live), None).unwrap().value
    }
    #[test]
    fn sets_are_canonical_unique_and_tighten() {
        assert_eq!(
            merge(
                MergeKind::Intersect,
                json!(["b", "a", "a"]),
                json!(["a", "c"])
            ),
            json!(["a"])
        );
        assert_eq!(
            merge(MergeKind::Union, json!(["b", "a", "a"]), json!(["a", "c"])),
            json!(["a", "b", "c"])
        );
        assert_eq!(
            merge(MergeKind::Intersect, json!([1]), json!([2])),
            json!([])
        );
        assert_eq!(
            merge(
                MergeKind::Union,
                json!([{"b":2,"a":1}]),
                json!([{"a":1,"b":2}])
            ),
            json!([{"a":1,"b":2}])
        );
    }
    #[test]
    fn numeric_direction_is_explicit_and_integer_only() {
        for start in -10..10 {
            for live in -10..10 {
                assert_eq!(
                    merge(MergeKind::Min, json!(start), json!(live)),
                    json!(start.min(live))
                );
                assert_eq!(
                    merge(MergeKind::Max, json!(start), json!(live)),
                    json!(start.max(live))
                );
            }
        }
        assert_eq!(
            effective(&MergeKind::Min, &json!(1), Some(&json!(1.5)), None),
            Err(Error::InvalidValue)
        );
        assert_eq!(
            effective(&MergeKind::Min, &json!(1), Some(&json!("2")), None),
            Err(Error::WrongType)
        );
    }
    #[test]
    fn enum_and_boolean_orders_are_declared() {
        let order = MergeKind::EnumOrder(vec!["full".into(), "workspace".into(), "read".into()]);
        assert_eq!(
            merge(order.clone(), json!("workspace"), json!("read")),
            json!("read")
        );
        assert_eq!(merge(order, json!("read"), json!("full")), json!("read"));
        for strict in [true, false] {
            for start in [true, false] {
                for live in [true, false] {
                    assert_eq!(
                        merge(MergeKind::BoolStrict { strict }, json!(start), json!(live)),
                        json!(if start == strict || live == strict {
                            strict
                        } else {
                            !strict
                        })
                    );
                }
            }
        }
        assert_eq!(
            effective(
                &MergeKind::EnumOrder(vec!["x".into(), "x".into()]),
                &json!("x"),
                Some(&json!("x")),
                None
            ),
            Err(Error::InvalidOrder)
        );
    }
    #[test]
    fn precedence_free_approval_and_unsupported_are_explicit() {
        assert_eq!(
            effective(
                &MergeKind::Min,
                &json!(10),
                Some(&json!(2)),
                Some(&json!(8))
            )
            .unwrap()
            .value,
            json!(8)
        );
        assert_eq!(
            effective(
                &MergeKind::Free,
                &json!(10),
                Some(&json!(2)),
                Some(&Value::Null)
            )
            .unwrap()
            .value,
            Value::Null
        );
        assert_eq!(
            effective(&MergeKind::Immutable, &json!(10), None, None)
                .unwrap()
                .value,
            json!(10)
        );
        assert_eq!(
            effective(&MergeKind::Immutable, &json!(10), Some(&json!(2)), None),
            Err(Error::ImmutableField)
        );
        assert_eq!(
            effective(
                &MergeKind::StricterPolicy,
                &json!([]),
                Some(&json!([])),
                None
            ),
            Err(Error::UnsupportedPolicy)
        );
        let pending = effective(&MergeKind::Approval, &json!(10), Some(&json!(20)), None).unwrap();
        assert_eq!(pending.value, json!(10));
        assert!(pending.approval_pending);
    }
    #[test]
    fn resource_limits_and_unsafe_numbers_fail() {
        assert_eq!(
            effective(
                &MergeKind::Union,
                &json!([]),
                Some(&json!(vec![0; MAX_SET_ITEMS + 1])),
                None
            ),
            Err(Error::BoundExceeded)
        );
        assert_eq!(
            effective(
                &MergeKind::Free,
                &json!(0),
                Some(&json!("x".repeat(MAX_VALUE_BYTES + 1))),
                None
            ),
            Err(Error::BoundExceeded)
        );
        assert_eq!(
            effective(&MergeKind::Min, &json!(9007199254740992_i64), None, None),
            Err(Error::InvalidValue)
        );
    }

    #[test]
    fn approval_usd_preserves_exact_large_and_micro_amounts() {
        for (start, live, expected, pending) in [
            (
                "999999999999999999999999999999.000002",
                "999999999999999999999999999999.000001",
                "999999999999999999999999999999.000001",
                false,
            ),
            ("0.000001", "0.000002", "0.000001", true),
            ("10.000000", "10", "10", false),
            ("0.1", "0.09", "0.09", false),
            ("10", "0", "0", false),
        ] {
            let outcome = effective(
                &MergeKind::ApprovalMinUsd,
                &json!(start),
                Some(&json!(live)),
                None,
            )
            .unwrap();
            assert_eq!(outcome.value, json!(expected));
            assert_eq!(outcome.approval_pending, pending);
        }
    }

    #[test]
    fn approval_usd_maps_preserve_omitted_caps_and_hold_raises() {
        let start = json!({"session_usd":"10","task_usd":"20.00","day_usd":"30"});
        let live = json!({"session_usd":"5","task_usd":"21"});
        let outcome = effective(&MergeKind::ApprovalMinUsdMap, &start, Some(&live), None).unwrap();
        assert_eq!(
            outcome.value,
            json!({"session_usd":"5","task_usd":"20","day_usd":"30"})
        );
        assert!(outcome.approval_pending);
        let omitted = effective(
            &MergeKind::ApprovalMinUsdMap,
            &start,
            Some(&json!({})),
            None,
        )
        .unwrap();
        assert_eq!(
            omitted.value,
            json!({"session_usd":"10","task_usd":"20","day_usd":"30"})
        );
        assert!(!omitted.approval_pending);
        assert_eq!(
            effective(
                &MergeKind::ApprovalMinUsdMap,
                &start,
                Some(&json!({"domain_usd":"1"})),
                None
            ),
            Err(Error::NoStartValue)
        );
    }

    #[test]
    fn approval_usd_rejects_nondecimal_and_wrong_types() {
        for bad in [
            json!(1),
            json!(null),
            json!(true),
            json!("-1"),
            json!("1e3"),
            json!("0.0000001"),
            json!("01"),
        ] {
            assert!(effective(&MergeKind::ApprovalMinUsd, &json!("10"), Some(&bad), None).is_err());
            assert!(effective(&MergeKind::ApprovalMinUsd, &bad, Some(&json!("1")), None).is_err());
        }
        assert_eq!(
            effective(
                &MergeKind::ApprovalMinUsdMap,
                &json!({"cap":"bad"}),
                Some(&json!({})),
                None
            ),
            Err(Error::InvalidValue)
        );
        assert_eq!(
            effective(
                &MergeKind::ApprovalMinUsdMap,
                &json!({"cap":"10"}),
                Some(&json!({"cap":null})),
                None
            ),
            Err(Error::WrongType)
        );
        assert_eq!(
            effective(
                &MergeKind::ApprovalMinUsdMap,
                &json!([]),
                Some(&json!({})),
                None
            ),
            Err(Error::WrongType)
        );
    }
}
