//! Capture stopped host files before normal lifecycle cleanup removes Workcell.
use std::{collections::BTreeMap,path::Path,fs,io::Read};
use serde_json::{Value,json};
fn walk(binding:&plugness_platform::DirectoryBinding,relative:&Path,out:&mut BTreeMap<String,Vec<u8>>,total:&mut u64,count:&mut usize,depth:usize)->Result<(),&'static str>{
    if depth>64{return Err("eval_artifact_depth_limit")}
    for entry in fs::read_dir(binding.path()).map_err(|_|"eval_artifact_read")?{
        let entry=entry.map_err(|_|"eval_artifact_read")?;let name=entry.file_name();
        if relative.as_os_str().is_empty()&&matches!(name.to_str(),Some(".plugness"|".git")){continue}
        *count+=1;if *count>10000{return Err("eval_artifact_limit")}
        let kind=entry.file_type().map_err(|_|"eval_artifact_read")?;if kind.is_symlink(){return Err("eval_artifact_symlink")}
        let name=name.to_str().ok_or("eval_artifact_path")?;
        let path=relative.join(name);
        if kind.is_dir(){
            // Retained no-reparse handles reject Windows junctions and prevent
            // ancestry swaps before traversing or opening content.
            let child=binding.open_source_directory(name).map_err(|_|"eval_artifact_reparse")?;
            walk(&child,&path,out,total,count,depth+1)?;
        }else if kind.is_file(){
            let file=binding.open_source_file(name).map_err(|_|"eval_artifact_reparse")?;
            let size=file.metadata().map_err(|_|"eval_artifact_read")?.len();if size>16*1024*1024{return Err("eval_artifact_file_limit")}
            let mut bytes=Vec::new();file.take(16*1024*1024+1).read_to_end(&mut bytes).map_err(|_|"eval_artifact_read")?;
            if bytes.len()>16*1024*1024{return Err("eval_artifact_file_limit")}
            *total+=bytes.len() as u64;
            if *total>256*1024*1024||out.len()>=10000{return Err("eval_artifact_limit")}
            let path=path.to_str().ok_or("eval_artifact_path")?.replace('\\',"/");out.insert(path,bytes);
        }else{return Err("eval_artifact_file_type")}
    }Ok(())
}
pub fn hashes(root:&Path)->Result<Value,&'static str>{
    let binding=plugness_platform::DirectoryBinding::open(root).map_err(|_|"eval_artifact_root")?;
    let mut files=BTreeMap::new();walk(&binding,Path::new(""),&mut files,&mut 0,&mut 0,0)?;
    Ok(json!(files.into_iter().map(|(p,b)|(p,plugness_ir::canonical::sha256_hex(&b))).collect::<BTreeMap<_,_>>()))
}
pub fn capture(root:&Path,output:&Path)->Result<Value,&'static str>{
    let binding=plugness_platform::DirectoryBinding::open(root).map_err(|_|"eval_artifact_root")?;
    let mut files=BTreeMap::new();walk(&binding,Path::new(""),&mut files,&mut 0,&mut 0,0)?;
    let destination=output.join("observed-workcell");
    let private=plugness_platform::PrivateDirectory::create(&destination).map_err(|_|"eval_artifact_directory")?;
    let mut hashes=BTreeMap::new();
    for (name,bytes) in files{
        let path=destination.join(&name);if let Some(parent)=path.parent(){fs::create_dir_all(parent).map_err(|_|"eval_artifact_directory")?;}
        crate::private_state::write(&path,&bytes,false).map_err(|_|"eval_artifact_write")?;
        hashes.insert(name,plugness_ir::canonical::sha256_hex(&bytes));
    }
    drop(private);
    Ok(json!({"path":destination,"sha256":hashes,"source":"stopped_native_workcell","captured_before_lifecycle_cleanup":true}))
}
