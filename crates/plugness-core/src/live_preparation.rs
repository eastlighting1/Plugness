//! Prepare captured Live data for consumers; does not certify snapshot/session
//! identity or authorize writes, approval expansion, or host execution.
use crate::live_inspection::{Error, Inspection};
use plugness_ir::{
    live_binding::Catalog,
    live_control::{Controls, EffectiveControls},
    live_merge::Outcome,
    live_policy,
    policy_set::PolicySet,
};
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Context<'a> {
    pub catalog: &'a Catalog,
    pub project: &'a Value,
    pub blueprint: &'a Value,
    pub policies: &'a [Value],
    pub start_controls: &'a Controls,
}
pub struct Prepared {
    pub revision: u64,
    pub controls: EffectiveControls,
    /// Must be evaluated alongside the original start PolicySet.
    pub policy: PolicySet,
    /// Only changed resource keys; approval_pending never authorizes expansion.
    pub values: BTreeMap<String, Outcome>,
    pub(crate) approved_keys: std::collections::BTreeSet<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    ReadFailed,
    Corrupt(&'static str),
    RecoveryRequired,
}
/// One bounded capture and one preparation per call; no previous-view fallback.
pub fn read(
    root: &std::path::Path,
    domain: &plugness_types::DomainId,
    session: &plugness_types::Name,
    context: &Context<'_>,
) -> Result<Prepared, ReadError> {
    let captured =
        crate::live_capture::capture(root, domain, session).map_err(|error| match error {
            crate::live_capture::Error::ReadFailed => ReadError::ReadFailed,
            crate::live_capture::Error::UnsafePath => ReadError::Corrupt("unsafe_live_path"),
            crate::live_capture::Error::TooLarge => ReadError::Corrupt("live_size_limit"),
        })?;
    let classify = |error| match error {
        Error::Corrupt(reason) => ReadError::Corrupt(reason),
        Error::RecoveryRequired => ReadError::RecoveryRequired,
    };
    let inspection =
        crate::live_inspection::inspect(&captured, domain, session).map_err(classify)?;
    prepare_authenticated(root, domain, session, context, &inspection)
}
pub(crate) fn prepare_authenticated(
    root: &std::path::Path,
    domain: &plugness_types::DomainId,
    session: &plugness_types::Name,
    context: &Context<'_>,
    inspection: &Inspection,
) -> Result<Prepared, ReadError> {
    let mut prepared = prepare(inspection, context).map_err(|e| match e {
        Error::Corrupt(reason) => ReadError::Corrupt(reason),
        Error::RecoveryRequired => ReadError::RecoveryRequired,
    })?;
    let has_approvals = inspection
        .domain
        .as_ref()
        .into_iter()
        .chain(inspection.session.as_ref())
        .any(|d| !d.approvals.is_empty());
    if has_approvals {
        let record = crate::session_record::read(root, domain, session)
            .map_err(|_| ReadError::Corrupt("approval_session_missing"))?;
        let snapshot = record["snapshot_id"]
            .as_str()
            .ok_or(ReadError::Corrupt("approval_snapshot_missing"))?;
        let mut store = crate::sqlite_store::Store::open_readonly(root, domain, Default::default())
            .map_err(|_| ReadError::ReadFailed)?;
        let mut selected = BTreeMap::new();
        for document in inspection
            .domain
            .as_ref()
            .into_iter()
            .chain(inspection.session.as_ref())
        {
            for (key, value) in &document.values {
                selected.insert(key.clone(), (document, value));
            }
        }
        for (key, (document, value)) in selected {
            let Some(id) = document.approvals.get(&key) else {
                continue;
            };
            let subject = crate::live_runtime::subject(
                domain,
                snapshot,
                document.scope.session.as_deref(),
                &key,
                value,
            );
            let id = id
                .parse()
                .map_err(|_| ReadError::Corrupt("invalid_live_approval"))?;
            store
                .verify_live_change(domain, &id, &subject)
                .map_err(|_| ReadError::Corrupt("invalid_live_approval"))?;
            if key == "control.class" {
                let name = value["name"]
                    .as_str()
                    .ok_or(ReadError::Corrupt("invalid_live_class"))?;
                let key = format!(
                    "Blueprint/{}:spec.class",
                    record["blueprint"]
                        .as_str()
                        .ok_or(ReadError::Corrupt("invalid_live_class"))?
                );
                prepared.values.insert(
                    key.clone(),
                    Outcome {
                        value: Value::String(name.into()),
                        approval_pending: false,
                    },
                );
                prepared.approved_keys.insert(key);
                prepared.controls.class_pending = false;
            } else if let Some(outcome) = prepared.values.get_mut(&key) {
                outcome.value = value.clone();
                outcome.approval_pending = false;
                prepared.approved_keys.insert(key);
            }
        }
    }
    Ok(prepared)
}
pub fn prepare(inspection: &Inspection, context: &Context<'_>) -> Result<Prepared, Error> {
    let empty = BTreeMap::new();
    let domain = inspection.domain.as_ref().map_or(&empty, |doc| &doc.values);
    let session = inspection
        .session
        .as_ref()
        .map_or(&empty, |doc| &doc.values);
    let resource_values = |values: &BTreeMap<String, Value>| {
        values
            .iter()
            .filter(|(key, _)| !key.starts_with("control."))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    let domain = resource_values(domain);
    let session = resource_values(session);
    // Validate every resource override, including unselected and shadowed keys.
    context.catalog.bind(&domain).map_err(Error::Corrupt)?;
    context.catalog.bind(&session).map_err(Error::Corrupt)?;
    let controls = inspection.controls(context.start_controls)?;
    let policy = live_policy::compile(
        context.project,
        context.blueprint,
        context.policies,
        &domain,
        &session,
    )
    .map_err(Error::Corrupt)?;
    let without_policy = |values: BTreeMap<String, Value>| {
        values
            .into_iter()
            .filter(|(key, _)| !key.starts_with("Policy/"))
            .collect()
    };
    let values = context
        .catalog
        .effective_values(&without_policy(domain), &without_policy(session))
        .map_err(Error::Corrupt)?;
    Ok(Prepared {
        revision: inspection.revision,
        controls,
        policy,
        values,
        approved_keys: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{live_capture::Capture, live_inspection};
    use plugness_ir::{canonical, decision::Level, live_binding::Resource};
    use serde_json::json;

    fn inspection(domain: Value, session: Value) -> Inspection {
        let mut documents = Vec::new();
        let mut history = Vec::new();
        for (revision, scope_session, values) in [(1, None, domain), (2, Some("session1"), session)]
        {
            let scope = json!({"domain":"default", "session":scope_session});
            let digest = canonical::hash(&values).unwrap();
            let row = json!({"rev":revision,"time":42,"scope":scope,"actor":"operator","op":"set","keys":{},"approval_id":null,"file_sha256":digest});
            history.extend(canonical::to_vec(&row).unwrap());
            history.push(b'\n');
            let document = json!({"plugness_live":1,"scope":scope,"revision":revision,"sha256":digest,"updated":42,"values":values,"approvals":{}});
            documents.push(canonical::to_vec(&document).unwrap());
        }
        let capture = Capture {
            domain: Some(documents.remove(0)),
            session: Some(documents.remove(0)),
            history: Some(history),
        };
        live_inspection::inspect(
            &capture,
            &"default".parse().unwrap(),
            &"session1".parse().unwrap(),
        )
        .unwrap()
    }

    fn rules(decision: &str) -> Value {
        json!([{"id":"read", "tool":"Read", "decide":decision}])
    }

    #[test]
    fn prepared_policy_and_scalar_values_select_session_over_domain() {
        let policies = vec![json!({"kind":"Policy","name":"main","spec":{"rules":rules("allow")}})];
        let egress = json!({"allow":[],"max_response_bytes":1024});
        let catalog = Catalog::compile(&[
            Resource {
                kind: "Policy",
                name: "main",
                spec: &policies[0]["spec"],
            },
            Resource {
                kind: "Egress",
                name: "web",
                spec: &egress,
            },
        ])
        .unwrap();
        let project = json!({});
        let blueprint = json!({"policy":["main"]});
        let controls = Controls::default();
        let context = Context {
            catalog: &catalog,
            project: &project,
            blueprint: &blueprint,
            policies: &policies,
            start_controls: &controls,
        };
        let domain = json!({"Policy/main:spec.rules":rules("deny"),"Egress/web:spec.max_response_bytes":100,"control.stop":true});
        let inspected = inspection(domain.clone(), json!({}));
        let prepared = prepare(&inspected, &context).unwrap();
        let start = PolicySet::compile(&project, &blueprint, &policies).unwrap();
        assert_eq!(
            start
                .select("Read", &json!({}), None, None)
                .unwrap()
                .matched
                .unwrap()
                .decision,
            Level::Allow
        );
        assert_eq!(
            prepared
                .policy
                .select("Read", &json!({}), None, None)
                .unwrap()
                .matched
                .unwrap()
                .decision,
            Level::Deny
        );
        assert!(prepared.controls.stop);
        assert_eq!(prepared.revision, 2);
        assert_eq!(
            prepared.values["Egress/web:spec.max_response_bytes"].value,
            json!(100)
        );
        assert!(!prepared.values.contains_key("Policy/main:spec.rules"));

        let inspected = inspection(
            domain,
            json!({"Policy/main:spec.rules":rules("ask"),"Egress/web:spec.max_response_bytes":500,"control.stop":false}),
        );
        let prepared = prepare(&inspected, &context).unwrap();
        assert_eq!(
            prepared
                .policy
                .select("Read", &json!({}), None, None)
                .unwrap()
                .matched
                .unwrap()
                .decision,
            Level::Ask
        );
        assert_eq!(
            prepared.values["Egress/web:spec.max_response_bytes"].value,
            json!(500)
        );
        assert!(prepared.controls.stop);
    }

    #[test]
    fn shadowed_invalid_domain_and_unknown_resource_never_prepare() {
        let egress = json!({"allow":[],"max_response_bytes":1024});
        let catalog = Catalog::compile(&[Resource {
            kind: "Egress",
            name: "web",
            spec: &egress,
        }])
        .unwrap();
        let project = json!({});
        let blueprint = json!({});
        let controls = Controls::default();
        let context = Context {
            catalog: &catalog,
            project: &project,
            blueprint: &blueprint,
            policies: &[],
            start_controls: &controls,
        };
        let inspected = inspection(
            json!({"Egress/web:spec.max_response_bytes":"wrong"}),
            json!({"Egress/web:spec.max_response_bytes":500}),
        );
        assert!(matches!(
            prepare(&inspected, &context),
            Err(Error::Corrupt("schema_invalid"))
        ));
        let inspected = inspection(json!({"Egress/missing:spec.allow":[]}), json!({}));
        assert!(matches!(
            prepare(&inspected, &context),
            Err(Error::Corrupt("unknown_resource"))
        ));
    }

    #[test]
    fn budget_expansion_stays_pending_at_start_cap() {
        let budget = json!({"limits":{"session_usd":"5"},"pricing":{"version":"v1","models":{"model":{"input_per_mtok":"1","output_per_mtok":"2"}}}});
        let catalog = Catalog::compile(&[Resource {
            kind: "Budget",
            name: "main",
            spec: &budget,
        }])
        .unwrap();
        let project = json!({});
        let blueprint = json!({});
        let controls = Controls::default();
        let context = Context {
            catalog: &catalog,
            project: &project,
            blueprint: &blueprint,
            policies: &[],
            start_controls: &controls,
        };
        let inspected = inspection(
            json!({"Budget/main:spec.limits.session_usd":"10"}),
            json!({}),
        );
        let prepared = prepare(&inspected, &context).unwrap();
        let outcome = &prepared.values["Budget/main:spec.limits.session_usd"];
        assert!(outcome.approval_pending);
        assert_eq!(outcome.value, json!("5"));
        let tightened = inspection(
            json!({"Budget/main:spec.limits.session_usd":"4.000001"}),
            json!({}),
        );
        let prepared = prepare(&tightened, &context).unwrap();
        let outcome = &prepared.values["Budget/main:spec.limits.session_usd"];
        assert!(!outcome.approval_pending);
        assert_eq!(outcome.value, json!("4.000001"));
        let whole = inspection(
            json!({"Budget/main:spec.limits":{"session_usd":"3"}}),
            json!({}),
        );
        let prepared = prepare(&whole, &context).unwrap();
        assert_eq!(
            prepared.values["Budget/main:spec.limits"].value,
            json!({"session_usd":"3"})
        );
    }
}
