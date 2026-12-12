//! Strict manifest JSON-pointer construction; cannot overwrite unrelated fields.
use serde_json::{Value,json};
pub(crate) fn insert(root:&mut Value,pointer:&str,value:Value)->Result<(),&'static str>{
 if !pointer.starts_with('/')||pointer.len()>1024{return Err("claude_payload_pointer");}
 let parts=pointer[1..].split('/').map(|p|p.replace("~1","/").replace("~0","~")).collect::<Vec<_>>();let mut current=root;
 for (index,part) in parts.iter().enumerate(){if index+1==parts.len(){let object=current.as_object_mut().ok_or("claude_payload_pointer")?;if object.insert(part.clone(),value).is_some(){return Err("claude_payload_overlap");}return Ok(());}current=current.as_object_mut().ok_or("claude_payload_pointer")?.entry(part).or_insert_with(||json!({}));}Err("claude_payload_pointer")
}
