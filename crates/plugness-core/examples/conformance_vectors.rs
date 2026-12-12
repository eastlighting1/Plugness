//! Actual Rust pure-operation runner; JSON marshalling only.
use std::io::{self,BufRead};
use serde_json::{Value,json};
fn main(){for line in io::stdin().lock().lines(){let row:Value=serde_json::from_str(&line.unwrap()).unwrap();let op=row["op"].as_str().unwrap();let result=plugness_core::conformance_api::pure(op,&row["input"]).or_else(||plugness_core::conformance_store::call(op,&row["input"])).or_else(||{
    if op!="config.explain"{return None;}
    let core=std::path::Path::new(row["core"].as_str().unwrap());let bundle=core.parent().unwrap();let directories=vec![bundle.to_path_buf()];
    Some(plugness_core::config_explain::explain(row["input"]["code"].as_str().unwrap(),Some(plugness_core::config_explain::Frontend{project_root:std::path::Path::new(row["root"].as_str().unwrap()),lock_path:&bundle.join("frontends.lock"),search_directories:&directories,core_version:env!("CARGO_PKG_VERSION"),limits:Default::default()})).map_err(|e|plugness_ir::ipc_wire::RpcError{code:-32603,message:e.reason.into(),data:None}))
}).expect("operation has no isolated facade");let actual=match result{Ok(value)=>json!({"result":value}),Err(error)=>json!({"error":{"code":if error.message.starts_with("PLG-"){error.message.as_str()}else{match error.code{-32700=>"parse_error",-32600=>"invalid_request",-32601=>"method_not_found",-32602=>"invalid_params",_=>"internal_error"}},"reason":error.message}})};println!("{actual}");}}
