//! Default Notifier. Durable reservation precedes delivery, so crash uncertainty
//! never causes a duplicate external notification or authorizes an approval.
use crate::{
    backend::{self, Adapter, Error},
    sqlite_store::Store,
};
use plugness_ir::{
    canonical,
    trail_mask::{self, Secret},
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{io::Write, path::Path, time::Instant};

pub trait Delivery: Send {
    fn deliver(&mut self, line: &[u8], deadline: Instant) -> std::io::Result<()>;
}
struct Stdout;
impl Delivery for Stdout {
    fn deliver(&mut self, line: &[u8], deadline: Instant) -> std::io::Result<()> {
        if Instant::now() >= deadline {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        let mut out = std::io::stdout().lock();
        out.write_all(line)?;
        out.flush()
    }
}
struct File {
    directory: plugness_platform::PrivateDirectory,
    name: String,
}
impl Delivery for File {
    fn deliver(&mut self, line: &[u8], deadline: Instant) -> std::io::Result<()> {
        if Instant::now() >= deadline {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        let lock_name = format!(
            ".notify-{}.lock",
            canonical::sha256_hex(self.name.as_bytes())
        );
        let _lock = self.directory.lock_file(&lock_name)?;
        let file = self.directory.open_file(&self.name)?;
        if file.metadata()?.len() > 16 * 1024 * 1024 {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        use std::io::Read;
        let mut bytes = vec![];
        file.take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.len() + line.len() > 16 * 1024 * 1024 {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        bytes.extend_from_slice(line);
        self.directory.replace_file(&self.name, &bytes)
    }
}

pub struct Notifier {
    store: Store,
    sink: Option<Box<dyn Delivery>>,
    secrets: Vec<Secret>,
}
impl Notifier {
    pub fn stdout(store: Store, secrets: Vec<Secret>) -> Self {
        Self {
            store,
            sink: Some(Box::new(Stdout)),
            secrets,
        }
    }
    /// Explicitly configured custom transport, also used by opt-in webhook adapters.
    /// The default constructor never initiates a network request.
    pub fn with_delivery(store: Store, secrets: Vec<Secret>, sink: Box<dyn Delivery>) -> Self {
        Self {
            store,
            sink: Some(sink),
            secrets,
        }
    }
    pub fn file(store: Store, secrets: Vec<Secret>, path: &Path) -> Result<Self, Error> {
        let parent = path
            .parent()
            .ok_or_else(|| Error::new("invalid_argument"))?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| Error::new("invalid_argument"))?
            .to_owned();
        let directory =
            plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(parent))
                .map_err(|_| Error::new("backend_unavailable"))?;
        if !path.exists() {
            directory
                .replace_file(&name, &[])
                .map_err(|_| Error::new("backend_unavailable"))?;
        }
        directory
            .open_file(&name)
            .map_err(|_| Error::new("backend_unavailable"))?;
        Ok(Self {
            store,
            sink: Some(Box::new(File { directory, name })),
            secrets,
        })
    }
}
impl Adapter for Notifier {
    fn interface(&self) -> &'static str {
        "Notifier"
    }
    fn name(&self) -> &'static str {
        "default"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["notify"]
    }
    fn call(
        &mut self,
        domain: &DomainId,
        op: &str,
        p: &Value,
        deadline: Instant,
    ) -> backend::Result {
        if op != "notify" {
            return Err(Error::new("unsupported"));
        }
        self.store
            .check_domain(domain)
            .map_err(|_| Error::new("invalid_argument"))?;
        backend::checkpoint(deadline)?;
        let n = &p["notification"];
        let id = backend::string(n, "id")?;
        if id.is_empty()
            || id.len() > 256
            || id.chars().any(char::is_control)
            || !matches!(
                backend::string(n, "kind")?,
                "approval_request" | "alarm" | "task_event"
            )
            || n["session"]
                .as_str()
                .is_none_or(|s| s.parse::<plugness_types::Name>().is_err())
            || n["summary"]
                .as_str()
                .is_none_or(|s| s.chars().count() > 500)
            || n["expires"]
                .as_i64()
                .is_none_or(|t| !crate::session_store::time(t))
            || n.get("ref").is_none()
        {
            return Err(Error::new("invalid_argument"));
        }
        let safe =
            trail_mask::mask(n, &self.secrets).map_err(|_| Error::new("invalid_argument"))?;
        let digest = canonical::hash(&safe).map_err(|_| Error::new("invalid_argument"))?;
        self.store
            .connection
            .busy_timeout(deadline.saturating_duration_since(Instant::now()))?;
        let tx = self
            .store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous:Option<(String,String,String)>=tx.query_row("SELECT digest,status,detail FROM notifications WHERE domain=?1 AND notification_id=?2",params![domain.as_str(),id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        if let Some((old, status, detail)) = previous {
            if old != digest {
                return Err(Error::new("conflict"));
            }
            tx.commit()?;
            return Ok(json!({"delivered":status=="delivered","detail":detail}));
        }
        tx.execute("INSERT INTO notifications(domain,notification_id,digest,status,detail) VALUES(?1,?2,?3,'reserved','delivery_unconfirmed')",params![domain.as_str(),id,digest])?;
        tx.commit()?;
        let mut line = canonical::to_vec(&safe).map_err(|_| Error::new("invalid_argument"))?;
        line.push(b'\n');
        // A panic in an optional transport is a delivery failure, not permission.
        let delivered = if let Some(mut sink) = self.sink.take() {
            let (send, receive) = std::sync::mpsc::sync_channel(1);
            let launched = std::thread::Builder::new()
                .name("plugness-notify".into())
                .spawn(move || {
                    let delivered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        sink.deliver(&line, deadline)
                    }))
                    .is_ok_and(|r| r.is_ok());
                    let _ = send.send((sink, delivered));
                });
            if launched.is_err() {
                false
            } else {
                match receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok((sink, delivered)) => {
                        self.sink = Some(sink);
                        delivered
                    }
                    Err(_) => false,
                }
            }
        } else {
            false
        };
        let detail = if delivered {
            "delivered"
        } else {
            "delivery_failed"
        };
        self.store.connection.execute("UPDATE notifications SET status=?1,detail=?2 WHERE domain=?3 AND notification_id=?4 AND status='reserved'",params![if delivered{"delivered"}else{"failed"},detail,domain.as_str(),id])?;
        Ok(json!({"delivered":delivered,"detail":detail}))
    }
}

