//! Session facade validates concrete identities and keeps measured-start admission.
use super::*;
impl Service<'_> {
    pub(super) fn wait_session_result(
        &mut self,
        gate: &Gate<'_>,
        p: &Value,
    ) -> Result<Value, RpcError> {
        let started = std::time::Instant::now();
        loop {
            gate.operator()
                .map_err(|_| protocol(-32012, "ipc_unauthorized"))?
                .run(|| ())
                .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
            let value = self.session_result(p)?;
            if p["wait"] == false
                || value["status"] == "error"
                || value["data"]["final"] == true
                || value["data"]["awaiting_acceptance"] == true
                || p["timeout_ms"]
                    .as_u64()
                    .is_some_and(|n| started.elapsed() >= std::time::Duration::from_millis(n))
            {
                return Ok(value);
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
    pub(super) fn resume_session(&mut self, p: &Value) -> Result<Value, RpcError> {
        strict(p, &["session_id", "task_id", "timeout"], &[])?;
        if p.get("session_id").is_some() == p.get("task_id").is_some() {
            return Err(protocol(-32602, "invalid_params"));
        }
        let task = if let Some(v) = p.get("task_id") {
            v.as_str()
                .ok_or_else(|| protocol(-32602, "invalid_params"))?
                .to_owned()
        } else {
            let id = text(p, "session_id")?;
            match self.store.connection.query_row(
                "SELECT task_id FROM attempts WHERE domain=?1 AND session_id=?2",
                rusqlite::params![self.domain.as_str(), id],
                |r| r.get::<_, String>(0),
            ) {
                Ok(t) => t,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    return Ok(failure("session_not_found"));
                }
                Err(_) => return Err(protocol(-32603, "store_failed")),
            }
        };
        if crate::startup_host_recovery::recover_killed(self.root, self.store, self.domain, &task).is_err() {
            return Ok(failure("resume_recovery_failed"));
        }
        let selected = match self.store.select_session_resume(self.domain, &task) {
            Ok(v) => v,
            Err(e) => {
                return Ok(failure(match e {
                    crate::session_resume::Error::TaskNotFound => "task_not_found",
                    crate::session_resume::Error::NotQueued => "resume_not_queued",
                    crate::session_resume::Error::MissingSession => "resume_missing_session",
                    crate::session_resume::Error::AmbiguousLatest => "resume_ambiguous",
                    _ => "resume_invalid",
                }));
            }
        };
        if p.get("session_id")
            .is_some_and(|v| v != selected.session_id())
        {
            return Ok(failure("resume_not_latest"));
        }
        let timeout = match p.get("timeout") {
            None => None,
            Some(v) => Some(std::time::Duration::from_millis(
                v.as_str()
                    .and_then(|v| v.parse::<plugness_types::Duration>().ok())
                    .ok_or_else(|| protocol(-32602, "invalid_params"))?
                    .as_millis(),
            )),
        };
        // The stored session names the host. Its launch is measured again and
        // request data supplies no evidence for it.
        let stored = match crate::task_work::Stored::load(self.root, self.store, self.domain, &task) {
            Ok(stored) => stored,
            Err(_) => return Ok(failure("task_contract_missing")),
        };
        let out = crate::task_work::execute(
            self.root,
            self.domain,
            &stored,
            Some(selected.host()),
            timeout,
            crate::config_run::Work::Resume { task: &task },
        )
        .map_err(|reason| protocol(-32603, reason))?;
        Ok(json!({"schema":1,"status":if out.exit_code==0{"ok"}else{"error"},"data":out.data,"diagnostics":out.diagnostics,"exit_code":out.exit_code}))
    }
    /// Continue a task for a library caller. A daemon may have continued it
    /// already; then the caller gets that session.
    pub(super) fn reopen_session(&mut self, p: &Value) -> Result<Value, RpcError> {
        strict(p, &["session_id", "task_id", "timeout"], &[])?;
        if p.get("session_id").is_some() == p.get("task_id").is_some() {
            return Err(protocol(-32602, "invalid_params"));
        }
        let task = if p.get("task_id").is_some() {
            text(p, "task_id")?.to_owned()
        } else {
            match self.store.connection.query_row(
                "SELECT task_id FROM attempts WHERE domain=?1 AND session_id=?2",
                rusqlite::params![self.domain.as_str(), text(p, "session_id")?],
                |r| r.get::<_, String>(0),
            ) {
                Ok(task) => task,
                Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(failure("session_not_found")),
                Err(_) => return Err(protocol(-32603, "store_failed")),
            }
        };
        let begun = std::time::Instant::now();
        let mut tried = false;
        loop {
            if crate::startup_host_recovery::recover_killed(self.root, self.store, self.domain, &task).is_err() {
                return Ok(failure("resume_recovery_failed"));
            }
            if let Some(session) =
                crate::session_launch::current(self.store, self.root, self.domain, &task)
            {
                return Ok(ok(session));
            }
            let state = match self.store.session_task(self.domain, &task) {
                Ok(found) => found.state,
                Err(_) => return Ok(failure("task_not_found")),
            };
            // The dispatcher of this daemon takes a queued task within moments.
            let waited = begun.elapsed();
            let starting = matches!(state.as_str(), "claimed" | "running" | "waiting" | "checking");
            if state == "queued" && !tried && waited > std::time::Duration::from_secs(8) {
                tried = true;
                let mut args = vec![
                    "--json".to_owned(),
                    "--root".into(),
                    self.root.to_string_lossy().into_owned(),
                    "--domain".into(),
                    self.domain.as_str().into(),
                    "run".into(),
                    "--resume".into(),
                    task.clone(),
                ];
                if let Some(timeout) = p.get("timeout") {
                    args.extend(["--timeout".into(), timeout.as_str().unwrap_or_default().into()]);
                }
                let started = crate::session_launch::launch(self.root, &args)
                    .map_err(|reason| protocol(-32603, reason))?;
                if started["data"]["reason"] != "resume_not_queued" {
                    return Ok(started);
                }
                continue;
            }
            if !(starting || state == "queued") || waited > std::time::Duration::from_secs(180) {
                return Ok(failure("resume_not_queued"));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    pub(super) fn run_session(&mut self, p: &Value, separate: bool) -> Result<Value, RpcError> {
        strict(
            p,
            &[
                "blueprint",
                "brief",
                "brief_file",
                "host",
                "golden",
                "set",
                "timeout",
                "epoch",
            ],
            &["blueprint"],
        )?;
        if p.get("brief").is_some() == p.get("brief_file").is_some() {
            return Err(protocol(-32602, "invalid_params"));
        }
        text(p, "blueprint")?
            .parse::<plugness_types::Name>()
            .map_err(|_| protocol(-32602, "invalid_params"))?;
        if p.get("epoch").is_some_and(|v| v.as_u64() != Some(0)) {
            return Ok(failure("reserved_epoch"));
        }
        let mut translated = p.clone();
        translated.as_object_mut().unwrap().remove("epoch");
        let mut temporary = None;
        if let Some(brief) = p.get("brief") {
            strict(brief, &["from", "values"], &["from", "values"])?;
            text(brief, "from")?;
            if !brief["values"].is_object() {
                return Err(protocol(-32602, "invalid_params"));
            }
            let mut random = [0u8; 16];
            getrandom::fill(&mut random).map_err(|_| protocol(-32603, "random_unavailable"))?;
            let directory = crate::private_state::directory(self.root, ".plugness/state/requests")
                .map_err(|_| protocol(-32603, "request_store_failed"))?;
            let path = directory.join(format!(
                "brief-{}.json",
                plugness_ir::canonical::sha256_hex(&random)
            ));
            let bytes=serde_json::to_vec(&json!({"apiVersion":"plugness/v1alpha1","kind":"Brief","metadata":{"name":"runtime"},"spec":brief})).map_err(|_|protocol(-32602,"invalid_params"))?;
            if bytes.len() > 1024 * 1024 {
                return Err(protocol(-32602, "brief_too_large"));
            }
            crate::private_state::write(&path, &bytes, false)
                .map_err(|_| protocol(-32603, "request_store_failed"))?;
            translated["brief"] = json!(path);
            temporary = Some(path);
        } else {
            translated["brief"] = p["brief_file"].clone();
            translated.as_object_mut().unwrap().remove("brief_file");
        }
        let result = (|| {
            let args = configuration_args("session.run", &translated)?.unwrap();
            let mut argv = vec![
                OsString::from("--json"),
                OsString::from("--root"),
                self.root.as_os_str().to_owned(),
                OsString::from("--domain"),
                OsString::from(self.domain.as_str()),
            ];
            argv.extend(args.into_iter().map(OsString::from));
            if separate {
                let argv = argv
                    .iter()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect::<Vec<_>>();
                return crate::session_launch::launch(self.root, &argv)
                    .map_err(|reason| protocol(-32603, reason));
            }
            let out = crate::cli_operation::run(argv);
            serde_json::from_str(&out.stdout)
                .map_err(|_| protocol(-32603, "operation_output_invalid"))
        })();
        if let Some(path) = temporary {
            std::fs::remove_file(path).map_err(|_| protocol(-32603, "request_cleanup_failed"))?;
        }
        result
    }
}
