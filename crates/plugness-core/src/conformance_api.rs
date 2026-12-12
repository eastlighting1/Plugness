//! JSON marshalling for pure production operations in Annex F conformance sets.
//! No alternate decision/hash/arithmetic engine: every branch calls production code.
use crate::service_api::{protocol, strict, text};
use plugness_ir::ipc_wire::RpcError;
use serde_json::{Value, json};

fn unsigned(p: &Value, key: &str) -> Result<u64, RpcError> {
    p[key]
        .as_u64()
        .ok_or_else(|| protocol(-32602, "invalid_params"))
}

fn fingerprint_hash(p:&Value)->Result<Value,RpcError>{
    use plugness_ir::fingerprint::{Input,Host,Os,Workcell,Frontend,LaunchedBy};
    use std::collections::BTreeMap;
    strict(p,&["input"],&["input"])?;let v=&p["input"];
    strict(v,&["plugness_version","driver_version","host","blueprint_hash","snapshot_id","extension_code_hashes","connector_code_hashes","live_revision_at_start","os","schema_version","resolver_version","price_table_version","scanner_version","workcell","brief_hash","knowledge_index_version","launched_by","capability_manifest_version","measured_levels","frontend","golden_id","time","pid","session_id"],&[])?;
    let string=|key:&str|->Result<Option<&str>,RpcError>{if v[key].is_null(){Ok(None)}else{v[key].as_str().map(Some).ok_or_else(||protocol(-32602,"invalid_params"))}};
    let integer=|key:&str|->Result<Option<i64>,RpcError>{if v[key].is_null(){Ok(None)}else{v[key].as_i64().map(Some).ok_or_else(||protocol(-32602,"invalid_params"))}};
    let hashes=|key:&str|->Result<Option<BTreeMap<String,plugness_types::Sha256>>,RpcError>{if v[key].is_null(){return Ok(None);}v[key].as_object().ok_or_else(||protocol(-32602,"invalid_params"))?.iter().map(|(k,v)|Ok((k.clone(),v.as_str().ok_or_else(||protocol(-32602,"invalid_params"))?.parse().map_err(|_|protocol(-32602,"invalid_params"))?))).collect::<Result<BTreeMap<_,_>,_>>().map(Some)};
    let extensions=hashes("extension_code_hashes")?;let connectors=hashes("connector_code_hashes")?;
    let levels=if v["measured_levels"].is_null(){None}else{Some(v["measured_levels"].as_object().ok_or_else(||protocol(-32602,"invalid_params"))?.iter().map(|(k,v)|{let value=match v.as_str(){Some("L0")=>plugness_types::Level::L0,Some("L1")=>plugness_types::Level::L1,Some("L2")=>plugness_types::Level::L2,Some("L3")=>plugness_types::Level::L3,_=>return Err(protocol(-32602,"invalid_params"))};Ok((k.clone(),value))}).collect::<Result<BTreeMap<_,_>,RpcError>>()?)};
    let host=if v["host"].is_null(){None}else{strict(&v["host"],&["name","binary_version"],&["name","binary_version"])?;Some(Host{name:text(&v["host"],"name")?,binary_version:text(&v["host"],"binary_version")?})};
    let os=if v["os"].is_null(){None}else{strict(&v["os"],&["name","arch"],&["name","arch"])?;Some(Os{name:text(&v["os"],"name")?,arch:text(&v["os"],"arch")?})};
    let workcell=if v["workcell"].is_null(){None}else{strict(&v["workcell"],&["mode","base_commit"],&["mode","base_commit"])?;Some(Workcell{mode:text(&v["workcell"],"mode")?,base_commit:text(&v["workcell"],"base_commit")?})};
    let frontend_hash:Option<plugness_types::Sha256>=if v["frontend"].is_null(){None}else{strict(&v["frontend"],&["name","version","binary_sha256"],&["name","version","binary_sha256"])?;Some(text(&v["frontend"],"binary_sha256")?.parse().map_err(|_|protocol(-32602,"invalid_params"))?)};
    let frontend=frontend_hash.as_ref().map(|hash|Ok(Frontend{name:text(&v["frontend"],"name")?,version:text(&v["frontend"],"version")?,binary_sha256:hash})).transpose()?;
    let launched_by=match string("launched_by")?{None=>None,Some("plugness")=>Some(LaunchedBy::Plugness),Some("host")=>Some(LaunchedBy::Host),_=>return Err(protocol(-32602,"invalid_params"))};
    let input=Input{plugness_version:string("plugness_version")?,driver_version:string("driver_version")?,host,blueprint_hash:string("blueprint_hash")?,snapshot_id:string("snapshot_id")?,extension_code_hashes:extensions.as_ref(),connector_code_hashes:connectors.as_ref(),live_revision_at_start:integer("live_revision_at_start")?,os,schema_version:string("schema_version")?,resolver_version:string("resolver_version")?,price_table_version:string("price_table_version")?,scanner_version:string("scanner_version")?,workcell,brief_hash:string("brief_hash")?,knowledge_index_version:integer("knowledge_index_version")?,launched_by,capability_manifest_version:string("capability_manifest_version")?,measured_levels:levels.as_ref(),frontend,golden_id:string("golden_id")?};
    Ok(json!({"fingerprint_hash":input.hash().map_err(|_|protocol(-32602,"PLG-8001"))?}))
}
fn live_effective(p:&Value)->Result<Value,RpcError>{
    use plugness_ir::live_merge::MergeKind;
    strict(p,&["kind","start","domain","session","order","strict"],&["kind","start"])?;
    if p["kind"] == "stricter_policy" {
        use std::collections::BTreeMap;
        let policies=vec![json!({"kind":"Policy","name":"p","spec":{"rules":p["start"]}})];
        let project=json!({});let blueprint=json!({"policy":["p"]});
        let scopes=|key:&str|p.get(key).map(|v|BTreeMap::from([("Policy/p:spec.rules".into(),v.clone())])).unwrap_or_default();
        let start=plugness_ir::policy_set::PolicySet::compile(&project,&blueprint,&policies).map_err(|_|protocol(-32602,"invalid_params"))?;
        let original=start.select("Read",&Value::Null,None,None).map_err(|_|protocol(-32602,"invalid_params"))?.matched.map(|r|r.decision).unwrap_or(plugness_ir::decision::Level::Deny);
        let level=if p.get("domain").is_none()&&p.get("session").is_none(){original}else{
            let live=plugness_ir::live_policy::compile(&project,&blueprint,&policies,&scopes("domain"),&scopes("session")).map_err(|_|protocol(-32602,"invalid_params"))?;
            let selected=live.select("Read",&Value::Null,None,None).map_err(|_|protocol(-32602,"invalid_params"))?.matched.map(|r|r.decision);
            selected.map(|v|original.combine(v)).unwrap_or(original)
        };
        return Ok(json!({"value":level.as_str(),"approval_pending":false}));
    }
    let kind=match text(p,"kind")?{
        "intersect"=>MergeKind::Intersect,"union"=>MergeKind::Union,"min"=>MergeKind::Min,"max"=>MergeKind::Max,"free"=>MergeKind::Free,"approval"=>MergeKind::Approval,"immutable"=>MergeKind::Immutable,"stricter_policy"=>MergeKind::StricterPolicy,
        "bool_strict"=>MergeKind::BoolStrict{strict:p["strict"].as_bool().ok_or_else(||protocol(-32602,"invalid_params"))?},
        "enum_order"=>MergeKind::EnumOrder(p["order"].as_array().ok_or_else(||protocol(-32602,"invalid_params"))?.iter().map(|v|v.as_str().map(str::to_owned).ok_or_else(||protocol(-32602,"invalid_params"))).collect::<Result<_,_>>()?),
        _=>return Err(protocol(-32602,"invalid_params")),
    };
    let outcome=plugness_ir::live_merge::effective(&kind,&p["start"],p.get("domain"),p.get("session")).map_err(|e|protocol(-32602,match e{plugness_ir::live_merge::Error::ImmutableField=>"immutable",plugness_ir::live_merge::Error::UnsupportedPolicy=>"policy_requires_parallel_evaluation",_=>"invalid_params"}))?;
    Ok(json!({"value":outcome.value,"approval_pending":outcome.approval_pending}))
}

