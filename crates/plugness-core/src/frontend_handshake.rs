//! IF-FEP-09/10/11/17 negotiation. Process launch and lock identity are separate.
use serde_json::{Value, json};
use std::collections::BTreeSet;

const OPTIONAL_METHODS: &[&str] = &[
    "schema",
    "fmt",
    "migrate",
    "init",
    "explain",
    "packs.list",
    "packs.show",
    "packs.eject",
    "export",
    "query",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Protocol(&'static str),
    VersionMismatch,
    UnsupportedMethod,
}

#[derive(Debug)]
pub struct Negotiated {
    name: String,
    version: String,
    capabilities: BTreeSet<String>,
}

pub fn params(core_version: &str) -> Result<Value, Error> {
    core_version
        .parse::<plugness_ir::version::Version>()
        .map_err(|_| Error::Protocol("invalid core version"))?;
    Ok(
        json!({"protocol":plugness_types::FRONTEND_PROTOCOL,"irVersions":[plugness_types::IR_VERSION],"core":{"name":"plugness","version":core_version}}),
    )
}

impl Negotiated {
    pub fn from_result(expected_name: &str, result: &Value) -> Result<Self, Error> {
        let object = result
            .as_object()
            .ok_or(Error::Protocol("handshake result must be an object"))?;
        let string = |key| {
            object
                .get(key)
                .and_then(Value::as_str)
                .ok_or(Error::Protocol("missing handshake string"))
        };
        let name = string("name")?;
        if name != expected_name {
            return Err(Error::Protocol("frontend name differs from executable"));
        }
        let version = string("version")?;
        version
            .parse::<plugness_ir::version::Version>()
            .map_err(|_| Error::Protocol("invalid frontend version"))?;
        let protocol = object
            .get("protocol")
            .and_then(Value::as_u64)
            .ok_or(Error::Protocol("handshake protocol must be an integer"))?;
        let produced = string("irVersion")?;
        let versions = strings(object.get("irVersions"))?;
        if !versions.contains(produced) {
            return Err(Error::Protocol("produced IR is absent from irVersions"));
        }
        if protocol != u64::from(plugness_types::FRONTEND_PROTOCOL)
            || produced != plugness_types::IR_VERSION
        {
            return Err(Error::VersionMismatch);
        }
        let capabilities = strings(object.get("capabilities"))?;
        if capabilities
            .iter()
            .any(|method| !OPTIONAL_METHODS.contains(&method.as_str()))
        {
            return Err(Error::Protocol("unknown optional capability"));
        }
        Ok(Self {
            name: name.into(),
            version: version.into(),
            capabilities,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn version(&self) -> &str {
        &self.version
    }
    /// Called before sending; an absent optional capability must never reach
    /// the wire. A negotiated process must not be handshaken a second time.
    pub fn require_method(&self, method: &str) -> Result<(), Error> {
        if matches!(method, "detect" | "compile") || self.capabilities.contains(method) {
            Ok(())
        } else {
            Err(Error::UnsupportedMethod)
        }
    }
}

fn strings(value: Option<&Value>) -> Result<BTreeSet<String>, Error> {
    value
        .and_then(Value::as_array)
        .ok_or(Error::Protocol("handshake list missing"))?
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or(Error::Protocol("handshake list member must be a string"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn response() -> Value {
        json!({"name":"yaml","version":"0.1.0+build","protocol":1,"irVersion":plugness_types::IR_VERSION,"irVersions":[plugness_types::IR_VERSION],"capabilities":["fmt","schema"]})
    }

    #[test]
    fn negotiation_preserves_identity_and_gates_optional_calls() {
        let negotiated = Negotiated::from_result("yaml", &response()).unwrap();
        assert_eq!(negotiated.name(), "yaml");
        assert_eq!(negotiated.version(), "0.1.0+build");
        for method in ["detect", "compile", "fmt", "schema"] {
            assert!(negotiated.require_method(method).is_ok());
        }
        for method in ["query", "handshake", "unknown"] {
            assert_eq!(
                negotiated.require_method(method),
                Err(Error::UnsupportedMethod)
            );
        }
        assert_eq!(params("0.1.0").unwrap()["protocol"], 1);
        assert!(params("bad").is_err());
    }

    #[test]
    fn malformed_and_incompatible_handshakes_are_rejected() {
        for key in [
            "name",
            "version",
            "protocol",
            "irVersion",
            "irVersions",
            "capabilities",
        ] {
            let mut value = response();
            value.as_object_mut().unwrap().remove(key);
            assert!(Negotiated::from_result("yaml", &value).is_err(), "{key}");
        }
        for (key, replacement) in [
            ("name", json!("onto")),
            ("version", json!("bad")),
            ("protocol", json!("1")),
            ("irVersions", json!([])),
            ("capabilities", json!(["compile"])),
            ("capabilities", json!([1])),
        ] {
            let mut value = response();
            value[key] = replacement;
            assert!(matches!(
                Negotiated::from_result("yaml", &value),
                Err(Error::Protocol(_))
            ));
        }
        let mut value = response();
        value["protocol"] = json!(2);
        assert!(matches!(
            Negotiated::from_result("yaml", &value),
            Err(Error::VersionMismatch)
        ));
        value = response();
        value["irVersion"] = json!("future");
        value["irVersions"] = json!(["future"]);
        assert!(matches!(
            Negotiated::from_result("yaml", &value),
            Err(Error::VersionMismatch)
        ));
    }
}
