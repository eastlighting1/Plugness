//! Integer-only Budget arithmetic (DR-BUD-01/05/07/10). No persistence, UTC
//! aggregation, Live authorization, task transitions, or measured-usage claims.
use crate::canonical::MAX_SAFE_INTEGER;
use plugness_types::UsdAmount;
use std::collections::BTreeMap;

pub const ESTIMATED_OUTPUT_FLOOR: u64 = 16_384;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    BudgetOverflow,
    InvalidPricing,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}
/// Integer micro-USD per million tokens, independently for each token kind.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Prices {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub tokens: Tokens,
    pub estimated: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelPrice {
    pub prices: Prices,
    pub max_output_tokens: Option<u64>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedPrice {
    pub prices: Prices,
    pub max_output_tokens: Option<u64>,
    pub estimated: bool,
}
/// Exact decimal conversion, with no truncation. Prices and limits may span u64;
/// persisted cost totals have the stricter canonical-safe bound below.
pub fn usd_micro(value: &UsdAmount) -> Result<u64, Error> {
    value.checked_micro_usd().ok_or(Error::BudgetOverflow)
}
/// Ceil independently per kind, then sum. Quotient/remainder avoids overflowing
/// even when an individual u64×u64 product is near the u128 maximum.
pub fn cost(tokens: &Tokens, prices: &Prices) -> Result<u64, Error> {
    let mut total = 0u128;
    for (count, price) in [
        (tokens.input, prices.input),
        (tokens.output, prices.output),
        (tokens.cache_read, prices.cache_read),
        (tokens.cache_write, prices.cache_write),
    ] {
        let product = u128::from(count)
            .checked_mul(u128::from(price))
            .ok_or(Error::BudgetOverflow)?;
        let rounded = product / 1_000_000 + u128::from(product % 1_000_000 != 0);
        total = total.checked_add(rounded).ok_or(Error::BudgetOverflow)?;
        if total > MAX_SAFE_INTEGER as u128 {
            return Err(Error::BudgetOverflow);
        }
    }
    Ok(total as u64)
}
fn max_valid(value: Option<u64>) -> bool {
    value.is_none_or(|n| (1..=10_000_000).contains(&n))
}
/// Complete reported counts remain measured; absence estimates cached kinds as
/// zero. Partial-host-usage recognition belongs to the host adapter, not here.
pub fn usage(
    reported: Option<Tokens>,
    input_bytes: u64,
    max_output_tokens: Option<u64>,
) -> Result<Usage, Error> {
    if !max_valid(max_output_tokens) {
        return Err(Error::InvalidPricing);
    }
    match reported {
        Some(tokens) => Ok(Usage {
            tokens,
            estimated: false,
        }),
        None => Ok(Usage {
            tokens: Tokens {
                input: input_bytes / 2 + input_bytes % 2,
                output: max_output_tokens
                    .unwrap_or(ESTIMATED_OUTPUT_FLOOR)
                    .max(ESTIMATED_OUTPUT_FLOOR),
                cache_read: 0,
                cache_write: 0,
            },
            estimated: true,
        }),
    }
}
/// Missing-model pricing takes a componentwise maximum, never a guessed model.
/// Cost consumers must propagate usage.estimated OR SelectedPrice.estimated.
pub fn select_prices(
    table: &BTreeMap<String, ModelPrice>,
    model: &str,
) -> Result<SelectedPrice, Error> {
    if table.is_empty()
        || table.len() > 256
        || table.values().any(|row| !max_valid(row.max_output_tokens))
    {
        return Err(Error::InvalidPricing);
    }
    if let Some(row) = table.get(model) {
        return Ok(SelectedPrice {
            prices: row.prices,
            max_output_tokens: row.max_output_tokens,
            estimated: false,
        });
    }
    let mut prices = Prices::default();
    let mut maximum = ESTIMATED_OUTPUT_FLOOR;
    for row in table.values() {
        prices.input = prices.input.max(row.prices.input);
        prices.output = prices.output.max(row.prices.output);
        prices.cache_read = prices.cache_read.max(row.prices.cache_read);
        prices.cache_write = prices.cache_write.max(row.prices.cache_write);
        maximum = maximum.max(row.max_output_tokens.unwrap_or(ESTIMATED_OUTPUT_FLOOR));
    }
    Ok(SelectedPrice {
        prices,
        max_output_tokens: Some(maximum),
        estimated: true,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Session,
    Task,
    Domain,
    Day,
}
impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Task => "task",
            Self::Domain => "domain",
            Self::Day => "day",
        }
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Balance {
    pub limit: Option<u64>,
    pub used: u64,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FourScopes {
    pub session: Balance,
    pub task: Balance,
    pub domain: Balance,
    pub day: Balance,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Check {
    pub proceed: bool,
    pub binding_scope: Option<Scope>,
    pub headroom: Option<i128>,
}
/// Used totals are persisted canonical-safe micro-USD. Unspecified limits skip
/// their scope; equality reaches the cap. Negative remaining headroom is retained.
pub fn check(scopes: &FourScopes) -> Result<Check, Error> {
    let mut result = Check {
        proceed: true,
        binding_scope: None,
        headroom: None,
    };
    for (scope, balance) in [
        (Scope::Session, scopes.session),
        (Scope::Task, scopes.task),
        (Scope::Domain, scopes.domain),
        (Scope::Day, scopes.day),
    ] {
        if balance.used > MAX_SAFE_INTEGER as u64 {
            return Err(Error::BudgetOverflow);
        }
        let Some(limit) = balance.limit else {
            continue;
        };
        let headroom = i128::from(limit) - i128::from(balance.used);
        if result.headroom.is_none_or(|previous| headroom < previous) {
            result.headroom = Some(headroom);
            result.binding_scope = Some(scope);
        }
        result.proceed &= balance.used < limit;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rounds_each_kind_and_rejects_unsafe_totals_without_overflow() {
        let tokens = Tokens {
            input: 1,
            output: 1,
            cache_read: 1,
            cache_write: 1,
        };
        let prices = Prices {
            input: 1,
            output: 1,
            cache_read: 1,
            cache_write: 1,
        };
        assert_eq!(cost(&tokens, &prices), Ok(4));
        assert_eq!(
            cost(
                &Tokens {
                    input: 1_000_000,
                    ..Default::default()
                },
                &Prices {
                    input: 123,
                    ..Default::default()
                }
            ),
            Ok(123)
        );
        assert_eq!(
            cost(
                &Tokens {
                    input: MAX_SAFE_INTEGER as u64,
                    ..Default::default()
                },
                &Prices {
                    input: 1_000_000,
                    ..Default::default()
                }
            ),
            Ok(MAX_SAFE_INTEGER as u64)
        );
        assert_eq!(
            cost(
                &Tokens {
                    input: MAX_SAFE_INTEGER as u64 + 1,
                    ..Default::default()
                },
                &Prices {
                    input: 1_000_000,
                    ..Default::default()
                }
            ),
            Err(Error::BudgetOverflow)
        );
        assert_eq!(
            cost(
                &Tokens {
                    input: u64::MAX,
                    ..Default::default()
                },
                &Prices {
                    input: u64::MAX,
                    ..Default::default()
                }
            ),
            Err(Error::BudgetOverflow)
        );
        assert_eq!(usd_micro(&"0.000001".parse().unwrap()), Ok(1));
        assert!(usd_micro(&"999999999999999999999999".parse().unwrap()).is_err());
    }
    #[test]
    fn missing_usage_and_missing_model_remain_explicit_estimates() {
        let estimate = usage(None, 6001, Some(32)).unwrap();
        assert!(estimate.estimated);
        assert_eq!(
            estimate.tokens,
            Tokens {
                input: 3001,
                output: 16_384,
                cache_read: 0,
                cache_write: 0
            }
        );
        assert_eq!(
            usage(None, u64::MAX, None).unwrap().tokens.input,
            u64::MAX / 2 + 1
        );
        let measured = Tokens::default();
        assert!(!usage(Some(measured), 100, None).unwrap().estimated);
        let table = BTreeMap::from([
            (
                "a".into(),
                ModelPrice {
                    prices: Prices {
                        input: 10,
                        output: 1,
                        cache_read: 4,
                        cache_write: 0,
                    },
                    max_output_tokens: None,
                },
            ),
            (
                "b".into(),
                ModelPrice {
                    prices: Prices {
                        input: 2,
                        output: 8,
                        cache_read: 0,
                        cache_write: 3,
                    },
                    max_output_tokens: Some(20_000),
                },
            ),
        ]);
        let selected = select_prices(&table, "missing").unwrap();
        assert!(selected.estimated);
        assert_eq!(
            selected.prices,
            Prices {
                input: 10,
                output: 8,
                cache_read: 4,
                cache_write: 3
            }
        );
        assert_eq!(selected.max_output_tokens, Some(20_000));
        assert!(!select_prices(&table, "a").unwrap().estimated);
        assert!(select_prices(&BTreeMap::new(), "x").is_err());
    }
    #[test]
    fn all_scopes_smallest_signed_headroom_ties_and_zero() {
        assert_eq!(
            check(&FourScopes::default()).unwrap(),
            Check {
                proceed: true,
                binding_scope: None,
                headroom: None
            }
        );
        let mut scopes = FourScopes {
            session: Balance {
                limit: Some(10),
                used: 5,
            },
            task: Balance {
                limit: Some(8),
                used: 3,
            },
            domain: Balance {
                limit: Some(9),
                used: 4,
            },
            day: Balance {
                limit: Some(6),
                used: 1,
            },
        };
        assert_eq!(check(&scopes).unwrap().binding_scope, Some(Scope::Session));
        scopes.session.limit = None;
        assert_eq!(check(&scopes).unwrap().binding_scope, Some(Scope::Task));
        scopes.domain = Balance {
            limit: Some(2),
            used: 9,
        };
        let result = check(&scopes).unwrap();
        assert!(!result.proceed);
        assert_eq!(result.binding_scope, Some(Scope::Domain));
        assert_eq!(result.headroom, Some(-7));
        scopes = FourScopes::default();
        scopes.day.limit = Some(0);
        assert!(!check(&scopes).unwrap().proceed);
        scopes.day = Balance {
            limit: Some(u64::MAX),
            used: 0,
        };
        assert_eq!(check(&scopes).unwrap().headroom, Some(i128::from(u64::MAX)));
    }
}
