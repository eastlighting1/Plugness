//! Opt-in OTLP protobuf exporter. Pending rows survive collector/transport failure.
use crate::sqlite_store::Store;
use plugness_types::DomainId;
use rusqlite::params;
use serde_json::Value;
use std::{ffi::OsString, io::Write, path::Path, time::Duration};
type Result<T> = std::result::Result<T, &'static str>;
fn var(mut n: u64, out: &mut Vec<u8>) {
    while n >= 128 {
        out.push((n as u8) | 128);
        n >>= 7;
    }
    out.push(n as u8);
}
fn field(n: u64, bytes: &[u8], out: &mut Vec<u8>) {
    var(n * 8 + 2, out);
    var(bytes.len() as u64, out);
    out.extend(bytes);
}
fn number(n: u64, value: u64, out: &mut Vec<u8>) {
    var(n * 8, out);
    var(value, out);
}
fn fixed(n: u64, value: u64, out: &mut Vec<u8>) {
    var(n * 8 + 1, out);
    out.extend(value.to_le_bytes());
}
fn attr(key: &str, value: &Value) -> Vec<u8> {
    let mut a = vec![];
    field(1, key.as_bytes(), &mut a);
    let mut v = vec![];
    match value {
        Value::Bool(b) => number(2, u64::from(*b), &mut v),
        _ => field(1, value.as_str().unwrap_or("").as_bytes(), &mut v),
    }
    field(2, &v, &mut a);
    a
}
pub fn encode(points: &[Value]) -> Vec<u8> {
    let mut request = vec![];
    let mut info = vec![];
    field(1, b"plugness", &mut info);
    field(2, env!("CARGO_PKG_VERSION").as_bytes(), &mut info);
    for p in points {
        let mut scope = vec![];
        field(1, &info, &mut scope);
        let mut metric = vec![];
        field(1, p["name"].as_str().unwrap_or("").as_bytes(), &mut metric);
        field(3, p["unit"].as_str().unwrap_or("").as_bytes(), &mut metric);
        let kind = crate::watch::CATALOG
            .iter()
            .find(|(n, _, _)| p["name"] == *n)
            .map(|(_, _, k)| *k)
            .unwrap_or("gauge");
        let mut point = vec![];
        let attr_field = if kind == "histogram" { 9 } else { 7 };
        if let Some(labels) = p["labels"].as_object() {
            for (k, v) in labels {
                field(attr_field, &attr(k, v), &mut point);
            }
        }
        if p["estimated"] == true {
            field(
                attr_field,
                &attr("estimated", &Value::Bool(true)),
                &mut point,
            );
        }
        fixed(
            3,
            (p["time"].as_i64().unwrap_or(0).max(0) as u64).saturating_mul(1_000_000),
            &mut point,
        );
        let mut data = vec![];
        if kind == "histogram" {
            fixed(4, 1, &mut point);
            fixed(
                5,
                (p["value"].as_i64().unwrap_or(0) as f64).to_bits(),
                &mut point,
            );
            field(6, &1u64.to_le_bytes(), &mut point);
            field(1, &point, &mut data);
            number(2, 1, &mut data);
            field(9, &data, &mut metric);
        } else {
            fixed(6, p["value"].as_i64().unwrap_or(0) as u64, &mut point);
            field(1, &point, &mut data);
            if kind == "counter" {
                number(2, 1, &mut data);
                number(3, 1, &mut data);
                field(7, &data, &mut metric);
            } else {
                field(5, &data, &mut metric);
            }
        }
        field(2, &metric, &mut scope);
        let mut resource = vec![];
        field(
            1,
            &attr("service.name", &Value::String("plugness".into())),
            &mut resource,
        );
        for key in ["domain", "blueprint", "session"] {
            if let Some(value) = p["labels"].get(key) {
                field(1, &attr(key, value), &mut resource);
            }
        }
        let mut rm = vec![];
        field(1, &resource, &mut rm);
        field(2, &scope, &mut rm);
        field(1, &rm, &mut request);
    }
    request
}
struct Files {
    directory: plugness_platform::PrivateDirectory,
    names: Vec<String>,
}
impl Drop for Files {
    fn drop(&mut self) {
        for name in &self.names {
            let _ = std::fs::remove_file(self.directory.path().join(name));
        }
    }
}
fn quote(text: &str) -> Result<String> {
    if text.contains(['\r', '\n', '\0']) {
        return Err("invalid_export_configuration");
    }
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}
fn take_var(bytes: &mut &[u8]) -> Result<u64> {
    let mut value = 0;
    for shift in (0..70).step_by(7) {
        let Some((&b, rest)) = bytes.split_first() else {
            return Err("export_response_invalid");
        };
        *bytes = rest;
        if shift == 63 && b > 1 {
            return Err("export_response_invalid");
        }
        value |= u64::from(b & 127) << shift;
        if b & 128 == 0 {
            return Ok(value);
        }
    }
    Err("export_response_invalid")
}
fn partial_rejected(mut bytes: &[u8], partial: bool) -> Result<bool> {
    while !bytes.is_empty() {
        let tag = take_var(&mut bytes)?;
        if tag == 0 {
            return Err("export_response_invalid");
        }
        match tag & 7 {
            0 => {
                let value = take_var(&mut bytes)?;
                if partial && tag >> 3 == 1 && value > 0 {
                    return Ok(true);
                }
            }
            1 => {
                bytes = bytes.get(8..).ok_or("export_response_invalid")?;
            }
            2 => {
                let len = usize::try_from(take_var(&mut bytes)?)
                    .map_err(|_| "export_response_invalid")?;
                let content = bytes.get(..len).ok_or("export_response_invalid")?;
                bytes = &bytes[len..];
                if !partial && tag >> 3 == 1 && partial_rejected(content, true)? {
                    return Ok(true);
                }
            }
            5 => {
                bytes = bytes.get(4..).ok_or("export_response_invalid")?;
            }
            _ => return Err("export_response_invalid"),
        }
    }
    Ok(false)
}
fn send(
    root: &Path,
    config: &Value,
    bytes: &[u8],
    credentials: &crate::credential_broker::Credentials,
) -> Result<()> {
    if config["enabled"] != true {
        return Ok(());
    }
    let endpoint = config["endpoint"]
        .as_str()
        .ok_or("export_endpoint_missing")?;
    if !(endpoint.starts_with("http://") || endpoint.starts_with("https://"))
        || endpoint.contains('@')
    {
        return Err("invalid_export_configuration");
    }
    let grpc = config["protocol"] == "grpc";
    let endpoint = if grpc {
        format!(
            "{}/opentelemetry.proto.collector.metrics.v1.MetricsService/Export",
            endpoint.trim_end_matches('/')
        )
    } else if endpoint.trim_end_matches('/').ends_with("/v1/metrics") {
        endpoint.to_owned()
    } else {
        format!("{}/v1/metrics", endpoint.trim_end_matches('/'))
    };
    let dir = crate::private_state::directory(root, ".plugness/state/metrics-export")
        .map_err(|_| "export_storage_failed")?;
    let dir = plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(&dir))
        .map_err(|_| "export_storage_failed")?;
    let mut entropy = [0u8; 16];
    getrandom::fill(&mut entropy).map_err(|_| "export_storage_failed")?;
    let id = plugness_ir::canonical::sha256_hex(&entropy);
    let body = format!("{id}.bin");
    let headers = format!("{id}.headers");
    let files = Files {
        directory: dir,
        names: vec![body.clone(), headers.clone()],
    };
    let mut payload = vec![];
    if grpc {
        payload.push(0);
        payload.extend((bytes.len() as u32).to_be_bytes());
    }
    payload.extend(bytes);
    files
        .directory
        .create_file(&body)
        .and_then(|mut f| f.write_all(&payload))
        .map_err(|_| "export_storage_failed")?;
    let mut config_text = zeroize::Zeroizing::new(format!(
        "url = {}\nrequest = \"POST\"\nheader = \"Content-Type: {}\"\ndata-binary = {}\ndump-header = {}\n",
        quote(&endpoint)?,
        if grpc {
            "application/grpc"
        } else {
            "application/x-protobuf"
        },
        quote(&format!("@{body}"))?,
        quote(&headers)?
    ));
    if grpc {
        config_text.push_str("header = \"TE: trailers\"\nhttp2\n");
    }
    if let Some(headers) = config["headers"].as_object() {
        for (k, v) in headers {
            if !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return Err("invalid_export_configuration");
            }
            let name = v
                .as_str()
                .and_then(|s| s.strip_prefix("secret://"))
                .ok_or("invalid_export_configuration")?;
            credentials.with_value(name, |value| -> Result<()> {
                config_text.push_str(&format!("header = {}\n", quote(&format!("{k}: {value}"))?));
                Ok(())
            })??;
        }
    }
    #[cfg(windows)]
    let executable = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or("export_transport_unavailable")?,
    )
    .join("System32/curl.exe");
    #[cfg(not(windows))]
    let executable = std::path::PathBuf::from("/usr/bin/curl");
    let args: Vec<OsString> = vec![
        "--disable".into(),
        "--silent".into(),
        "--fail".into(),
        "--noproxy".into(),
        "*".into(),
        "--proto".into(),
        "=http,https".into(),
        "--max-time".into(),
        "5".into(),
        "--connect-timeout".into(),
        "2".into(),
        "--config".into(),
        "-".into(),
    ];
    #[cfg(not(windows))]
    let environment = Vec::new();
    #[cfg(windows)]
    let mut environment = Vec::new();
    #[cfg(windows)]
    if let Some(value) = std::env::var_os("SystemRoot") {
        environment.push(("SystemRoot".into(), value));
    }
    let response = crate::connector_gateway::run(
        &executable,
        &args,
        files.directory.path(),
        &environment,
        config_text.as_bytes(),
        Duration::from_secs(6),
        65536,
    )
    .map_err(|_| "export_unavailable")?;
    let headers = std::fs::read_to_string(files.directory.path().join(&headers))
        .map_err(|_| "export_unavailable")?;
    let status = headers
        .lines()
        .rfind(|l| l.starts_with("HTTP/"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or("export_unavailable")?;
    if !(200..300).contains(&status)
        || (grpc
            && !headers
                .lines()
                .any(|l| l.to_ascii_lowercase().trim() == "grpc-status: 0"))
    {
        return Err("export_unavailable");
    }
    let response = if grpc {
        if response.len() < 5 || response[0] != 0 {
            return Err("export_response_invalid");
        }
        let size = u32::from_be_bytes(response[1..5].try_into().unwrap()) as usize;
        if response.len() != size + 5 {
            return Err("export_response_invalid");
        }
        &response[5..]
    } else {
        response.as_slice()
    };
    if partial_rejected(response, false)? {
        return Err("export_partial_rejection");
    }
    Ok(())
}
pub fn export(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    config: &Value,
    now: i64,
) -> Result<()> {
    export_for_project(root, store, domain, &serde_json::json!({}), config, now)
}
pub fn export_for_project(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    project: &Value,
    config: &Value,
    now: i64,
) -> Result<()> {
    if config["enabled"] != true {
        return Ok(());
    }
    let (ids, points) = {
        let mut stmt=store.connection.prepare("SELECT metric_id,name,unit,value,labels,observed FROM metrics_buffer WHERE domain=?1 AND exported=0 ORDER BY metric_id LIMIT 1000").map_err(|_|"reader_failure")?;
        let rows = stmt
            .query_map([domain.as_str()], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })
            .map_err(|_| "reader_failure")?;
        let mut ids = vec![];
        let mut points = vec![];
        for r in rows {
            let (id, n, u, v, l, t) = r.map_err(|_| "reader_failure")?;
            let mut labels: Value = serde_json::from_str(&l).map_err(|_| "reader_failure")?;
            let estimated = labels.as_object_mut().and_then(|l| l.remove("estimated"));
            let mut p = serde_json::json!({"name":n,"unit":u,"value":v,"labels":labels,"time":t});
            if estimated == Some(Value::Bool(true)) {
                p["estimated"] = Value::Bool(true);
            }
            ids.push(id);
            points.push(p);
        }
        (ids, points)
    };
    if ids.is_empty() {
        return Ok(());
    }
    let names: std::collections::BTreeSet<_> = config["headers"]
        .as_object()
        .into_iter()
        .flat_map(|h| h.values())
        .map(|v| v.as_str().ok_or("invalid_export_configuration"))
        .collect::<Result<_>>()?;
    let credentials = if names.is_empty() {
        crate::credential_broker::Credentials::empty()
    } else {
        let blueprint = serde_json::json!({"secrets":{"watch-otlp":names}});
        let document = crate::external_backend::active(root).unwrap_or_default();
        let origin = crate::credential_broker::Origin {
            root,
            document: &document,
        };
        let mut broker =
            crate::credential_broker::from_snapshot(origin, project, &blueprint, root, Some(root))?;
        broker.resolve("watch-otlp",|name|{
        store.append_event_with_secrets(domain,plugness_ir::trail_record::Event{kind:"host_event".into(),time:now,session:None,task:None,attempt:None,actor:"plugness".into(),live_revision:0,payload:serde_json::json!({"event":"secret_use","consumer":"watch-otlp","secret_ref":format!("secret://{name}")})},&[],crate::trail_store::PayloadStorage::Full).map_err(|_|"secret_audit_failed")?;Ok(())
    })?
    };
    if let Err(e) = send(root, config, &encode(&points), &credentials) {
        let _=store.connection.execute("INSERT INTO watch_bookkeeping(domain,key,value) VALUES(?1,'export_failures',1) ON CONFLICT(domain,key) DO UPDATE SET value=value+1",[domain.as_str()]);
        eprintln!("Plugness metrics export failed; samples remain buffered");
        return Err(e);
    }
    let tx = store.connection.transaction().map_err(|_| "store_failed")?;
    for id in ids {
        tx.execute(
            "UPDATE metrics_buffer SET exported=1 WHERE domain=?1 AND metric_id=?2",
            params![domain.as_str(), id],
        )
        .map_err(|_| "store_failed")?;
    }
    tx.execute("INSERT INTO watch_bookkeeping(domain,key,value) VALUES(?1,'last_export',?2) ON CONFLICT(domain,key) DO UPDATE SET value=excluded.value",params![domain.as_str(),now]).map_err(|_|"store_failed")?;
    tx.commit().map_err(|_| "store_failed")
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    fn root() -> std::path::PathBuf {
        let mut e = [0u8; 16];
        getrandom::fill(&mut e).unwrap();
        let p = std::env::temp_dir().join(format!(
            "plugness-otlp-{}",
            plugness_ir::canonical::sha256_hex(&e)
        ));
        std::fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn opt_out_opens_no_transport_and_failure_keeps_pending() {
        let p = root();
        let d = "conformance".parse().unwrap();
        let mut s = Store::open(&p, &d, Default::default()).unwrap();
        crate::watch::emit(&mut s, &d, &[crate::knowledge_watch_suite::sample()], 1).unwrap();
        export(
            &p,
            &mut s,
            &d,
            &serde_json::json!({"enabled":false,"endpoint":"http://127.0.0.1:1"}),
            2,
        )
        .unwrap();
        assert!(!p.join(".plugness/state/metrics-export").exists());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        assert!(export(&p,&mut s,&d,&serde_json::json!({"enabled":true,"endpoint":format!("http://127.0.0.1:{port}"),"protocol":"http_protobuf"}),2).is_err());
        assert_eq!(
            s.connection
                .query_row(
                    "SELECT COUNT(*) FROM metrics_buffer WHERE exported=0",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
        // Collector failure cannot mutate the action state or decision pipeline.
        assert_eq!(
            s.connection
                .query_row("SELECT COUNT(*) FROM trail", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        drop(s);
        std::fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn actual_http_collector_receives_protobuf_and_marks_only_successful_batch() {
        let p = root();
        let vault_root = root();
        plugness_platform::restrict_owned_path(&vault_root, true).unwrap();
        let vault = plugness_platform::PrivateDirectory::open(&vault_root).unwrap();
        vault
            .create_file("otlp")
            .unwrap()
            .write_all(b"OTLP-FILE-SECRET-SENTINEL")
            .unwrap();
        let d = "conformance".parse().unwrap();
        let mut s = Store::open(&p, &d, Default::default()).unwrap();
        crate::watch::emit(&mut s, &d, &[crate::knowledge_watch_suite::sample()], 1).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let worker = std::thread::spawn(move || {
            let until = std::time::Instant::now() + Duration::from_secs(10);
            let mut stream = loop {
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < until =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(e) => panic!("collector accept: {e}"),
                }
            };
            // Windows accepts can inherit the listener's nonblocking mode.
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut bytes = vec![];
            let mut buf = [0u8; 4096];
            let header_end = loop {
                let n = stream.read(&mut buf).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&buf[..n]);
                if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    break end + 4;
                }
            };
            let header = String::from_utf8_lossy(&bytes[..header_end]);
            assert!(header.starts_with("POST /v1/metrics HTTP/"));
            assert!(header.contains("authorization: OTLP-FILE-SECRET-SENTINEL"));
            assert!(
                header
                    .to_ascii_lowercase()
                    .contains("content-type: application/x-protobuf")
            );
            let len: usize = header
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|s| s.trim().parse().unwrap())
                })
                .unwrap();
            while bytes.len() - header_end < len {
                let n = stream.read(&mut buf).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&buf[..n]);
            }
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .unwrap();
            bytes[header_end..].to_vec()
        });
        export_for_project(&p,&mut s,&d,&serde_json::json!({"backends":{"secret":{"options":{"type":"file","directory":vault_root}}}}),&serde_json::json!({"enabled":true,"endpoint":format!("http://127.0.0.1:{port}"),"protocol":"http_protobuf","headers":{"authorization":"secret://otlp"}}),2).unwrap();
        let body = worker.join().unwrap();
        assert_eq!(body, encode(&[crate::knowledge_watch_suite::sample()]));
        assert!(body.windows(9).any(|w| w == b"estimated"));
        let trail = s
            .query_trail(&d, &crate::trail_store::Query::default())
            .unwrap()
            .to_value();
        assert!(!trail.to_string().contains("OTLP-FILE-SECRET-SENTINEL"));
        assert!(trail.to_string().contains("secret_use"));
        assert!(partial_rejected(&[10, 2, 8, 1], false).unwrap());
        assert!(!partial_rejected(&[], false).unwrap());
        assert_eq!(
            s.connection
                .query_row(
                    "SELECT COUNT(*) FROM metrics_buffer WHERE exported=1",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
        drop(s);
        drop(vault);
        std::fs::remove_dir_all(vault_root).unwrap();
        std::fs::remove_dir_all(p).unwrap();
    }
}
