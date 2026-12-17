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
            let body = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
            Ok(json!({"applied":true,"body":body}))
        } else if code == 404 {
            Ok(json!({"applied":false}))
        } else {
            Err("connector_http_status")
        };
    }
    if !(200..300).contains(&code) {
        // A client error is a decision of the service, except the three that
        // say nothing about an earlier copy of the same request.
        let refused = request["write"] == true
            && (400..500).contains(&code)
            && ![408, 409, 425].contains(&code);
        return Err(if refused { "connector_http_refused" } else { "connector_http_status" });
    }
    serde_json::from_slice(&body).map_err(|_| "connector_output_invalid")
}
fn execute(root:&std::path::Path,request:&Value,timeout:Duration)->Result<(u16,Vec<u8>),&'static str>{
    let url = request["url"].as_str().ok_or("connector_invalid")?;
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.contains(['\r', '\n']) {
        return Err("bound_value_rejected");
    }
    let mut config = zeroize::Zeroizing::new(format!(
        "silent\nshow-error\nproto = \"=http,https\"\nmax-redirs = 0\nconnect-timeout = 10\nmax-time = {}\nmax-filesize = 134217728\nurl = {}\nrequest = {}\nwrite-out = \"{}\\n%{{http_connect}}\\n%{{http_code}}\"\n",
        timeout.as_secs_f64(),
        quote(url)?,
        quote(request["method"].as_str().unwrap_or("GET"))?,
        if request["describe"]==true {"\\n%{content_type}\\n%{redirect_url}"} else {""}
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
    let (exit, mut data) = super::connector_gateway::run_coded(
        &executable()?,
        &["--disable".into(), "--config".into(), "-".into()],
        root,
        &environment,
        config.as_bytes(),
        // Curl ends by itself first and says why.
        timeout + Duration::from_secs(1),
        134_217_740,
    )?;
    let mut number = || {
        let split = data.iter().rposition(|b| *b == b'\n')?;
        let line = data.split_off(split);
        std::str::from_utf8(&line[1..]).ok()?.parse::<u16>().ok()
    };
    let code = number().ok_or("connector_output_invalid")?;
    let tunnel = number().ok_or("connector_output_invalid")?;
    // Core's own proxy answers before anything reaches the service.
    let refusal = if tunnel >= 400 { tunnel } else if code >= 400 && proxy_refusal(&data) { code } else { 0 };
    match refusal {
        0 | 504 => (),
        502 if tunnel == 0 && !unreachable(&data) => (),
        502 => return Err("connector_unreachable"),
        _ => return Err("egress_denied"),
    }
    match exit {
        Some(0) => (),
        // Name, connection or TLS failed, so no request was sent.
        Some(5 | 6 | 7 | 35 | 60) => return Err("connector_unreachable"),
        Some(28) => return Err("connector_timeout"),
        _ => return Err("connector_exit"),
    }
    Ok((code, data))
}
fn proxy_refusal(body: &[u8]) -> bool {
    body.len() < 1024
        && serde_json::from_slice::<Value>(body)
            .is_ok_and(|v| v["error"] == "plugness_egress_denied")
}
fn unreachable(body: &[u8]) -> bool {
    serde_json::from_slice::<Value>(body).is_ok_and(|v| v["reason"] == "upstream_unreachable")
}
/// Native web broker transport, always explicitly proxied and never redirected.
pub(crate) fn fetch(root:&std::path::Path,url:&str,proxy:&str,timeout:Duration)->Result<Value,&'static str>{
    let page=page(root,url,proxy,timeout)?;
    Ok(json!({"status":page.status,"body":page.body}))
}
pub(crate) struct Page {
    pub status: u16,
    pub media: String,
    /// Where the answer sends the reader. It is never followed here: every
    /// address needs its own decision.
    pub redirect: Option<String>,
    pub body: String,
}
pub(crate) fn page(root:&std::path::Path,url:&str,proxy:&str,timeout:Duration)->Result<Page,&'static str>{
    let (status,mut body)=execute(root,&json!({"url":url,"method":"GET","proxy":proxy,"describe":true}),timeout)?;
    let mut line=||->Result<String,&'static str>{
        let at=body.iter().rposition(|b|*b==b'\n').ok_or("web_response_invalid")?;
        let line=String::from_utf8(body.split_off(at)[1..].to_vec()).map_err(|_|"web_response_invalid")?;
        Ok(line)
    };
    let redirect=line()?;
    let media=line()?.to_ascii_lowercase();
    if body.len()>1024*1024{return Err("web_response_limit")}
    let body=String::from_utf8(body).map_err(|_|"web_response_not_text")?;
    Ok(Page{status,media,redirect:Some(redirect).filter(|s|!s.is_empty()),body})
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
