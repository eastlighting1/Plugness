//! IR-40/41/56 pure hash projection. This is not a session-start receipt.
//! The caller must obtain real observations and validated/resolved Brief values
//! at the required start steps; this module neither reads nor authenticates them.
use crate::canonical::{self, CanonicalError};
use plugness_types::{Level, Name, Sha256};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub struct Host<'a> {
    pub name: &'a str,
    pub binary_version: &'a str,
}
pub struct Os<'a> {
    pub name: &'a str,
    pub arch: &'a str,
}
pub struct Workcell<'a> {
    pub mode: &'a str,
    pub base_commit: &'a str,
}
pub struct Frontend<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub binary_sha256: &'a Sha256,
}
pub enum LaunchedBy {
    Plugness,
    Host,
}

/// The exact 21 fields of Annex B 4.7; no dynamic extra fields, timestamps,
/// process IDs or session IDs can be inserted into the top-level projection.
/// None omits a field; Some(empty map) commits the explicitly observed empty map.
/// This is the 4.7 wire-type projection, not validation of upstream semantics:
/// e.g. integer revisions must already satisfy the relevant Live/Knowledge
/// contract, and string IDs must already be genuine computed IDs. The 4.7 table
/// gives integer/string types without a separate revision range/ID grammar.
/// Canonical JSON's safe-integer and string restrictions are still enforced.
#[derive(Default)]
pub struct Input<'a> {
    pub plugness_version: Option<&'a str>,
    pub driver_version: Option<&'a str>,
    pub host: Option<Host<'a>>,
    pub blueprint_hash: Option<&'a str>,
    pub snapshot_id: Option<&'a str>,
    pub extension_code_hashes: Option<&'a BTreeMap<String, Sha256>>,
    pub connector_code_hashes: Option<&'a BTreeMap<String, Sha256>>,
    pub live_revision_at_start: Option<i64>,
    pub os: Option<Os<'a>>,
    pub schema_version: Option<&'a str>,
    pub resolver_version: Option<&'a str>,
    pub price_table_version: Option<&'a str>,
    pub scanner_version: Option<&'a str>,
    pub workcell: Option<Workcell<'a>>,
    pub brief_hash: Option<&'a str>,
    pub knowledge_index_version: Option<i64>,
    pub launched_by: Option<LaunchedBy>,
    pub capability_manifest_version: Option<&'a str>,
    pub measured_levels: Option<&'a BTreeMap<String, Level>>,
    pub frontend: Option<Frontend<'a>>,
    pub golden_id: Option<&'a str>,
}

fn code_hashes(values: &BTreeMap<String, Sha256>) -> Result<Value, CanonicalError> {
    let mut map = Map::new();
    for (name, hash) in values {
        name.parse::<Name>()
            .map_err(|_| CanonicalError("code hash map key must be a Name"))?;
        map.insert(name.clone(), json!(hash.as_str()));
    }
    Ok(Value::Object(map))
}

impl Input<'_> {
    pub fn projection(&self) -> Result<Value, CanonicalError> {
        let mut result = Map::new();
        for (key, value) in [
            ("plugness_version", self.plugness_version),
            ("driver_version", self.driver_version),
            ("blueprint_hash", self.blueprint_hash),
            ("snapshot_id", self.snapshot_id),
            ("schema_version", self.schema_version),
            ("resolver_version", self.resolver_version),
            ("price_table_version", self.price_table_version),
            ("scanner_version", self.scanner_version),
            ("brief_hash", self.brief_hash),
            (
                "capability_manifest_version",
                self.capability_manifest_version,
            ),
            ("golden_id", self.golden_id),
        ] {
            if let Some(value) = value {
                result.insert(key.into(), json!(value));
            }
        }
        for (key, value) in [
            ("extension_code_hashes", self.extension_code_hashes),
            ("connector_code_hashes", self.connector_code_hashes),
        ] {
            if let Some(value) = value {
                result.insert(key.into(), code_hashes(value)?);
            }
        }
        for (key, value) in [
            ("live_revision_at_start", self.live_revision_at_start),
            ("knowledge_index_version", self.knowledge_index_version),
        ] {
            if let Some(value) = value {
                result.insert(key.into(), json!(value));
            }
        }
        if let Some(value) = &self.host {
            result.insert(
                "host".into(),
                json!({"name":value.name,"binary_version":value.binary_version}),
            );
        }
        if let Some(value) = &self.os {
            result.insert("os".into(), json!({"name":value.name,"arch":value.arch}));
        }
        if let Some(value) = &self.workcell {
            result.insert(
                "workcell".into(),
                json!({"mode":value.mode,"base_commit":value.base_commit}),
            );
        }
        if let Some(value) = &self.frontend {
            result.insert("frontend".into(), json!({"name":value.name,"version":value.version,"binary_sha256":value.binary_sha256.as_str()}));
        }
        if let Some(value) = &self.launched_by {
            result.insert(
                "launched_by".into(),
                json!(match value {
                    LaunchedBy::Plugness => "plugness",
                    LaunchedBy::Host => "host",
                }),
            );
        }
        if let Some(values) = self.measured_levels {
            result.insert(
                "measured_levels".into(),
                Value::Object(
                    values
                        .iter()
                        .map(|(key, value)| {
                            (
                                key.clone(),
                                json!(match value {
                                    Level::L0 => "L0",
                                    Level::L1 => "L1",
                                    Level::L2 => "L2",
                                    Level::L3 => "L3",
                                }),
                            )
                        })
                        .collect(),
                ),
            );
        }
        let result = Value::Object(result);
        // Ensure projection callers receive only canonical-profile-compatible data.
        canonical::to_vec(&result)?;
        Ok(result)
    }

    pub fn hash(&self) -> Result<String, CanonicalError> {
        prefixed_hash(&self.projection()?)
    }
}

fn prefixed_hash(value: &Value) -> Result<String, CanonicalError> {
    Ok(format!(
        "{}{}",
        plugness_types::parameters::defaults::HASH_PREFIX,
        canonical::hash(value)?
    ))
}

/// IR-56 two-level commitment. `template_spec` must be the normalized template
/// spec and `resolved_values` the values accepted at start step 1, including the
/// resolved base_commit. Hashing alone cannot establish those preconditions.
/// No Brief instance is represented by leaving Input::brief_hash as None.
pub fn brief_hash(
    template_name: &Name,
    template_spec: &Map<String, Value>,
    resolved_values: &Map<String, Value>,
) -> Result<String, CanonicalError> {
    let template_hash =
        prefixed_hash(&json!({"kind":"Brief","name":template_name.as_str(),"spec":template_spec}))?;
    prefixed_hash(&json!({"template_hash":template_hash,"values":resolved_values}))
}
