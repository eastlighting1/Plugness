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
        strict(p, &["session_id", "task_id"], &[])?;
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
        // Selection is never host admission. The measured resume lifecycle accepts
        // a trusted Prepared+Driver, which request JSON cannot manufacture.
        Ok(
            json!({"schema":1,"status":"error","data":{"reason":"trusted_host_measurement_required","session_id":selected.session_id(),"task_id":selected.task_id(),"model_started":false},"diagnostics":[]}),
        )
    }
    pub(super) fn run_session(&mut self, p: &Value) -> Result<Value, RpcError> {
        strict(
            p,
            &[
                "blueprint",
                "brief",
                "brief_file",
                "host",
                "golden",
                "set",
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
            ];
            argv.extend(args.into_iter().map(OsString::from));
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
