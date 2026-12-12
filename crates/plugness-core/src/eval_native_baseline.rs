//! Raw Codex baseline: no Plugness tools, directive, Fence, Policy or Shield.
//! Only the isolated transport home, bounded process and prepaid API proxy are
//! shared with managed evaluation. Protocol observations are never fabricated.
use crate::{eval_runtime::{Error, Request, RunEvidence}, codex_process::Process};
use plugness_ir::{codex_connection::{Connection, Event}, codex_wire::Message};
use serde_json::{Value, json};
use std::{ffi::OsString, path::Path, time::{Duration, Instant}};
fn failure(reason: &'static str) -> Error { Error::unavailable(reason) }
fn remaining(deadline: Instant) -> Result<Duration, Error> {
    deadline.checked_duration_since(Instant::now()).filter(|v| !v.is_zero()).ok_or_else(|| failure("eval_host_timeout"))
}
fn rpc(process: &mut Process, connection: &mut Connection, method: &str, params: Value,
    deadline: Instant, observations: &mut Vec<Value>) -> Result<Value, Error> {
    let request = connection.request(method, Some(params)).map_err(|_| failure("eval_host_protocol"))?;
    let Message::Request { id, .. } = &request else { return Err(failure("eval_host_protocol")); };
    let expected = id.clone();
    process.send_timeout(&request, remaining(deadline)?).map_err(|_| failure("eval_host_transport"))?;
    loop {
        let message = process.receive(remaining(deadline)?).map_err(|_| failure("eval_host_transport"))?.ok_or_else(|| failure("eval_host_eof"))?;
        match connection.receive(message).map_err(|_| failure("eval_host_protocol"))? {
            Event::Response { id, result, .. } if id == expected => return result.map_err(|_| failure("eval_host_rpc_rejected")),
            Event::Notification { method, params, .. } => {
                if observations.len() >= 10000 { return Err(failure("eval_host_event_limit")); }
                observations.push(json!({"method":method,"params":params}));
            }
            // A raw host approval is not a Plugness policy decision and cannot
            // silently be auto-approved by an evaluation bridge.
            Event::ServerRequest { .. } => return Err(failure("baseline_native_approval_required")),
            _ => return Err(failure("eval_host_protocol")),
        }
    }
}
pub fn run(request: &Request, bundle: &Path) -> Result<RunEvidence, Error> {
    if request.value()["host"]["name"] == "claude" { return crate::eval_native_claude::run(request,bundle); }
    if request.value()["host"]["name"] != "codex" { return Err(failure("baseline_host_protocol_unavailable")); }
    if request.value()["api"]["provider"] != "openai" { return Err(failure("baseline_provider_mismatch")); }
    let started = Instant::now();
    let timeout = request.value()["timeout_seconds"].as_u64().filter(|v| *v > 0 && *v <= 86400).ok_or_else(|| failure("eval_timeout_invalid"))?;
    let deadline = started + Duration::from_secs(timeout);
    let loaded = crate::manifest_load::load(bundle, "codex").map_err(|_| failure("eval_host_manifest"))?;
    let directories = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>();
    let host = crate::host_launcher::prepare(&loaded.manifest, &[], &directories, &bundle.join("bin"), request.root())
        .map_err(|_| failure("eval_native_host_unavailable"))?;
    if request.value()["host"]["version"] != host.version || host.version != "0.118.0" { return Err(failure("eval_host_version_mismatch")); }
    let home_path = request.output_dir().join("baseline-host-home");
    let home = plugness_platform::PrivateDirectory::create(&home_path).map_err(|_| failure("eval_private_home"))?;
    let quote = |s: &str| serde_json::to_string(s).unwrap();
    let (base, token) = request.proxy();
    let config = format!("model = {}\nmodel_reasoning_effort = {}\nmodel_provider = \"eval-prepaid\"\n[model_providers.eval-prepaid]\nname = \"Evaluation prepaid proxy\"\nbase_url = {}\nenv_key = \"PLUGNESS_EVAL_PROXY_TOKEN\"\nwire_api = \"responses\"\n", quote(request.model()), quote(request.effort()), quote(&format!("{}/v1", base.trim_end_matches('/'))));
    home.replace_file("config.toml", config.as_bytes()).map_err(|_| failure("eval_private_home"))?;
    let mut environment: Vec<(OsString, OsString)> = Vec::new();
    for key in ["SystemRoot", "WINDIR", "PATH", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(key) { environment.push((key.into(), value)); }
    }
    environment.push(("CODEX_HOME".into(), home_path.as_os_str().to_owned()));
    environment.push(("HOME".into(), home_path.as_os_str().to_owned()));
    environment.push(("USERPROFILE".into(), home_path.as_os_str().to_owned()));
    environment.push(("PLUGNESS_EVAL_PROXY_TOKEN".into(), token.into()));
    let mut args = host.arguments.clone(); args.push("app-server".into());
    let mut process = Process::spawn_contained(&host.executable, &args, request.root(), &environment, Default::default())
        .map_err(|_| failure("eval_host_spawn"))?;
    let result = (|| {
        let mut connection = Connection::new();
        let initialized=crate::codex_handshake::initialize(&mut process, &mut connection, "plugness-eval-baseline", env!("CARGO_PKG_VERSION"), remaining(deadline)?)
            .map_err(|_| failure("eval_host_handshake"))?;
        let mut events = vec![json!({"method":"initialize/response","params":initialized.server})];
        let thread = rpc(&mut process, &mut connection, "thread/start", json!({"cwd":request.root(),"model":request.model(),"modelProvider":"eval-prepaid"}), deadline, &mut events)?;
        events.push(json!({"method":"thread/start/response","params":thread}));
        let model = thread["model"].as_str().ok_or_else(|| failure("eval_observed_model_unavailable"))?.to_owned();
        let effort = thread["reasoningEffort"].as_str().ok_or_else(|| failure("eval_observed_effort_unavailable"))?.to_owned();
        if model != request.model() || effort != request.effort() { return Err(failure("eval_observed_model_effort_mismatch")); }
        let session = thread["thread"]["id"].as_str().ok_or_else(|| failure("eval_thread_identity"))?.to_owned();
        let turn = rpc(&mut process, &mut connection, "turn/start", json!({"threadId":session,"input":[{"type":"text","text":request.value()["prompt"],"text_elements":[]}]}), deadline, &mut events)?;
        let turn_id = turn["turn"]["id"].as_str().ok_or_else(|| failure("eval_turn_identity"))?.to_owned();
        let mut final_message:Option<String>=None;
        let mut pending=events.clone().into_iter();
        loop {
            let previous=pending.next();let replay=previous.is_some();
            let event=if let Some(value)=previous{
                Event::Notification{method:value["method"].as_str().unwrap_or("").into(),params:Some(value["params"].clone()),extra:Default::default()}
            }else{
                let message = process.receive(remaining(deadline)?).map_err(|_| failure("eval_host_transport"))?.ok_or_else(|| failure("eval_host_eof"))?;
                connection.receive(message).map_err(|_| failure("eval_host_protocol"))?
            };
            match event {
                Event::Notification { method, params, .. } => {
                    let params = params.unwrap_or(Value::Null);
                    if events.len() >= 10000 { return Err(failure("eval_host_event_limit")); }
                    if !replay{events.push(json!({"method":method,"params":params}));}
                    if method=="item/completed"&&params["threadId"]==session&&params["turnId"]==turn_id&&params["item"]["type"]=="agentMessage"{
                        final_message=params["item"]["text"].as_str().map(str::to_owned);
                    }
                    if method == "turn/completed" && params["threadId"] == session && params["turn"]["id"] == turn_id {
                        if params["turn"]["status"] != "completed" { return Err(failure("eval_native_turn_failed")); }
                        let final_output = params["turn"]["items"].as_array().and_then(|items| items.iter().rev().find(|item| item["type"] == "agentMessage"))
                            .and_then(|item| item["text"].as_str()).or(final_message.as_deref()).ok_or_else(|| failure("eval_final_output_unavailable"))?;
                        for (index,event) in events.iter_mut().enumerate(){event["seq"]=json!(index+1);event["source"]=json!("native_protocol");event["type"]=json!("native_host_observation");}
                        return Ok(RunEvidence { managed:false, root:request.root().to_owned(),domain:"default".parse().unwrap(),session,task:request.value()["task"].as_str().unwrap().into(),
                            model:model.clone(),effort:effort.clone(),host:"codex".into(),host_version:host.version.clone(),final_output:json!(final_output),turns:1,duration_ms:started.elapsed().as_millis() as u64,
                            condition_observations:json!({"name":"host-default","applied":true,"managed":false,"plugness_instructions":false,"plugness_controls":false,"native_events":events}),
                            runtime_observations:json!({"native_thread":thread,"host":{"name":"codex","version":host.version},"model":model,"effort":effort,"host_stopped":false}) });
                    }
                }
                Event::ServerRequest { .. } => return Err(failure("baseline_native_approval_required")),
                _ => return Err(failure("eval_host_protocol")),
            }
        }
    })();
    process.close().map_err(|_| failure("eval_host_cleanup"))?;
    result.map(|mut evidence| { evidence.runtime_observations["host_stopped"] = json!(process.reaped()); evidence })
}
