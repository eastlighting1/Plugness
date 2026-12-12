//! One-shot native hook callback used only in an isolated qualification child.
//! This cannot mint HostEvidence; the parent checks native output, isolation and
//! binary identities independently after child cleanup.
use std::{path::Path,io::{Read,Write}};
use serde_json::json;
pub fn run(marker:&Path,nonce:&str,tag:&str)->Result<(),&'static str>{
 if nonce.len()!=32||!nonce.bytes().all(|b|b.is_ascii_hexdigit())||!matches!(tag,"managed"|"project"){return Err("probe_arguments");}
 let mut bytes=Vec::new();std::io::stdin().take(1024*1024+1).read_to_end(&mut bytes).map_err(|_|"probe_input")?;
 if bytes.len()>1024*1024{return Err("probe_input_limit");}
 let value=plugness_ir::document::parse_unique_json(&bytes).map_err(|_|"probe_json")?;
 if value["hook_event_name"]!="SessionStart"{return Err("probe_event");}
 let session=value["session_id"].as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("probe_session")?;
 let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(marker).map_err(|_|"probe_marker")?;
 file.write_all(json!({"nonce":nonce,"tag":tag,"session_id":session,"pid":std::process::id()}).to_string().as_bytes()).map_err(|_|"probe_write")?;file.sync_all().map_err(|_|"probe_sync")?;
 println!("{{}}");Ok(())
}
pub(crate) fn command(program:&Path,marker:&Path,nonce:&str,tag:&str)->Result<String,&'static str>{
 fn quote(value:&str)->Result<String,&'static str>{
  if value.chars().any(char::is_control){return Err("probe_command_path");}
  #[cfg(windows)]{if value.contains(['"','%','!']){return Err("probe_command_path");}Ok(format!("\"{value}\""))}
  #[cfg(not(windows))]{Ok(format!("'{}'",value.replace('\'',"'\\''")))}
 }
 Ok(format!("{} --internal-claude-probe-hook {} {} {}",quote(program.to_str().ok_or("probe_command_path")?)?,quote(marker.to_str().ok_or("probe_command_path")?)?,quote(nonce)?,quote(tag)?))
}