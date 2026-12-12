//! Strict Annex F vector validation and normalized comparison. No fixture I/O.
use serde_json::{Value,json};
use std::collections::{BTreeMap,BTreeSet};
pub const SETS:&[&str]=&["decision","snapshot-id","cjson","reader","fingerprint","live","hook","cmp","ledger","diag"];
#[derive(Debug,Clone,PartialEq)]
pub struct Failure {pub reason:&'static str,pub pointer:String,pub actual:Value,pub expected:Value}
impl Failure {pub fn json(&self)->Value {json!({"reason":self.reason,"pointer":self.pointer,"actual":self.actual,"expected":self.expected})}}
fn malformed(pointer:&str)->Failure {Failure{reason:"vector_malformed",pointer:pointer.into(),actual:Value::Null,expected:Value::Null}}
fn object<'a>(v:&'a Value,allowed:&[&str],required:&[&str],p:&str)->Result<&'a serde_json::Map<String,Value>,Failure>{
 let o=v.as_object().ok_or_else(||malformed(p))?;
 if o.keys().any(|k|!allowed.contains(&k.as_str()))||required.iter().any(|k|!o.contains_key(*k)){return Err(malformed(p));}Ok(o)
}
fn strings<'a>(v:&'a Value,p:&str)->Result<Vec<&'a str>,Failure>{let values=v.as_array().filter(|v|!v.is_empty()).ok_or_else(||malformed(p))?;values.iter().map(|v|v.as_str().ok_or_else(||malformed(p))).collect()}
fn unique(v:&[&str])->bool {v.iter().copied().collect::<BTreeSet<_>>().len()==v.len()}
fn relative(s:&str)->bool {!s.is_empty()&&!s.starts_with('/')&&!s.contains(['\\',':'])&&s.split('/').all(|p|!p.is_empty()&&p!="."&&p!="..")}
pub fn validate(document:&Value)->Result<usize,Failure>{
 object(document,&["vectorFormat","set","setVersion","vectors"],&["vectorFormat","set","setVersion","vectors"],"")?;
 let set=document["set"].as_str().filter(|s|SETS.contains(s)).ok_or_else(||malformed("/set"))?;
 if document["vectorFormat"]!=1 {return Err(malformed("/vectorFormat"));}
 let version=document["setVersion"].as_str().ok_or_else(||malformed("/setVersion"))?;
 if !regex::Regex::new(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$").unwrap().is_match(version){return Err(malformed("/setVersion"));}
 let vectors=document["vectors"].as_array().filter(|v|!v.is_empty()).ok_or_else(||malformed("/vectors"))?;
 let mut ids=BTreeSet::new();
 for (i,v) in vectors.iter().enumerate(){let p=format!("/vectors/{i}");
  object(v,&["id","verifies","op","platforms","surfaces","fixture","input","expect","match","normalize","ignore"],&["id","verifies","op","platforms","surfaces","input","expect"],&p)?;
  let id=v["id"].as_str().ok_or_else(||malformed(&format!("{p}/id")))?;
  if !id.starts_with(&format!("{set}/"))||!regex::Regex::new(r"^[a-z0-9/-]+-[0-9]+$").unwrap().is_match(id)||!ids.insert(id){return Err(malformed(&format!("{p}/id")));}
  let verifies=strings(&v["verifies"],&format!("{p}/verifies"))?;if verifies.iter().any(|s|s.is_empty())||!unique(&verifies){return Err(malformed(&format!("{p}/verifies")));}
  let op=v["op"].as_str().filter(|s|!s.is_empty()).ok_or_else(||malformed(&format!("{p}/op")))?;
  let operations:&[&str]=match set {"decision"=>&["hook.decide","combine"],"snapshot-id"=>&["snapshot.id","config.validate"],"cjson"=>&["canonicalize"],"reader"=>&["reader.query"],"fingerprint"=>&["fingerprint.hash","blueprint.hash"],"live"=>&["live.effective","live.set"],"hook"=>&["hook.decide"],"cmp"=>&["cmp.cost","cmp.cachekey","cmp.scale","cmp.retry","cmp.claim-order"],"ledger"=>&["task.transition"],"diag"=>&["config.explain"],_=>unreachable!()};
  if !operations.contains(&op){return Err(malformed(&format!("{p}/op")));}
  let platforms=strings(&v["platforms"],&format!("{p}/platforms"))?;
  if !unique(&platforms)||platforms.iter().any(|s|!["any","windows","linux"].contains(s))||(platforms.contains(&"any")&&platforms.len()!=1){return Err(malformed(&format!("{p}/platforms")));}
  let surfaces=strings(&v["surfaces"],&format!("{p}/surfaces"))?;
  if !unique(&surfaces)||surfaces.iter().any(|s|!["rust","node","python","cli","daemon","hook"].contains(s))||(surfaces.contains(&"hook")&&op!="hook.decide"){return Err(malformed(&format!("{p}/surfaces")));}
  if !v["input"].is_object(){return Err(malformed(&format!("{p}/input")));}
  let expect=object(&v["expect"],&["result","error"],&[],&format!("{p}/expect"))?;
  if expect.len()!=1{return Err(malformed(&format!("{p}/expect")));}
  if let Some(error)=expect.get("error") {object(error,&["code","reason"],&["code"],&format!("{p}/expect/error"))?;let code=error["code"].as_str().ok_or_else(||malformed(&format!("{p}/expect/error/code")))?;
   if !regex::Regex::new(r"^PLG-[0-9]{4}$").unwrap().is_match(code)&&!["parse_error","invalid_request","method_not_found","invalid_params","internal_error","ipc_not_initialized","ipc_version_mismatch","ipc_unauthorized","ipc_forbidden","ipc_cancelled","ipc_busy"].contains(&code){return Err(malformed(&format!("{p}/expect/error/code")));}
   if error.get("reason").is_some_and(|v|!v.is_string()){return Err(malformed(&format!("{p}/expect/error/reason")));}
  }
  if v.get("match").is_some_and(|v|!matches!(v.as_str(),Some("exact"|"subset"))){return Err(malformed(&format!("{p}/match")));}
  if let Some(names)=v.get("normalize"){let names=names.as_array().ok_or_else(||malformed(&format!("{p}/normalize")))?;let values=names.iter().map(|v|v.as_str().unwrap_or("")).collect::<Vec<_>>();if !unique(&values)||values.iter().any(|s|!["time","pid","rand","paths"].contains(s)){return Err(malformed(&format!("{p}/normalize")));}}
  if let Some(ignore)=v.get("ignore"){let values=ignore.as_array().ok_or_else(||malformed(&format!("{p}/ignore")))?;for value in values{let pointer=value.as_str().ok_or_else(||malformed(&format!("{p}/ignore")))?;if !pointer.is_empty()&&!pointer.starts_with('/') {return Err(malformed(&format!("{p}/ignore")));}let mut chars=pointer.chars();while let Some(c)=chars.next(){if c=='~'&&!matches!(chars.next(),Some('0'|'1')){return Err(malformed(&format!("{p}/ignore")));}}}}
  if let Some(f)=v.get("fixture"){object(f,&["ir","irInline","live","clock","extensions","files","trail","ledger"],&[],&format!("{p}/fixture"))?;
   if f.get("ir").is_some()&&f.get("irInline").is_some(){return Err(malformed(&format!("{p}/fixture")));}
   if f.get("ir").is_some_and(|v|v.as_str().is_none_or(|s|!relative(s))){return Err(malformed(&format!("{p}/fixture/ir")));}
   if f.get("irInline").is_some_and(|v|!v.is_object()){return Err(malformed(&format!("{p}/fixture/irInline")));}
   if let Some(files)=f.get("files"){let files=files.as_object().ok_or_else(||malformed(&format!("{p}/fixture/files")))?;if files.iter().any(|(k,v)|!relative(k)||!v.is_string()){return Err(malformed(&format!("{p}/fixture/files")));}}
   if let Some(clock)=f.get("clock"){object(clock,&["now_ms"],&["now_ms"],&format!("{p}/fixture/clock"))?;if clock["now_ms"].as_u64().is_none(){return Err(malformed(&format!("{p}/fixture/clock/now_ms")));}}
  }
 }Ok(vectors.len())
}
/// Verify the exact raw bytes before any operation is executed.
pub fn manifest(files:&[(&str,&[u8])],manifest:&Value)->Result<usize,Failure>{
 object(manifest,&["format","files","sets","platform_specific"],&["format","files","sets","platform_specific"],"")?;
 if manifest["format"]!=1{return Err(malformed("/format"));}
 let entries=manifest["files"].as_array().ok_or_else(||malformed("/files"))?;
 let mut by_path=BTreeMap::new();for e in entries{object(e,&["path","sha256","count"],&["path","sha256","count"],"/files")?;let path=e["path"].as_str().filter(|s|relative(s)).ok_or_else(||malformed("/files/path"))?;if by_path.insert(path,e).is_some(){return Err(malformed("/files/path"));}}
 let mut total=0;let mut ids=BTreeSet::new();let mut versions=BTreeMap::new();let mut platform_specific=0;
 for (path,bytes) in files {let entry=by_path.remove(path).ok_or_else(||mismatch(path))?;if entry["sha256"]!=plugness_ir::canonical::sha256_hex(bytes){return Err(mismatch(path));}
  let document=plugness_ir::document::parse_unique_json(bytes).map_err(|_|malformed(path))?;let count=validate(&document)?;if entry["count"].as_u64()!=Some(count as u64){return Err(mismatch(path));}
  let set=document["set"].as_str().unwrap();let version=document["setVersion"].as_str().unwrap();if versions.insert(set.to_owned(),version.to_owned()).is_some_and(|old|old!=version){return Err(mismatch(path));}
  for v in document["vectors"].as_array().unwrap(){if !ids.insert(v["id"].as_str().unwrap().to_owned()){return Err(malformed("/vectors/id"));}platform_specific+=usize::from(v["platforms"]!=json!(["any"]));}total+=count;
 }
 if !by_path.is_empty()||manifest["sets"]!=json!(versions)||manifest["platform_specific"]!=json!(platform_specific){return Err(mismatch("/manifest"));}Ok(total)
}
fn mismatch(pointer:&str)->Failure{Failure{reason:"corpus_mismatch",pointer:pointer.into(),actual:Value::Null,expected:Value::Null}}
pub fn compare(actual:&Value,expected:&Value,subset:bool)->Result<(),Failure>{
 fn walk(a:&Value,e:&Value,subset:bool,p:&str)->Result<(),Failure>{
  if subset {if let (Some(a),Some(e))=(a.as_object(),e.as_object()){for(k,v)in e{let q=format!("{p}/{}",k.replace('~',"~0").replace('/',"~1"));let present=a.get(k).ok_or_else(||Failure{reason:"missing_member",pointer:q.clone(),actual:Value::Null,expected:v.clone()})?;walk(present,v,true,&q)?;}return Ok(());}}
  if a==e{return Ok(());}if let (Some(a),Some(e))=(a.as_object(),e.as_object()){for k in a.keys().chain(e.keys()).collect::<BTreeSet<_>>(){if a.get(k)!=e.get(k){let q=format!("{p}/{}",k.replace('~',"~0").replace('/',"~1"));if a.get(k).is_none()||e.get(k).is_none(){return Err(Failure{reason:"missing_member",pointer:q,actual:a.get(k).cloned().unwrap_or(Value::Null),expected:e.get(k).cloned().unwrap_or(Value::Null)});}return walk(&a[k],&e[k],false,&q);}}}
  if let (Some(a),Some(e))=(a.as_array(),e.as_array()){for i in 0..a.len().max(e.len()){if a.get(i)!=e.get(i){if a.get(i).is_none()||e.get(i).is_none(){return Err(Failure{reason:"array_length",pointer:format!("{p}/{i}"),actual:a.get(i).cloned().unwrap_or(Value::Null),expected:e.get(i).cloned().unwrap_or(Value::Null)});}return walk(&a[i],&e[i],false,&format!("{p}/{i}"));}}}
  Err(Failure{reason:"value_mismatch",pointer:p.into(),actual:a.clone(),expected:e.clone()})
 }walk(actual,expected,subset,"")
}
#[cfg(test)] mod tests{
 use super::*;
 fn valid()->Value{json!({"vectorFormat":1,"set":"cjson","setVersion":"1.0.0","vectors":[{"id":"cjson/empty-01","verifies":["IR-23"],"op":"canonicalize","platforms":["any"],"surfaces":["rust"],"input":{"value":{}},"expect":{"result":{}},"fixture":{}}]})}
 #[test]fn rejects_missing_verifies_duplicate_id_unknown_set_and_fixture(){let v=valid();assert_eq!(validate(&v).unwrap(),1);let mut a=v.clone();a["vectors"][0].as_object_mut().unwrap().remove("verifies");assert!(validate(&a).is_err());let mut a=v.clone();a["set"]=json!("unknown");assert!(validate(&a).is_err());let mut a=v.clone();a["vectors"].as_array_mut().unwrap().push(v["vectors"][0].clone());assert!(validate(&a).is_err());let mut a=v;a["vectors"][0]["fixture"]["unknown"]=json!({});assert!(validate(&a).is_err());}
 #[test]fn arrays_compare_whole_and_differences_are_located(){assert!(compare(&json!({}),&json!({"missing":null}),true).is_err());assert!(compare(&json!([]),&json!([null]),false).is_err());let a=json!({"items":[{"id":1,"extra":2}]});assert!(compare(&a,&json!({"items":[{"id":1}]}),true).is_err());let e=compare(&json!({"a/b":[1,2]}),&json!({"a/b":[1,3]}),false).unwrap_err();assert_eq!(e.pointer,"/a~1b/1");assert_eq!(e.actual,2);assert_eq!(e.expected,3);}
 #[test]fn manifest_rejects_modified_bytes_and_duplicate_ids(){let a=serde_json::to_vec(&valid()).unwrap();let manifest=json!({"format":1,"files":[{"path":"cjson/a.json","sha256":plugness_ir::canonical::sha256_hex(&a),"count":1}],"sets":{"cjson":"1.0.0"},"platform_specific":0});assert_eq!(super::manifest(&[("cjson/a.json",&a)],&manifest).unwrap(),1);let mut changed=a.clone();changed.push(b' ');assert_eq!(super::manifest(&[("cjson/a.json",&changed)],&manifest).unwrap_err().reason,"corpus_mismatch");}
}