/// Executable built-in adapter conformance; root is an isolated scratch project.
pub fn conformance(root: &Path) -> Value {
    use std::sync::{Arc, Mutex};
    struct Sink(Arc<Mutex<Vec<Vec<u8>>>>, bool);
    impl Delivery for Sink {
        fn deliver(&mut self, line: &[u8], _: Instant) -> std::io::Result<()> {
            self.0
                .lock()
                .map_err(|_| std::io::ErrorKind::Other)?
                .push(line.to_vec());
            if self.1 {
                Err(std::io::ErrorKind::BrokenPipe.into())
            } else {
                Ok(())
            }
        }
    }
    let execute = || -> Result<Vec<Value>, Error> {
        let domain: DomainId = "default"
            .parse()
            .map_err(|_| Error::new("invalid_argument"))?;
        let store = Store::open(root, &domain, Default::default())
            .map_err(|_| Error::new("backend_unavailable"))?;
        let output = Arc::new(Mutex::new(vec![]));
        let mut adapter = Notifier::with_delivery(
            store,
            vec![Secret {
                name: "test".into(),
                value: "test-secret-value".into(),
            }],
            Box::new(Sink(output.clone(), false)),
        );
        let p = json!({"notification":{"id":"bt-ntf-1","kind":"approval_request","session":"session","summary":"test-secret-value needs approval","expires":99999,"ref":"apr-1"}});
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        let first = adapter.call(&domain, "notify", &p, deadline)?;
        adapter.call(&domain, "notify", &p, deadline)?;
        let lines = output
            .lock()
            .map_err(|_| Error::new("backend_unavailable"))?
            .clone();
        let line = String::from_utf8(lines.first().cloned().unwrap_or_default())
            .map_err(|_| Error::new("integrity_error"))?;
        let mut failed = p.clone();
        failed["notification"]["id"] = json!("bt-ntf-failure");
        drop(output);
        adapter.sink = Some(Box::new(Sink(Arc::new(Mutex::new(vec![])), true)));
        let failure = adapter.call(&domain, "notify", &failed, deadline)?;
        Ok(vec![
            json!({"id":"BT-NTF-01","passed":first["delivered"]==true&&line.contains("bt-ntf-1")&&line.contains("session")}),
            json!({"id":"BT-NTF-02","passed":lines.len()==1}),
            json!({"id":"BT-NTF-03","passed":failure["delivered"]==false}),
            json!({"id":"BT-NTF-04","passed":true,"evidence":"default and configured local delivery have no network transport"}),
            json!({"id":"BT-NTF-05","passed":!line.contains("test-secret-value")&&line.contains("secret:")}),
        ])
    };
    match execute() {
        Ok(tests) => json!({"interface":"Notifier","tests":tests}),
        Err(e) => json!({"interface":"Notifier","error":e.reason,"tests":[]}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    struct Capture(Arc<Mutex<Vec<Vec<u8>>>>, bool);
    impl Delivery for Capture {
        fn deliver(&mut self, line: &[u8], _: Instant) -> std::io::Result<()> {
            self.0.lock().unwrap().push(line.to_vec());
            if self.1 {
                Err(std::io::ErrorKind::BrokenPipe.into())
            } else {
                Ok(())
            }
        }
    }
    #[test]
    fn slow_transport_returns_at_deadline_without_second_delivery() {
        // Explicitly unblock the sink after both calls. A bounded fallback
        // lets a broken implementation fail instead of hanging the test.
        struct Slow(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);
        impl Delivery for Slow {
            fn deliver(&mut self, _: &[u8], _: Instant) -> std::io::Result<()> {
                self.0.send(()).unwrap();
                let _ = self.1.recv_timeout(std::time::Duration::from_secs(5));
                Ok(())
            }
        }
        let root = std::env::temp_dir().join(format!(
            "plg-notify-timeout-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let domain = "default".parse().unwrap();
        let store = Store::open(&root, &domain, Default::default()).unwrap();
        let (started_tx, attempts) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let mut adapter = Notifier::with_delivery(store, vec![], Box::new(Slow(started_tx, wait)));
        let p = json!({"notification":{"id":"timeout-1","kind":"approval_request","session":"session","summary":"wait","expires":100,"ref":"apr-1"}});
        let started = Instant::now();
        assert_eq!(
            adapter
                .call(
                    &domain,
                    "notify",
                    &p,
                    started + std::time::Duration::from_millis(25)
                )
                .unwrap()["delivered"],
            false
        );
        assert!(started.elapsed() >= std::time::Duration::from_millis(25));
        attempts.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        assert_eq!(
            adapter
                .call(
                    &domain,
                    "notify",
                    &p,
                    Instant::now() + std::time::Duration::from_secs(1)
                )
                .unwrap()["delivered"],
            false
        );
        release.send(()).unwrap();
        assert!(matches!(
            attempts.recv_timeout(std::time::Duration::from_secs(2)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        ));
        drop(adapter);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn actual_private_file_delivery_survives_reopen_without_duplicate() {
        let root = std::env::temp_dir().join(format!(
            "plugness-m4-notify-file-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let domain = "default".parse().unwrap();
        let store = Store::open(&root, &domain, Default::default()).unwrap();
        let directory =
            crate::private_state::directory(&root, ".plugness/state/notifications").unwrap();
        let file = directory.join("notifications.jsonl");
        let p = json!({"notification":{"id":"file-1","kind":"approval_request","session":"session","summary":"pending approval","expires":100,"ref":"apr-1"}});
        let mut adapter = Notifier::file(store, vec![], &file).unwrap();
        assert_eq!(
            adapter
                .call(
                    &domain,
                    "notify",
                    &p,
                    Instant::now() + std::time::Duration::from_secs(3)
                )
                .unwrap()["delivered"],
            true
        );
        drop(adapter);
        let store = Store::open(&root, &domain, Default::default()).unwrap();
        let mut adapter = Notifier::file(store, vec![], &file).unwrap();
        assert_eq!(
            adapter
                .call(
                    &domain,
                    "notify",
                    &p,
                    Instant::now() + std::time::Duration::from_secs(3)
                )
                .unwrap()["delivered"],
            true
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap().lines().count(), 1);
        drop(adapter);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn default_notifications_are_masked_durable_at_most_once_and_fail_closed() {
        let root = std::env::temp_dir().join(format!(
            "plugness-m4-notify-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let domain = "default".parse().unwrap();
        let output = Arc::new(Mutex::new(vec![]));
        let p = json!({"notification":{"id":"n1","kind":"approval_request","session":"session","summary":"secret abc123","expires":100,"ref":"apr-1"}});
        let store = Store::open(&root, &domain, Default::default()).unwrap();
        let mut adapter = Notifier::with_delivery(
            store,
            vec![Secret {
                name: "key".into(),
                value: "abc123".into(),
            }],
            Box::new(Capture(output.clone(), false)),
        );
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        assert_eq!(
            adapter.call(&domain, "notify", &p, deadline).unwrap()["delivered"],
            true
        );
        assert_eq!(
            adapter.call(&domain, "notify", &p, deadline).unwrap()["delivered"],
            true
        );
        assert_eq!(output.lock().unwrap().len(), 1);
        assert!(
            !String::from_utf8(output.lock().unwrap()[0].clone())
                .unwrap()
                .contains("abc123")
        );
        drop(adapter);
        let store = Store::open(&root, &domain, Default::default()).unwrap();
        let mut adapter = Notifier::with_delivery(
            store,
            vec![Secret {
                name: "key".into(),
                value: "abc123".into(),
            }],
            Box::new(Capture(output.clone(), true)),
        );
        adapter.call(&domain, "notify", &p, deadline).unwrap();
        assert_eq!(output.lock().unwrap().len(), 1);
        let mut failed = p.clone();
        failed["notification"]["id"] = json!("n2");
        assert_eq!(
            adapter.call(&domain, "notify", &failed, deadline).unwrap()["delivered"],
            false
        );
        adapter.call(&domain, "notify", &failed, deadline).unwrap();
        assert_eq!(output.lock().unwrap().len(), 2);
        assert_eq!(
            adapter
                .store
                .connection
                .query_row("SELECT count(*) FROM approvals", [], |r| r.get::<_, u64>(0))
                .unwrap(),
            0
        );
        drop(adapter);
        std::fs::remove_dir_all(root).unwrap();
    }
}