pub fn pure(operation: &str, p: &Value) -> Option<Result<Value, RpcError>> {
    if !matches!(
        operation,
        "canonicalize"
            | "snapshot.id"
            | "blueprint.hash"
            | "fingerprint.hash"
            | "live.effective"
            | "combine"
            | "cmp.cost"
            | "cmp.cachekey"
            | "cmp.scale"
            | "cmp.retry"
    ) {
        return None;
    }
    Some((|| match operation {
        "canonicalize" => {
            strict(p, &["value","raw"], &[])?;
            if p.get("value").is_some()==p.get("raw").is_some(){return Err(protocol(-32602,"invalid_params"));}
            let decoded;
            let value=if let Some(raw)=p.get("raw"){decoded=plugness_ir::document::parse_unique_json(raw.as_str().ok_or_else(||protocol(-32602,"invalid_params"))?.as_bytes()).map_err(|_|protocol(-32602,"PLG-8001"))?;&decoded}else{&p["value"]};
            let bytes = plugness_ir::canonical::to_vec(value)
                .map_err(|_| protocol(-32602, "PLG-8001"))?;
            Ok(
                json!({"canonical":String::from_utf8(bytes.clone()).map_err(|_|protocol(-32603,"invalid_utf8"))?,"sha256":plugness_ir::canonical::sha256_hex(&bytes)}),
            )
        }
        "snapshot.id" | "blueprint.hash" => {
            strict(
                p,
                if operation == "snapshot.id" {
                    &["ir", "raw"]
                } else {
                    &["ir", "blueprint"]
                },
                &[],
            )?;
            let decoded;
            let ir = if operation == "snapshot.id" && p.get("raw").is_some() {
                if p.get("ir").is_some() { return Err(protocol(-32602,"invalid_params")); }
                decoded = plugness_ir::document::parse(text(p,"raw")?.as_bytes()).map_err(|e| protocol(-32602,e.code))?;
                &decoded
            } else { p.get("ir").ok_or_else(||protocol(-32602,"invalid_params"))? };
            let candidate = plugness_ir::snapshot::candidate(ir).map_err(|e| {
                protocol(
                    -32602,
                    match e {
                        plugness_ir::snapshot::CandidateError::Canonical(_) => "PLG-8001",
                        plugness_ir::snapshot::CandidateError::Schema(ref errors) => errors.first().map(|e|e.code).unwrap_or("invalid_ir"),
                    },
                )
            })?;
            if operation == "snapshot.id" {
                Ok(json!({"snapshot_id":candidate.id}))
            } else {
                let (_, hashes) = candidate
                    .indexed()
                    .map_err(|_| protocol(-32602, "invalid_dependencies"))?;
                let name = text(p, "blueprint")?;
                Ok(
                    json!({"blueprint_hash":hashes.get(name).ok_or_else(||protocol(-32602,"blueprint_not_found"))?}),
                )
            }
        }
        "fingerprint.hash" => fingerprint_hash(p),
        "live.effective" => live_effective(p),
        "combine" => {
            strict(p, &["decisions"], &["decisions"])?;
            let values = p["decisions"]
                .as_array()
                .filter(|a| !a.is_empty() && a.len() <= 32)
                .ok_or_else(|| protocol(-32602, "invalid_params"))?;
            let mut result = plugness_ir::decision::Level::Allow;
            for value in values {
                let next = match value.as_str() {
                    Some("allow") => plugness_ir::decision::Level::Allow,
                    Some("ask") => plugness_ir::decision::Level::Ask,
                    Some("deny") => plugness_ir::decision::Level::Deny,
                    _ => return Err(protocol(-32602, "invalid_params")),
                };
                result = result.combine(next);
            }
            Ok(json!({"decision":result.as_str()}))
        }
        "cmp.cost" => {
            strict(p, &["tokens", "prices"], &["tokens", "prices"])?;
            for key in ["tokens", "prices"] {
                strict(
                    &p[key],
                    &["input", "output", "cache_read", "cache_write"],
                    &["input", "output", "cache_read", "cache_write"],
                )?;
            }
            let t = &p["tokens"];
            let q = &p["prices"];
            let tokens = plugness_ir::budget::Tokens {
                input: unsigned(t, "input")?,
                output: unsigned(t, "output")?,
                cache_read: unsigned(t, "cache_read")?,
                cache_write: unsigned(t, "cache_write")?,
            };
            let prices = plugness_ir::budget::Prices {
                input: unsigned(q, "input")?,
                output: unsigned(q, "output")?,
                cache_read: unsigned(q, "cache_read")?,
                cache_write: unsigned(q, "cache_write")?,
            };
            Ok(
                json!({"micro_usd":plugness_ir::budget::cost(&tokens,&prices).map_err(|_|protocol(-32602,"budget_overflow"))?}),
            )
        }
        "cmp.cachekey" => {
            strict(
                p,
                &["blueprint_hash", "input", "data_version", "version"],
                &["blueprint_hash", "input", "data_version", "version"],
            )?;
            Ok(
                json!({"cache_key":crate::multiagent::cache_key(text(p,"blueprint_hash")?,&p["input"],text(p,"data_version")?,text(p,"version")?).map_err(|_|protocol(-32602,"invalid_params"))?}),
            )
        }
        "cmp.scale" => {
            strict(p, &["queue", "k", "max"], &["queue", "k", "max"])?;
            Ok(
                json!({"target":crate::multiagent::scale_target(unsigned(p,"queue")?,unsigned(p,"k")?,unsigned(p,"max")?).map_err(|_|protocol(-32602,"invalid_params"))?}),
            )
        }
        "cmp.retry" => {
            strict(
                p,
                &["task", "attempt", "base", "cap", "jitter_permille"],
                &["task", "attempt", "base", "cap", "jitter_permille"],
            )?;
            let attempt = u32::try_from(unsigned(p, "attempt")?)
                .map_err(|_| protocol(-32602, "invalid_params"))?;
            Ok(
                json!({"delay_ms":crate::multiagent::retry_delay(text(p,"task")?,attempt,unsigned(p,"base")?,unsigned(p,"cap")?,unsigned(p,"jitter_permille")?).map_err(|_|protocol(-32602,"invalid_params"))?}),
            )
        }
        _ => unreachable!(),
    })())
}
