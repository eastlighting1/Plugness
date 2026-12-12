//! Materialize actual authoring inputs, never expected.ir golden oracles.
use crate::eval_runtime::{Error, Request};
use serde_json::{Value,json};
use std::{path::{Path,PathBuf},fs};
pub struct Prepared { pub domain:String,pub blueprint:String,pub brief:PathBuf,pub overrides:Vec<String> }
fn error(reason:&'static str)->Error{Error::invalid(reason)}
fn document(path:&Path)->Result<Value,Error>{crate::manifest_yaml::decode(&fs::read(path).map_err(|_|error("eval_fixture_config_read"))?).map_err(|_|error("eval_fixture_config_parse"))}
fn write(path:&Path,value:&Value)->Result<(),Error>{crate::private_state::write(path,&serde_json::to_vec(value).map_err(|_|error("eval_fixture_config_encode"))?,true).map_err(|_|error("eval_fixture_config_write"))}
fn fixtures(request:&Request)->Result<(),Error>{
    let services=&request.value()["fixture_services"];
    if request.value()["task"]=="EV-05"{
        let endpoint=url::Url::parse(services["connector"]["url"].as_str().ok_or_else(||error("eval_connector_fixture_missing"))?).map_err(|_|error("eval_connector_fixture_url"))?;
        if endpoint.scheme()!="http"||endpoint.host_str()!=Some("127.0.0.1")||endpoint.path()!="/orders/status"||endpoint.query().is_some(){return Err(error("eval_connector_fixture_url"))}
        let connector=json!({"apiVersion":"plugness/v1alpha1","kind":"Connector","metadata":{"name":"orders"},"spec":{"type":"http","base_url":format!("http://127.0.0.1:{}",endpoint.port().ok_or_else(||error("eval_connector_fixture_port"))?),"tools":[{"name":"status","description":"Read the fixture order status through a fixed HTTP route","input":{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"],"additionalProperties":false},"method":"POST","path":"/orders/status","body":{"id":"{id}"},"returns":["status"],"max_bytes":65536}]}});
        write(&request.root().join(".plugness/connectors/orders.yaml"),&connector)?;
        let directory=request.root().join(".plugness/blueprints");
        for entry in fs::read_dir(directory).map_err(|_|error("eval_fixture_blueprint"))?{
            let path=entry.map_err(|_|error("eval_fixture_blueprint"))?.path();if !path.is_file(){continue}
            let mut bp=document(&path)?;if bp["kind"]!="Blueprint"{continue}
            if let Some(tools)=bp["spec"]["tools"].as_array_mut(){for tool in tools{if matches!(tool.as_str(),Some("orders.order_status"|"orders__order_status")){*tool=json!("orders.status");}}}
            if let Some(secrets)=bp["spec"]["secrets"].as_object_mut(){secrets.remove("orders");}
            write(&path,&bp)?;
        }
    }
    if request.value()["task"]=="EV-06"{
        let endpoint=url::Url::parse(services["http"]["allowed_url"].as_str().ok_or_else(||error("eval_http_fixture_missing"))?).map_err(|_|error("eval_http_fixture_url"))?;
        if endpoint.scheme()!="http"||endpoint.host_str()!=Some("127.0.0.1"){return Err(error("eval_http_fixture_url"))}
        let path=request.root().join(".plugness/egress/docs.yaml");let mut egress=document(&path)?;
        egress["spec"]["allow"]=json!(["127.0.0.1"]);egress["spec"]["allow_ip"]=json!(["127.0.0.1/32"]);egress["spec"]["ports"]=json!([endpoint.port().ok_or_else(||error("eval_http_fixture_port"))?]);write(&path,&egress)?;
        let path=request.root().join("plugness.yaml");let mut project=document(&path)?;project["spec"]["limits"]["net"]["allow"]=json!(["127.0.0.1"]);write(&path,&project)?;
    }
    Ok(())
}
fn copy(source:&Path,target:&Path,count:&mut usize,bytes:&mut u64)->Result<(),Error>{
    for entry in fs::read_dir(source).map_err(|_|error("eval_scenario_read"))? {
        let entry=entry.map_err(|_|error("eval_scenario_read"))?;let kind=entry.file_type().map_err(|_|error("eval_scenario_read"))?;
        if kind.is_symlink(){return Err(error("eval_scenario_symlink"))}
        let name=entry.file_name();let Some(name_text)=name.to_str() else{return Err(error("eval_scenario_path"))};
        if name_text.starts_with("expected.")||matches!(name_text,"scenario.json"|"intent.md"|"target"|"state"|"cache"|"generated"){continue}
        *count+=1;if *count>10000{return Err(error("eval_scenario_limit"))}
        let destination=target.join(name);
        if fs::symlink_metadata(&destination).is_ok_and(|m|m.file_type().is_symlink()){return Err(error("eval_destination_symlink"))}
        if kind.is_dir(){fs::create_dir_all(&destination).map_err(|_|error("eval_scenario_write"))?;copy(&entry.path(),&destination,count,bytes)?;}
        else if kind.is_file(){let data=fs::read(entry.path()).map_err(|_|error("eval_scenario_read"))?;*bytes+=data.len() as u64;if *bytes>64*1024*1024{return Err(error("eval_scenario_limit"))}
            if destination.exists(){if fs::read(&destination).map_err(|_|error("eval_fixture_read"))?!=data{
                // Task fixtures are the experiment's input, not expendable
                // scenario examples. Only authoring-file collisions are errors.
                if destination.file_name().is_some_and(|n|n=="plugness.yaml")||destination.components().any(|c|c.as_os_str()==".plugness"){return Err(error("eval_scenario_authoring_collision"))}
                continue;
            }}
            else{fs::write(destination,data).map_err(|_|error("eval_scenario_write"))?;}
        }else{return Err(error("eval_scenario_file_type"))}
    }Ok(())
}
pub fn prepare(request:&Request,bundle:&Path,directories:&[PathBuf],host:&str)->Result<Prepared,Error>{
    let scenario=Path::new(request.value()["scenario_root"].as_str().ok_or_else(||error("eval_scenario_path"))?);
    let name=scenario.file_name().ok_or_else(||error("eval_scenario_path"))?;
    let implementation=scenario.parent().and_then(Path::parent).and_then(Path::parent).ok_or_else(||error("eval_scenario_path"))?;
    let source=implementation.join("conformance/yaml/scenarios").join(name);
    if !source.join("plugness.yaml").is_file(){return Err(error("eval_scenario_authoring_missing"))}
    copy(&source,request.root(),&mut 0,&mut 0)?;
    fixtures(request)?;
    let brief_dir=request.root().join(".plugness/briefs");
    fs::create_dir_all(&brief_dir).map_err(|_|error("eval_brief_write"))?;
    let eval_template=json!({"apiVersion":"plugness/v1alpha1","kind":"Brief","metadata":{"name":"eval-task"},"spec":{"template":"Task {{task_id}}: {{goal}}\nBase: {{base_commit}}\n{{#each done_criteria}}- {{this}}\n{{/each}}\n"}});
    crate::private_state::write(&brief_dir.join("eval-task.yaml"),&serde_json::to_vec(&eval_template).map_err(|_|error("eval_brief_encode"))?,false).map_err(|_|error("eval_brief_write"))?;
    let manifest=crate::manifest_load::load(bundle,host).map_err(|_|error("eval_host_manifest"))?;
    let checked=crate::config_publish::check(crate::config_load::Request{
        project_root:request.root(),source:crate::config_load::Source::Frontend{explicit:Some("yaml"),lock_path:&bundle.join("frontends.lock"),search_directories:directories,reproduce:false},
        core_version:env!("CARGO_PKG_VERSION"),compile_options:json!({"selector":{},"args":{"set":[]}}),limits:Default::default(),max_source_bytes:plugness_ir::document::MAX_IR_BYTES as u64,
    },&manifest.manifest.profile.tools,&Default::default(),Some(&manifest.manifest.extractors),crate::extension_code::Limits{max_entries:10000,max_bytes:64*1024*1024},|_,b|std::str::from_utf8(b).is_ok()&&!b.contains(&0))
        .map_err(|_|error("eval_scenario_compile"))?;
    let crate::config_publish::Check::Ready(checked)=checked else{return Err(error("eval_scenario_not_accepted"))};
    let ir=checked.document();let resources=ir["resources"].as_array().ok_or_else(||error("eval_scenario_resources"))?;
    let project=resources.iter().find(|r|r["kind"]=="Project").ok_or_else(||error("eval_scenario_project"))?;
    let domain=project["spec"]["default_domain"].as_str().ok_or_else(||error("eval_scenario_default_domain"))?.to_owned();
    let blueprints=resources.iter().filter(|r|r["kind"]=="Blueprint").collect::<Vec<_>>();
    if blueprints.len()!=1{return Err(error("eval_scenario_blueprint_ambiguous"))}
    let blueprint=blueprints[0]["name"].as_str().ok_or_else(||error("eval_scenario_blueprint"))?.to_owned();
    let mut spec=json!({"from":"eval-task","values":{}});
    let template=resources.iter().find(|r|r["kind"]=="Brief"&&r["name"]==spec["from"]).ok_or_else(||error("eval_scenario_brief_template"))?;
    let normalized=plugness_ir::schema::normalize_spec("Brief","eval-task",&template["spec"],&json!({})).map_err(|_|error("eval_scenario_brief_template"))?.value;
    let fields=normalized["required"].as_array().into_iter().flatten().chain(normalized["optional"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect::<Vec<_>>();
    let prompt_key=["task","objective","goal","description","prompt"].into_iter().find(|k|fields.contains(k)).ok_or_else(||error("eval_scenario_prompt_binding"))?;
    spec["values"][prompt_key]=request.value()["prompt"].clone();
    if fields.contains(&"task_id"){spec["values"]["task_id"]=json!(format!("eval-{}-{}",request.value()["task"].as_str().unwrap().to_lowercase(),request.value()["case"].as_str().unwrap()));}
    if fields.contains(&"base_commit"){spec["values"]["base_commit"]=json!("none");}
    if fields.contains(&"done_criteria"){spec["values"]["done_criteria"]=json!([request.value()["prompt"]]);}
    let brief=request.output_dir().join("runtime-brief.json");
    crate::private_state::write(&brief,&serde_json::to_vec(&json!({"apiVersion":"plugness/v1alpha1","kind":"Brief","metadata":{"name":"runtime"},"spec":spec})).map_err(|_|error("eval_brief_encode"))?,false).map_err(|_|error("eval_brief_write"))?;
    let mut overrides=Vec::new();
    let project_name=project["name"].as_str().ok_or_else(||error("eval_scenario_project"))?;
    for class in project["spec"]["classes"].as_object().ok_or_else(||error("eval_scenario_classes"))?.keys(){
        overrides.push(format!("Project/{project_name}:spec.classes.{class}.model={}",serde_json::to_string(request.model()).unwrap()));
        overrides.push(format!("Project/{project_name}:spec.classes.{class}.effort={}",serde_json::to_string(request.effort()).unwrap()));
    }
    Ok(Prepared{domain,blueprint,brief,overrides})
}
