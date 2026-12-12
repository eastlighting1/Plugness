//! Private inherited pipes carry policy reads and durable audit acknowledgments.
//! The child owns the listening socket; its death never creates a replacement
//! listener or grants permission to bypass the original proxy address.
use super::*;
use std::{
    io::{BufRead, BufReader},
    path::Path,
    sync::{Mutex, mpsc},
};
const LIMIT: usize = 1024 * 1024;
fn read(reader: &mut impl BufRead) -> Result<Value, &'static str> {
    let mut bytes = Vec::new();
    reader
        .take((LIMIT + 1) as u64)
        .read_until(b'\n', &mut bytes)
        .map_err(|_| "proxy_pipe")?;
    if bytes.is_empty() || bytes.len() > LIMIT || bytes.last() != Some(&b'\n') {
        return Err("proxy_frame");
    }
    plugness_ir::document::parse_unique_json(&bytes).map_err(|_| "proxy_frame")
}
fn write(out: &mut impl Write, value: &Value) -> Result<(), &'static str> {
    let bytes = serde_json::to_vec(value).map_err(|_| "proxy_frame")?;
    if bytes.len() > LIMIT {
        return Err("proxy_frame");
    }
    out.write_all(&bytes)
        .and_then(|_| out.write_all(b"\n"))
        .and_then(|_| out.flush())
        .map_err(|_| "proxy_pipe")
}
fn document(p: &Policy) -> Value {
    json!({"web":p.web,"revision":p.revision,"allow":p.allow,"allow_ip":p.allow_ip.iter().map(|v|format!("{}/{}",v.address,v.prefix)).collect::<Vec<_>>(),"ports":p.ports,"max_response_bytes":p.max_bytes})
}
fn policy(v: &Value) -> Result<Policy, &'static str> {
    if v["allow"]
        .as_array()
        .is_none_or(|a| a.iter().any(|v| !v.is_string()))
        || v["allow_ip"]
            .as_array()
            .is_none_or(|a| a.iter().any(|v| !v.is_string()))
        || v["ports"].as_array().is_none_or(|a| {
            a.iter()
                .any(|v| v.as_u64().is_none_or(|n| n == 0 || n > 65535))
        })
        || v["max_response_bytes"].as_u64().is_none()
    {
        return Err("proxy_policy");
    }
    Policy::from_spec(
        v["web"].as_bool().ok_or("proxy_policy")?,
        v,
        v["revision"].as_u64().ok_or("proxy_policy")?,
    )
}
impl Proxy {
    /// The executable is the trusted core binary, not a shell or an agent's
    /// command. Its child inherits only platform startup variables and pipes.
    pub fn start_process(
        executable: &Path,
        start: Policy,
        context: Arc<dyn Context>,
    ) -> Result<Self, &'static str> {
        let broker_start=start.clone();let broker_context=context.clone();
        let cwd = executable.parent().ok_or("proxy_executable")?;
        let environment = ["SystemRoot", "WINDIR", "PATH", "TEMP", "TMP"]
            .iter()
            .filter_map(|k| std::env::var_os(k).map(|v| ((*k).into(), v)))
            .collect::<Vec<_>>();
        let mut child = plugness_platform::ContainedChild::spawn_with_args(
            executable,
            &["--internal-egress-worker".into()],
            cwd,
            &environment,
        )
        .map_err(|_| "proxy_spawn")?;
        let mut input = child.stdin.take().ok_or("proxy_pipe")?;
        let output = child.stdout.take().ok_or("proxy_pipe")?;
        // Worker diagnostics must never block an inherited stderr pipe.
        drop(child.stderr.take());
        if write(&mut input, &json!({"start":document(&start)})).is_err() {
            let _ = child.kill();
            return Err("proxy_pipe");
        }
        let stop = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let (s, a) = (stop.clone(), alive.clone());
        let (sender, receiver) = mpsc::sync_channel(1);
        let child = Arc::new(Mutex::new(child));
        let guard = child.clone();
        let worker=match thread::Builder::new().name("egress-supervisor".into()).spawn(move||{
            let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<(),&'static str>{
                let mut output=BufReader::new(output);
                let ready=read(&mut output)?;
                let address:SocketAddr=ready["address"].as_str().ok_or("proxy_ready")?.parse().map_err(|_|"proxy_ready")?;
                let token=ready["token"].as_str().filter(|v|v.len()==32&&v.bytes().all(|b|b.is_ascii_hexdigit())).ok_or("proxy_ready")?.to_owned();
                if !address.ip().is_loopback()||address.port()==0{return Err("proxy_ready");}
                sender.send((address,token)).map_err(|_|"proxy_ready")?;
                while !s.load(Ordering::Acquire){
                    let request=read(&mut output)?;
                    let response=match request["operation"].as_str(){
                        Some("live")=>context.live().map(|p|document(&p)),
                        Some("audit")=>context.audit(request["record"].clone()).map(|_|Value::Null),
                        _=>Err("proxy_operation"),
                    };
                    let value=match response{Ok(v)=>json!({"result":v}),Err(reason)=>json!({"error":reason})};
                    write(&mut input,&value)?;
                }
                Ok(())
            }));
            a.store(false,Ordering::Release);
            if let Ok(mut child)=guard.lock(){let _=child.kill();}
            if !s.load(Ordering::Acquire){let _=context.audit(json!({"type":"egress_down","reason":if result.is_err(){"supervisor_panicked"}else{"proxy_process_stopped"}}));}
        }){Ok(w)=>w,Err(_)=>{if let Ok(mut c)=child.lock(){let _=c.kill();}return Err("proxy_supervisor");}};
        let mut proxy = Self {
            broker_start,broker_context,broker_scope:None,
            address: SocketAddr::from(([127, 0, 0, 1], 0)),
            token: String::new(),
            stop,
            alive,
            worker: Some(worker),
            process: Some(child),
        };
        let (address, token) = receiver
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "proxy_ready_timeout")?;
        proxy.address = address;
        proxy.token = token;
        Ok(proxy)
    }
}
struct PipeContext {
    requests: Mutex<mpsc::Receiver<Value>>,
}
impl PipeContext {
    fn call(&self, request: Value) -> Result<Value, &'static str> {
        let incoming = self.requests.lock().map_err(|_| "proxy_pipe")?;
        write(&mut std::io::stdout().lock(), &request)?;
        let response = match incoming.recv_timeout(Duration::from_secs(2)) {
            Ok(v) => v,
            Err(_) => std::process::exit(1),
        };
        if response.get("error").is_some() {
            return Err("proxy_owner_rejected");
        }
        response.get("result").cloned().ok_or("proxy_frame")
    }
}
impl Context for PipeContext {
    fn live(&self) -> Result<Policy, &'static str> {
        policy(&self.call(json!({"operation":"live"}))?)
    }
    fn audit(&self, record: Value) -> Result<(), &'static str> {
        self.call(json!({"operation":"audit","record":record}))
            .map(|_| ())
    }
}
/// Only the core's private worker entry point calls this. No credentials or
/// policy file is accepted on argv; EOF from the owner terminates the worker.
pub fn worker_main() -> Result<(), &'static str> {
    let mut input = BufReader::new(std::io::stdin());
    let init = read(&mut input)?;
    let start = policy(&init["start"])?;
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("proxy-owner-pipe".into())
        .spawn(move || {
            loop {
                match read(&mut input) {
                    Ok(v) => {
                        if sender.send(v).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            // The owner's pipe is also the lifetime boundary on platforms where
            // the process group alone cannot react to abrupt owner death.
            std::process::exit(1);
        })
        .map_err(|_| "proxy_pipe")?;
    let proxy = Proxy::start(
        start,
        Arc::new(PipeContext {
            requests: Mutex::new(receiver),
        }),
    )?;
    write(
        &mut std::io::stdout().lock(),
        &json!({"address":proxy.address.to_string(),"token":proxy.token}),
    )?;
    while proxy.is_alive() {
        thread::sleep(Duration::from_millis(25));
    }
    Err("proxy_worker_stopped")
}
