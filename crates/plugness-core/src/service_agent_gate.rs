//! Pre-execution Policy/Live/Extension audit for authenticated core RPCs.
//! The caller has already authenticated the live attempt and closed schema.
use crate::{
    decision_runtime::{Call, RecordedOutcome},
    pinned_decision::{HostEnvironment, Identity, Pinned},
    sqlite_store::Store,
    trail_store::PayloadStorage,
};
use plugness_ir::{
    decision::{ExtensionRound, Level},
    tool_exposure::Role,
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::path::Path;

#[allow(clippy::too_many_arguments)]
pub(crate) fn check(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    record: &Value,
    role: Role,
    tool: &str,
    params: &Value,
    clock: i64,
) -> Result<(), &'static str> {
    if crate::manifest_document::core_tool_metadata(tool).is_none() && !tool.contains("__") {
        return Err("not_in_port");
    }
    let text = |key: &str| record[key].as_str().ok_or("session_invalid");
    let session = text("session_id")?;
    let task = text("task_id")?;
    let host = text("host")?;
    let digest = text("snapshot_id")?
        .parse()
        .map_err(|_| "snapshot_invalid")?;
    let pinned = Pinned::load(
        root,
        &digest,
        text("blueprint")?,
        Identity {
            session: session.parse().map_err(|_| "session_invalid")?,
            domain: domain.clone(),
            role,
            task: Some(task.into()),
        },
    )
    .map_err(|_| "snapshot_invalid")?;
    let workcell = Path::new(
        record["workcell"]["path"]
            .as_str()
            .ok_or("session_invalid")?,
    );
    let admitted = if crate::manifest_document::core_tool_metadata(tool).is_some() {
        pinned.service_projection(host, workcell)?
    } else {
        pinned.connector_projection(host, workcell, tool)?
    };
    let context = crate::decision_record::Context {
        domain: domain.clone(),
        session: session.into(),
        task: Some(task.into()),
        attempt: Some(text("attempt_id")?.into()),
        role: match role {
            Role::Main => "main",
            Role::Sub => "sub",
        }
        .into(),
        host: host.into(),
        phase: if tool == "plugness_delegate" {
            "delegate"
        } else {
            "pre_tool"
        }
        .into(),
        tool: tool.into(),
        tool_input: params.clone(),
        snapshot_id: digest,
        extension_results: json!([]),
    };
    // Core operations make no direct network or arbitrary subprocess calls.
    // Individual handlers still enforce subtree/epoch/assignment authority.
    let call = Call {
        context: &context,
        target: params["blueprint"].as_str().or(params["to"].as_str()),
        chain: &[],
        runtime: crate::fence_host_inputs::Runtime {
            network: plugness_ir::tool_fence::Network::None,
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        },
        extensions: &[],
        round: ExtensionRound::First,
        clock,
    };
    match admitted.record(
        store,
        &HostEnvironment {
            cwd: workcell,
            shield_flag: false,
        },
        &call,
        &[],
        PayloadStorage::HashOnly,
    )? {
        crate::decision_entry::Recorded::Decision(RecordedOutcome::Final(result))
            if result.seq.is_some() && result.decision.decision == Level::Allow =>
        {
            Ok(())
        }
        crate::decision_entry::Recorded::Decision(RecordedOutcome::Final(result)) => {
            Err(if result.decision.decision == Level::Ask {
                "approval_required"
            } else {
                "policy_denied"
            })
        }
        _ => Err("decision_unavailable"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_core_rpc_gate_records_allow_deny_and_current_stop() {
        for decision in ["allow", "deny"] {
            let mut entropy = [0u8; 16];
            getrandom::fill(&mut entropy).unwrap();
            let root = std::env::temp_dir().join(format!(
                "plugness-service-policy-{}",
                plugness_ir::canonical::sha256_hex(&entropy)
            ));
            std::fs::create_dir(&root).unwrap();
            struct Clean(std::path::PathBuf);
            impl Drop for Clean {
                fn drop(&mut self) {
                    let _ = std::fs::remove_dir_all(&self.0);
                }
            }
            let _clean = Clean(root.clone());
            let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":[],"domains":["default"],"policy":["base"],"shield":[]}},{"kind":"Policy","name":"base","spec":{"rules":[{"id":"status","tool":"plugness_status","decide":decision}]}}]});
            let mut ir = ir;
            ir["resources"][1]["spec"]["tools"] = json!(["docs__read"]);
            ir["resources"][2]["spec"]["rules"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id":"connector","tool":"docs__read","decide":decision}));
            ir["resources"].as_array_mut().unwrap().push(json!({"kind":"Connector","name":"docs","spec":{"type":"file","root":"docs","tools":[{"name":"read","description":"Read declared file","input":{"type":"object","properties":{}},"returns":["content"],"op":"read","path":"readme.txt"}]}}));
            let ir =
                plugness_ir::document::normalize_direct_ir(&ir, &"fixture.json".parse().unwrap())
                    .unwrap();
            let artifacts = crate::snapshot_publication::Artifacts::from_candidate(
                plugness_ir::snapshot::candidate(&ir.value).unwrap(),
                &Default::default(),
            )
            .unwrap();
            crate::snapshot_publication::publish(&root, &artifacts).unwrap();
            let domain = "default".parse().unwrap();
            let mut store = Store::open(&root, &domain, Default::default()).unwrap();
            store
                .create_session_task(&domain, "task", &"main".parse().unwrap(), 0)
                .unwrap();
            let record = json!({"session_id":"session","task_id":"task","attempt_id":"attempt","snapshot_id":artifacts.digest().as_str(),"blueprint":"main","host":"codex","workcell":{"path":root}});
            let result = check(
                &root,
                &mut store,
                &domain,
                &record,
                Role::Main,
                "plugness_status",
                &json!({}),
                1,
            );
            assert_eq!(result.is_ok(), decision == "allow", "{result:?}");
            let rows = store
                .query_trail(
                    &domain,
                    &crate::trail_store::Query {
                        kind: Some("decision".into()),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(rows.records.len(), 1);
            assert!(rows.records[0]["payload"].is_null());
            assert!(rows.records[0]["payload_digest"].as_str().is_some());
            let connector_result = check(
                &root,
                &mut store,
                &domain,
                &record,
                Role::Main,
                "docs__read",
                &json!({}),
                2,
            );
            assert_eq!(
                connector_result.is_ok(),
                decision == "allow",
                "{connector_result:?}"
            );
            assert_eq!(
                check(
                    &root,
                    &mut store,
                    &domain,
                    &record,
                    Role::Main,
                    "docs__undeclared",
                    &json!({}),
                    2
                ),
                Err("not_in_port")
            );
            assert_eq!(
                check(
                    &root,
                    &mut store,
                    &domain,
                    &record,
                    Role::Main,
                    "Read",
                    &json!({}),
                    2
                ),
                Err("not_in_port")
            );
            let mut live = crate::backend_live::Files::open(&root).unwrap();
            let values = json!({"control.stop":true});
            let params = json!({"domain":"default","scope":"domain","id":"default","expected_revision":0,"values":values,"history_entry":{"rev":1,"time":2,"scope":{"domain":"default","session":null},"actor":"operator","op":"set","keys":{"control.stop":{"before":null,"after":true}},"approval_id":null,"file_sha256":plugness_ir::canonical::hash(&values).unwrap()}});
            crate::backend::dispatch(&mut live, "LiveStore.write", &params).unwrap();
            assert_eq!(
                check(
                    &root,
                    &mut store,
                    &domain,
                    &record,
                    Role::Main,
                    "plugness_status",
                    &json!({}),
                    3
                ),
                Err("policy_denied")
            );
            let rows = store
                .query_trail(
                    &domain,
                    &crate::trail_store::Query {
                        kind: Some("decision".into()),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(rows.records.last().unwrap()["live_revision"], 1);
        }
    }
}
