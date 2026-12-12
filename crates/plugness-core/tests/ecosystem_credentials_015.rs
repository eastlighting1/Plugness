//! Actual Connector HTTP effects with synthetic per-call broker rotation.
//! The injected Context is not a real vendor host or the session's Live reader.
use plugness_core::{connector_gateway::{Context,Gateway,Reservation},credential_broker::{Broker,SecretStore}};
use serde_json::{json,Value};
use std::{io::{Read,Write},net::TcpListener,path::PathBuf,sync::{Arc,Mutex},time::Duration};
struct Backend(Arc<Mutex<String>>);
impl SecretStore for Backend{fn get(&mut self,name:&str)->Result<zeroize::Zeroizing<String>,&'static str>{if name!="key"{return Err("secret_unavailable")}Ok(zeroize::Zeroizing::new(self.0.lock().unwrap().clone()))}fn list(&self)->Result<Vec<String>,&'static str>{Ok(vec!["key".into()])}}
struct C{root:PathBuf,broker:Broker,events:Vec<Value>,live:Value}
impl Context for C{
 fn authorize(&mut self,tool:&str,_:&Value)->Result<(),&'static str>{if tool=="service__read"{Ok(())}else{Err("policy_denied")}}
 fn live(&mut self,_:&str,_:&str)->Result<Value,&'static str>{Ok(self.live.clone())}
 fn audit(&mut self,v:Value)->Result<(),&'static str>{self.events.push(v);Ok(())}
 fn secret(&mut self,reference:&Value)->Result<zeroize::Zeroizing<String>,&'static str>{let credentials=self.broker.resolve("service",|name|{self.events.push(json!({"type":"secret_use","name":name}));Ok(())})?;credentials.with_value(reference.as_str().ok_or("secret_not_mapped")?,|s|zeroize::Zeroizing::new(s.into()))}
 fn shield(&mut self,_:&str,value:Value)->Result<Value,&'static str>{let credentials=self.broker.resolve("service",|_|Ok(()))?;credentials.mask(&value)}
 fn reserve(&mut self,_:&str,_:&str)->Result<Reservation,&'static str>{Err("read_only")}
 fn complete(&mut self,_:&str,_:&str,_:&Value)->Result<(),&'static str>{Err("read_only")}
 fn reconcile(&mut self,_:&str)->Result<(),&'static str>{Err("read_only")}
 fn reconciled(&mut self)->Result<(),&'static str>{Ok(())}
 fn http(&mut self,request:&Value,timeout:Duration)->Result<Value,&'static str>{let mut request=request.clone();request["proxy"]=json!("");plugness_core::connector_http::request(&self.root,&request,timeout)}
}
#[test]
fn eco015_fixed_connector_authenticates_rotated_secret_without_output_or_audit_leak(){
 let root=std::env::temp_dir().join(format!("ecosystem-credentials-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));std::fs::create_dir_all(&root).unwrap();
 let listener=TcpListener::bind("127.0.0.1:0").unwrap();listener.set_nonblocking(true).unwrap();let port=listener.local_addr().unwrap().port();
 let worker=std::thread::spawn(move||{let mut versions=vec![];for expected in ["synthetic-v1-credential","synthetic-v2-credential"]{let deadline=std::time::Instant::now()+Duration::from_secs(15);let mut stream=loop{match listener.accept(){Ok((s,_))=>break s,Err(e)if e.kind()==std::io::ErrorKind::WouldBlock=>{assert!(std::time::Instant::now()<deadline,"expected local Connector call");std::thread::sleep(Duration::from_millis(5))},Err(e)=>panic!("{e}")}};stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();let mut head=vec![];while !head.ends_with(b"\r\n\r\n"){let mut b=[0];stream.read_exact(&mut b).unwrap();head.push(b[0]);}let head=String::from_utf8(head).unwrap();assert!(head.contains(&format!("Authorization: Bearer {expected}")));assert!(head.starts_with("GET /fixed HTTP/1.1"));versions.push(expected.to_string());let body=json!({"ok":true,"hidden":expected}).to_string();write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();}versions});
 let secret=Arc::new(Mutex::new("synthetic-v1-credential".to_owned()));let broker=Broker::new(Box::new(Backend(secret.clone())),&json!({"service":["secret://key"]})).unwrap();let mut context=C{root:root.clone(),broker,events:vec![],live:json!({})};assert!(context.broker.resolve("unauthorized",|_|Ok(())).is_err());
 let spec=plugness_ir::schema::normalize_spec("Connector","service",&json!({"type":"http","base_url":format!("http://127.0.0.1:{port}"),"auth":{"scheme":"bearer","secret":"secret://key"},"tools":[{"name":"read","description":"fixed local endpoint","input":{"type":"object","properties":{}},"path":"/fixed","returns":["ok"],"max_bytes":1024}]}),&Value::Null).unwrap().value;
 let gateway=Gateway::load(&root,&json!({"kind":"Connector","name":"service","spec":spec})).unwrap();
 assert!(gateway.call("read",&json!({"url":"http://arbitrary.invalid"}),&mut context).is_err());
 let first=gateway.call("read",&json!({}),&mut context).unwrap();assert!(first.to_string().contains("true"));assert!(!first.to_string().contains("synthetic"));
 *secret.lock().unwrap()="synthetic-v2-credential".into();context.live=json!({"returns":[]});let second=gateway.call("read",&json!({}),&mut context).unwrap();assert!(!second.to_string().contains("synthetic"));assert!(!second.to_string().contains("true"));
 assert_eq!(worker.join().unwrap().len(),2);let audit=serde_json::to_string(&context.events).unwrap();assert!(!audit.contains("synthetic-v1"));assert!(!audit.contains("synthetic-v2"));assert_eq!(context.events.iter().filter(|v|v["type"]=="secret_use").count(),2);
 std::fs::remove_dir_all(root).unwrap();
}
