//! Bounded native TLS HTTP executor. Curl uses the platform's certificate roots.
//! Configuration (including credential headers) is supplied on stdin, never argv.
use serde_json::{Value, json};
use std::{path::PathBuf, time::Duration};
pub fn executable() -> Result<PathBuf, &'static str> {
    #[cfg(windows)]
    let path = PathBuf::from(std::env::var_os("SystemRoot").ok_or("http_transport_unavailable")?)
        .join("System32/curl.exe");
    #[cfg(not(windows))]
    let path = PathBuf::from("/usr/bin/curl");
    if !path.is_file() {
        return Err("http_transport_unavailable");
    }
    Ok(path)
}
fn quote(s: &str) -> Result<String, &'static str> {
    if s.contains('\0') {
        return Err("bound_value_rejected");
    }
    Ok(format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    ))
}
pub fn request(
    root: &std::path::Path,
    request: &Value,
    timeout: Duration,
) -> Result<Value, &'static str> {
    let (code,body)=execute(root,request,timeout)?;
    if request["status_probe"] == true {
        return if (200..300).contains(&code) {
            Ok(json!({"applied":true}))
        } else if code == 404 {
            Ok(json!({"applied":false}))
        } else {
            Err("connector_http_status")
        };
    }
    if !(200..300).contains(&code) {
        return Err("connector_http_status");
    }
    serde_json::from_slice(&body).map_err(|_| "connector_output_invalid")
}
fn execute(root:&std::path::Path,request:&Value,timeout:Duration)->Result<(u16,Vec<u8>),&'static str>{
    let url = request["url"].as_str().ok_or("connector_invalid")?;
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.contains(['\r', '\n']) {
        return Err("bound_value_rejected");
    }
    let mut config = zeroize::Zeroizing::new(format!(
        "silent\nshow-error\nproto = \"=http,https\"\nmax-redirs = 0\nconnect-timeout = 10\nmax-time = {}\nmax-filesize = 134217728\nurl = {}\nrequest = {}\nwrite-out = \"\\n%{{http_code}}\"\n",
        timeout.as_secs_f64(),
        quote(url)?,
        quote(request["method"].as_str().unwrap_or("GET"))?
    ));
    // A private connector's fixed endpoint is explicitly privileged; Web clients use the proxy.
    config.push_str(&format!(
        "proxy = {}\n",
        quote(request["proxy"].as_str().ok_or("egress_missing")?)?
    ));
    if let Some(headers) = request["headers"].as_object() {
        for (k, v) in headers {
            let v = v.as_str().ok_or("connector_invalid")?;
            if k.contains(['\r', '\n', ':']) || v.contains(['\r', '\n']) {
                return Err("bound_value_rejected");
            }
            config.push_str(&format!("header = {}\n", quote(&format!("{k}: {v}"))?));
        }
    }
    if !request["body"].is_null() {
        config.push_str("header = \"Content-Type: application/json\"\n");
        config.push_str(&format!(
            "data-binary = {}\n",
            quote(&request["body"].to_string())?
        ));
    }
    #[cfg(windows)]
    let environment: Vec<_> = std::env::var_os("SystemRoot")
        .map(|value| ("SystemRoot".into(), value))
        .into_iter()
        .collect();
    #[cfg(not(windows))]
    let environment = Vec::new();
    let data = super::connector_gateway::run(
        &executable()?,
        &["--disable".into(), "--config".into(), "-".into()],
        root,
        &environment,
        config.as_bytes(),
        timeout,
        134_217_732,
    )?;
    let split = data
        .iter()
        .rposition(|b| *b == b'\n')
        .ok_or("connector_output_invalid")?;
    let code = std::str::from_utf8(&data[split + 1..])
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or("connector_output_invalid")?;
    Ok((code,data[..split].to_vec()))
}
/// Native web broker transport, always explicitly proxied and never redirected.
pub(crate) fn fetch(root:&std::path::Path,url:&str,proxy:&str,timeout:Duration)->Result<Value,&'static str>{
    let (status,body)=execute(root,&json!({"url":url,"method":"GET","proxy":proxy}),timeout)?;
    if body.len()>1024*1024{return Err("web_response_limit")}
    let body=String::from_utf8(body).map_err(|_|"web_response_not_text")?;
    Ok(json!({"status":status,"body":body}))
}
pub fn evidence() -> Result<Value, &'static str> {
    let path = executable()?;
    let bytes = std::fs::read(&path).map_err(|_| "http_transport_unavailable")?;
    Ok(
        json!({"transport":"curl","executable":path,"sha256":plugness_ir::canonical::sha256_hex(&bytes),"redirects":false,"tls_verification":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::Arc,
    };
    struct C(crate::egress_runtime::Policy);
    impl crate::egress_runtime::Context for C {
        fn live(&self) -> Result<crate::egress_runtime::Policy, &'static str> {
            Ok(self.0.clone())
        }
        fn audit(&self, _: Value) -> Result<(), &'static str> {
            Ok(())
        }
    }
    #[test]
    fn actual_curl_http_through_authenticated_proxy() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let worker = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut header = Vec::new();
            let mut b = [0];
            while !header.ends_with(b"\r\n\r\n") {
                s.read_exact(&mut b).unwrap();
                header.push(b[0]);
            }
            let header = String::from_utf8(header).unwrap();
            assert!(
                header
                    .to_ascii_lowercase()
                    .contains("authorization: bearer fixture-token")
            );
            assert!(!header.to_ascii_lowercase().contains("proxy-authorization"));
            s.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\n{\"id\":7}",
            )
            .unwrap();
        });
        let policy = crate::egress_runtime::Policy {
            web: true,
            allow: vec![],
            allow_ip: vec!["127.0.0.1".parse().unwrap()],
            ports: vec![port],
            max_bytes: 1024,
            revision: 0,
        };
        let proxy =
            crate::egress_runtime::Proxy::start(policy.clone(), Arc::new(C(policy))).unwrap();
        let v=request(&std::env::current_dir().unwrap(),&json!({"url":format!("http://127.0.0.1:{port}/resource"),"proxy":proxy.environment()[0].1,"method":"GET","headers":{"Authorization":"Bearer fixture-token"}}),Duration::from_secs(15)).unwrap();
        assert_eq!(v, json!({"id":7}));
        worker.join().unwrap();
    }
}
