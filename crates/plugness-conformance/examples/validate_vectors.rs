//! Verify stored vector bytes and corpus manifest before running a surface.
use std::{fs,path::PathBuf};
fn main(){
 let root=PathBuf::from(std::env::args().nth(1).expect("corpus root"));
 let manifest:serde_json::Value=serde_json::from_slice(&fs::read(root.join("MANIFEST.json")).unwrap()).unwrap();
 let mut data=Vec::new();
 for entry in manifest["files"].as_array().unwrap(){let path=entry["path"].as_str().unwrap();assert!(!path.contains("..")&&!path.contains('\\')&&!path.contains(':')&&!path.starts_with('/'),"vector_malformed");data.push((path.to_owned(),fs::read(root.join(path)).unwrap()));}
 let files=data.iter().map(|(p,b)|(p.as_str(),b.as_slice())).collect::<Vec<_>>();
 match plugness_conformance::vector::manifest(&files,&manifest){Ok(count)=>println!("{}",serde_json::json!({"passed":true,"vectors":count,"files":files.len()})),Err(e)=>{eprintln!("{}",e.json());std::process::exit(1);}}
}
