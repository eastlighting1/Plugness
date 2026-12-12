//! Test-support only: real native fake child, production Codex transport.
//! Inventory is a fixture observation, never a production vendor wire method.
//! Sandboxed children use a diskless notification and never write trace files.
use crate::{
    codex_handshake,
    codex_process::{Limits, Poll, Process},
    session_driver::{Driver, Error, HostEvent, StartContext},
};
use plugness_ir::{
    codex_connection::{Connection, Event},
    codex_wire::{Message,Id},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};
pub struct NativeFakeDriver {
    binary: PathBuf,
    script: PathBuf,
    output: PathBuf,
    process: Option<Process>,
    connection: Connection,
    queued: VecDeque<Event>,
    thread: String,
    turn: Option<String>,
    final_output: Option<Value>,
    network_environment: Vec<(String, String)>,
    recovery_token:Option<String>,
    sandbox:Option<Box<dyn crate::output_check_command::Sandbox>>,
    pending_web:Option<(String,Id,Value)>,
}
pub struct PendingActualInvocation{id:String,input:Value}
impl PendingActualInvocation{
    pub fn id(&self)->&str{&self.id}
    pub fn tool(&self)->&str{"WebFetch"}
    pub fn input(&self)->&Value{&self.input}
}
fn fail(reason: &'static str) -> Error {
    Error { reason }
}
impl NativeFakeDriver {
    pub fn new(binary: PathBuf, script: PathBuf, output: PathBuf) -> Self {
        Self {
            binary,
            script,
            output,
            process: None,
            connection: Connection::new(),
            queued: VecDeque::new(),
            thread: String::new(),
            turn: None,
            final_output: None,
            network_environment: Vec::new(),
            recovery_token:None,
            sandbox:None,
            pending_web:None,
        }
    }
    pub fn with_sandbox(mut self,sandbox:Box<dyn crate::output_check_command::Sandbox>)->Self{
        self.sandbox=Some(sandbox);self
    }
    pub fn sandbox_child(&self)->Option<std::sync::Arc<std::sync::Mutex<plugness_platform::ContainedChild>>>{
        self.process.as_ref().and_then(Process::sandbox_child)
    }
    pub fn host_session_id(&self)->Option<&str>{if self.thread.is_empty(){None}else{Some(&self.thread)}}
    fn web_event(&mut self,id:&str,ack:bool)->Result<Event,Error>{
        let matches=|event:&Event|match event{
            Event::Notification{method,params,..} if ack=>method=="fixture/webFetchResult"&&params.as_ref().is_some_and(|v|v["id"]==id),
            Event::ServerRequest{method,params,..} if !ack=>method=="fixture/webFetch"&&params.as_ref().is_some_and(|v|v["id"]==id),
            _=>false,
        };
        let deadline=Instant::now()+Duration::from_secs(3);
        loop{
            if let Some(index)=self.queued.iter().position(&matches){return Ok(self.queued.remove(index).unwrap())}
            let left=deadline.checked_duration_since(Instant::now()).filter(|v|!v.is_zero()).ok_or_else(||fail("web_fixture_timeout"))?;
            let event=match self.process.as_mut().ok_or_else(||fail("host_not_started"))?.poll(left).map_err(|_|fail("fake_receive"))?{
                Poll::Idle=>return Err(fail("web_fixture_timeout")),Poll::Closed=>return Err(fail("host_exited")),
                Poll::Message(message)=>self.connection.receive(*message).map_err(|_|fail("fake_protocol"))?,
            };
            if matches(&event){return Ok(event)}
            if self.queued.len()>=4096{return Err(fail("fake_event_limit"))}self.queued.push_back(event);
        }
    }
    /// Requests an actual native child dispatch. Nothing performs network I/O
    /// until the caller supplies a broker result after its committed decision.
    pub fn request_web_fetch(&mut self,id:&str,input:&Value)->Result<PendingActualInvocation,Error>{
        if self.pending_web.is_some()||id.is_empty()||id.len()>128||id.chars().any(char::is_control)||!input.is_object(){return Err(fail("web_fixture_request"))}
        if self.sandbox.is_none(){return Err(fail("web_fixture_sandbox_required"))}
        let reply=self.request("fixture/webFetch/start",json!({"id":id,"input":input}))?;
        if reply["id"]!=id{return Err(fail("web_fixture_identity"))}
        let Event::ServerRequest{id:wire_id,params,..}=self.web_event(id,false)? else{return Err(fail("web_fixture_protocol"))};
        let value=params.ok_or_else(||fail("web_fixture_protocol"))?;
        if value["id"]!=id||value["tool"]!="WebFetch"||value["input"]!=*input{return Err(fail("web_fixture_identity"))}
        self.pending_web=Some((id.into(),wire_id,input.clone()));
        Ok(PendingActualInvocation{id:id.into(),input:input.clone()})
    }
    pub fn complete_web_fetch(&mut self,id:&str,result:&Value)->Result<(),Error>{self.finish_web_fetch(id,result)}
    pub fn deny_web_fetch(&mut self,id:&str)->Result<(),Error>{self.finish_web_fetch(id,&json!({"denied":true}))}
    fn finish_web_fetch(&mut self,id:&str,result:&Value)->Result<(),Error>{
        if self.pending_web.as_ref().is_none_or(|p|p.0!=id){return Err(fail("web_fixture_not_pending"))}
        let (_,wire_id,input)=self.pending_web.take().unwrap();
        self.process.as_mut().ok_or_else(||fail("host_not_started"))?.send(&Message::Response{id:wire_id,result:Ok(result.clone()),extra:Default::default()}).map_err(|_|fail("fake_send"))?;
        let Event::Notification{params,..}=self.web_event(id,true)? else{return Err(fail("web_fixture_protocol"))};
        let ack=params.ok_or_else(||fail("web_fixture_protocol"))?;
        if ack["id"]!=id||ack["input"]!=input||ack["result"]!=*result||ack["transport"]!="core-broker"||ack["direct_network"]!=false{return Err(fail("web_fixture_delivery_mismatch"))}Ok(())
    }
    fn diskless_inventory(&mut self,timeout:Duration)->Result<BTreeSet<String>,Error>{
        let deadline=Instant::now()+timeout;
        loop{
            let found=self.queued.iter().position(|event|matches!(event,Event::Notification{method,..} if method=="fixture/inventory"));
            let event=if let Some(index)=found{self.queued.remove(index).unwrap()}else{
                let left=deadline.checked_duration_since(Instant::now()).filter(|v|!v.is_zero()).ok_or_else(||fail("tool_list_timeout"))?;
                match self.process.as_mut().ok_or_else(||fail("host_not_started"))?.poll(left).map_err(|_|fail("fake_receive"))?{
                    Poll::Idle=>return Err(fail("tool_list_timeout")),Poll::Closed=>return Err(fail("host_exited")),
                    Poll::Message(message)=>self.connection.receive(*message).map_err(|_|fail("fake_protocol"))?,
                }
            };
            match event{
                Event::Notification{method,params,..} if method=="fixture/inventory"=>{
                    let params=params.ok_or_else(||fail("tool_list_invalid"))?;
                    if params.as_object().is_none_or(|p|p.len()!=2)||params["threadId"]!=self.thread{return Err(fail("tool_list_identity_mismatch"))}
                    let values=params["tools"].as_array().filter(|a|a.len()<=4096).ok_or_else(||fail("tool_list_invalid"))?;
                    let mut tools=BTreeSet::new();
                    for value in values{
                        let name=value.as_str().filter(|v|!v.is_empty()&&v.len()<=256&&!v.chars().any(char::is_control)).ok_or_else(||fail("tool_list_invalid"))?;
                        if !tools.insert(name.to_owned()){return Err(fail("tool_list_invalid"))}
                    }
                    return Ok(tools)
                }
                other=>{if self.queued.len()>=4096{return Err(fail("fake_event_limit"))}self.queued.push_back(other);}
            }
        }
    }
    fn request(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        let message = self
            .connection
            .request(method, Some(params))
            .map_err(|_| fail("fake_protocol"))?;
        let id = match &message {
            Message::Request { id, .. } => id.clone(),
            _ => unreachable!(),
        };
        let process = self
            .process
            .as_mut()
            .ok_or_else(|| fail("host_not_started"))?;
        process.send(&message).map_err(|_| fail("fake_send"))?;
        let start = Instant::now();
        loop {
            let remaining = Duration::from_secs(3)
                .checked_sub(start.elapsed())
                .ok_or_else(|| fail("fake_request_timeout"))?;
            let message = process
                .receive(remaining)
                .map_err(|_| fail("fake_receive"))?
                .ok_or_else(|| fail("host_exited"))?;
            let event = self
                .connection
                .receive(message)
                .map_err(|_| fail("fake_protocol"))?;
            match event {
                Event::Response {
                    id: got, result, ..
                } if got == id => return result.map_err(|_| fail("fake_remote_error")),
                other => self.queued.push_back(other),
            }
        }
    }
}
impl Driver for NativeFakeDriver {
    fn configure_recovery(&mut self,token:&str)->Result<bool,Error>{if self.process.is_some()||token.len()!=64||!token.bytes().all(|b|b.is_ascii_hexdigit()){return Err(fail("invalid_recovery_token"))}self.recovery_token=Some(token.into());Ok(true)}
    fn recovery_identity(
        &self,
    ) -> Result<Option<plugness_platform::process_identity::Identity>, Error> {
        self.process
            .as_ref()
            .ok_or_else(|| fail("host_not_started"))?
            .recovery_identity()
            .map_err(|_| fail("host_identity_unavailable"))
    }
    fn configure_network(&mut self, environment: &[(String, String)]) -> Result<(), Error> {
        if self.process.is_some() {
            return Err(fail("host_already_started"));
        }
        self.network_environment = environment.to_vec();
        Ok(())
    }
    fn start(&mut self, context: &StartContext<'_>) -> Result<u32, Error> {
        if self.process.is_some() {
            return Err(fail("host_already_started"));
        }
        if self.sandbox.is_none(){
            fs::create_dir_all(&self.output).map_err(|_| fail("fake_output"))?;
            if self.output.join("loaded-tools.json").exists() {
                return Err(fail("stale_tool_observation"));
            }
        }
        let mut command = Command::new(&self.binary);
        command
            .arg("app-server")
            .current_dir(context.workcell)
            .env("PLUGNESS_FAKE_SCRIPT", &self.script)
            .env("CODEX_HOME", context.host_directory);
        if self.sandbox.is_some(){command.env("PLUGNESS_FAKE_DISKLESS","1");}
        else{command.env("PLUGNESS_FAKE_OUTPUT",&self.output);}
        command.envs(self.network_environment.iter().map(|(k, v)| (k, v)));
        if let Some(token)=&self.recovery_token{command.env("PLUGNESS_PROCESS_GROUP_TOKEN",token);}
        for key in ["SystemRoot", "PATH", "TMP", "TEMP"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let arguments = command.get_args().map(|a| a.to_owned()).collect::<Vec<_>>();
        let environment = command
            .get_envs()
            .filter_map(|(k, v)| v.map(|v| (k.to_owned(), v.to_owned())))
            .collect::<Vec<_>>();
        let mut process = if let Some(sandbox)=self.sandbox.as_mut(){
            Process::spawn_with_sandbox(&self.binary,&arguments,context.workcell,&environment,Limits::default(),sandbox.as_mut())
        }else{
            Process::spawn_contained(&self.binary,&arguments,context.workcell,&environment,Limits::default())
        }
        .map_err(|_| fail("host_start_failed"))?;
        codex_handshake::initialize(
            &mut process,
            &mut self.connection,
            "plugness-test",
            env!("CARGO_PKG_VERSION"),
            Duration::from_secs(3),
        )
        .map_err(|_| fail("host_handshake_failed"))?;
        let pid = process.child_id();
        self.process = Some(process);
        let result = self.request(
            if context.resume_session.is_some() {
                "thread/resume"
            } else {
                "thread/start"
            },
            json!({"threadId":context.resume_session,"cwd":context.workcell}),
        )?;
        self.thread = result["thread"]["id"]
            .as_str()
            .ok_or_else(|| fail("thread_id_missing"))?
            .into();
        Ok(pid)
    }
    fn loaded_tools(&mut self, timeout: Duration) -> Result<BTreeSet<String>, Error> {
        if self.sandbox.is_some(){return self.diskless_inventory(timeout);}
        let start = Instant::now();
        loop {
            match fs::read(self.output.join("loaded-tools.json")) {
                Ok(bytes) => {
                    let value: Value =
                        serde_json::from_slice(&bytes).map_err(|_| fail("tool_list_invalid"))?;
                    let values = value.as_array().ok_or_else(|| fail("tool_list_invalid"))?;
                    let mut tools = BTreeSet::new();
                    for value in values {
                        let name = value.as_str().ok_or_else(|| fail("tool_list_invalid"))?;
                        if !tools.insert(name.to_owned()) {
                            return Err(fail("tool_list_invalid"));
                        }
                    }
                    return Ok(tools);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(fail("tool_list_invalid")),
            };
            if start.elapsed() >= timeout {
                return Err(fail("tool_list_timeout"));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn inject(&mut self, block: &str) -> Result<(), Error> {
        let input = json!([{"type":"text","text":block}]);
        if let Some(turn) = self.turn.clone() {
            self.request(
                "turn/steer",
                json!({"threadId":self.thread,"expectedTurnId":turn,"input":input}),
            )?;
        } else {
            let result =
                self.request("turn/start", json!({"threadId":self.thread,"input":input}))?;
            self.turn = Some(
                result["turn"]["id"]
                    .as_str()
                    .ok_or_else(|| fail("turn_id_missing"))?
                    .into(),
            );
        }
        Ok(())
    }
    fn next(&mut self, timeout: Duration) -> Result<HostEvent, Error> {
        let start = Instant::now();
        loop {
            let event = if let Some(event) = self.queued.pop_front() {
                event
            } else {
                let remaining = timeout
                    .checked_sub(start.elapsed())
                    .unwrap_or(Duration::ZERO);
                match self
                    .process
                    .as_mut()
                    .ok_or_else(|| fail("host_not_started"))?
                    .poll(remaining)
                    .map_err(|_| fail("fake_receive"))?
                {
                    Poll::Idle => return Ok(HostEvent::Idle),
                    Poll::Closed => return Ok(HostEvent::Exited),
                    Poll::Message(message) => self
                        .connection
                        .receive(*message)
                        .map_err(|_| fail("fake_protocol"))?,
                }
            };
            match event {
                Event::ServerRequest { id, .. } => {
                    self.process
                        .as_mut()
                        .unwrap()
                        .send(&Message::Response {
                            id,
                            result: Ok(json!({"decision":"decline"})),
                            extra: Default::default(),
                        })
                        .map_err(|_| fail("fake_send"))?;
                }
                Event::Notification { method, params, .. } => {
                    let params = params.unwrap_or(Value::Null);
                    match method.as_str() {
                        "thread/compacted" => return Ok(HostEvent::Compacted),
                        "item/completed" if params["item"]["type"] == "agentMessage" => {
                            let text = params["item"]["text"].as_str().unwrap_or("");
                            self.final_output = Some(
                                serde_json::from_str(text).unwrap_or_else(|_| json!({"text":text})),
                            );
                        }
                        "turn/completed" => {
                            self.turn = None;
                            if params["turn"]["status"] != "completed" {
                                return Err(fail("turn_not_completed"));
                            }
                            let output = self
                                .final_output
                                .take()
                                .ok_or_else(|| fail("missing_final_output"))?;
                            return Ok(HostEvent::Submitted {
                                summary: output.to_string(),
                                output,
                            });
                        }
                        "error" => return Err(fail("host_error")),
                        _ => {}
                    }
                }
                _ => {}
            }
            if start.elapsed() >= timeout {
                return Ok(HostEvent::Idle);
            }
        }
    }
    fn stop(&mut self) -> Result<(), Error> {
        self.connection.close();
        if let Some(mut process) = self.process.take() {
            process.close().map_err(|_| fail("host_stop_failed"))?;
            if !process.reaped() {
                return Err(fail("host_not_reaped"));
            }
        }
        Ok(())
    }
}
impl Drop for NativeFakeDriver {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
