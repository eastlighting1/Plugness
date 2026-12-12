//! Resolve immutable session configuration without weakening shared source pins.
use std::path::Path;
use plugness_types::Sha256;
use serde_json::Value;
pub fn load_record(root:&Path,record:&Value,snapshot:&Sha256)->Result<Value,&'static str>{
    if record["snapshot_id"]!=snapshot.as_str(){return Err("session_snapshot_mismatch")}
    if let Some(id)=record["fingerprint"]["golden_id"].as_str(){
        let hash=id.strip_prefix("sha256:").ok_or("golden_identity_invalid")?;
        let _:Sha256=hash.parse().map_err(|_|"golden_identity_invalid")?;
        let path=format!(".plugness/golden/{hash}.json").parse().map_err(|_|"golden_identity_invalid")?;
        let bytes=crate::apply_backup::observe(root,&path,crate::golden_image::MAX_BYTES as u64).map_err(|_|"golden_pin_unavailable")?.ok_or("golden_pin_missing")?;
        let image=crate::golden_image::read(&bytes).map_err(|_|"golden_pin_invalid")?;
        if image.id!=id || image.value["snapshotId"]!=format!("sha256:{}",snapshot.as_str()){return Err("golden_pin_mismatch")}
        Ok(image.value["ir"].clone())
    }else{crate::snapshot_store::load_artifacts(root,snapshot).map_err(|_|"snapshot_invalid")}
}
pub fn check_sources(root:&Path,record:&Value,snapshot:&Sha256)->Result<(),&'static str>{
    if record["fingerprint"]["golden_id"].as_str().is_some(){
        let document=load_record(root,record,snapshot)?;
        let report=crate::extension_code::inspect(root,&document,crate::extension_code::Limits{max_entries:10000,max_bytes:64*1024*1024},|_,b|std::str::from_utf8(b).is_ok()&&!b.contains(&0))?;
        if !report.failures.is_empty() || report.pins.iter().any(|p|!matches!(p.status,plugness_ir::pinning::PinStatus::Matched{..})){return Err("extension_code_changed")}
        Ok(())
    }else{crate::snapshot_store::check_hook_sources(root,snapshot)}
}

pub(crate) fn load_session(root:&Path,domain:&plugness_types::DomainId,session:&plugness_types::Name,snapshot:&Sha256)->Result<Value,&'static str>{
    match crate::session_record::read(root,domain,session){Ok(record)=>load_record(root,&record,snapshot),Err(crate::session_record::Error::Missing)=>crate::snapshot_store::load_artifacts(root,snapshot).map_err(|_|"snapshot_invalid"),Err(_)=>Err("session_record_invalid")}
}
