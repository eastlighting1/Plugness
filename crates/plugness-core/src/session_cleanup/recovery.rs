//! Durable cleanup authority, committed only after host shutdown and verified
//! diff publication. Recovery accepts a subset of the captured tree so a second
//! interruption during deletion is safe; added or changed files are preserved.
use super::*;
use plugness_types::DomainId;
use rusqlite::params;
use serde_json::Value;
use std::{collections::BTreeMap, io::Read, path::PathBuf};

fn key(session: &str) -> String {
    format!("idem/workcell-cleanup/{session}")
}
fn tree(path: &Path) -> Result<BTreeMap<String, Value>, Error> {
    tree_with_limit(path,crate::workcell_diff::SNAPSHOT_MAX_BYTES)
}
fn tree_with_limit(path:&Path,limit:usize)->Result<BTreeMap<String,Value>,Error> {
    let mut files = vec![];
    let mut dirs = vec![];
    inventory(path, &mut files, &mut dirs, 0)?;
    let mut result = BTreeMap::new();
    let mut total = 0usize;
    for file in files {
        let parent = plugness_platform::DirectoryBinding::open(
            file.parent().ok_or_else(|| error("cleanup_path"))?,
        )
        .map_err(|_| error("cleanup_binding"))?;
        let mut bytes = vec![];
        parent
            .open_source_file(
                file.file_name()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| error("cleanup_path"))?,
            )
            .map_err(|_| error("cleanup_file"))?
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| error("cleanup_read"))?;
        total = total
            .checked_add(bytes.len())
            .ok_or_else(|| error("cleanup_limit"))?;
        if total > limit {
            return Err(error("cleanup_limit"));
        }
        let name = file
            .strip_prefix(path)
            .map_err(|_| error("cleanup_path"))?
            .to_str()
            .ok_or_else(|| error("cleanup_path"))?
            .replace('\\', "/");
        result.insert(name,json!({"kind":"file","sha256":plugness_ir::canonical::sha256_hex(&bytes),"size":bytes.len()}));
    }
    for dir in dirs {
        let name = dir
            .strip_prefix(path)
            .map_err(|_| error("cleanup_path"))?
            .to_str()
            .ok_or_else(|| error("cleanup_path"))?
            .replace('\\', "/");
        result.insert(name, json!({"kind":"directory"}));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleanup_tree_accepts_admitted_launcher_and_retains_total_bound() {
        let root=std::env::temp_dir().join(format!("plugness-cleanup-size-{}",std::process::id()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
        let _cleanup=Cleanup(root.clone());
        let path=root.join("launcher.exe");
        let bytes=vec![17u8;17*1024*1024];
        std::fs::write(&path,&bytes).unwrap();
        let captured=tree(&root).unwrap();
        assert_eq!(captured["launcher.exe"]["size"],bytes.len());
        assert_eq!(captured["launcher.exe"]["sha256"],plugness_ir::canonical::sha256_hex(&bytes));
        assert_eq!(tree_with_limit(&root,16*1024*1024).unwrap_err().reason,"cleanup_limit");
        std::fs::write(path,b"12345").unwrap();
        std::fs::write(root.join("second"),b"123456").unwrap();
        assert_eq!(tree_with_limit(&root,10).unwrap_err().reason,"cleanup_limit");
    }
}
pub(super) fn remember(
    run: &Running,
    store: &Store,
    root: &ProjectPath,
    mode: &Mode<'_>,
    record: &Value,
    diff: &str,
    bytes: &[u8],
    now: i64,
) -> Result<(), Error> {
    let owner = plugness_platform::process_identity::capture(std::process::id())
        .map_err(|_| error("cleanup_owner"))?
        .ok_or_else(|| error("cleanup_owner"))?;
    let git = match mode {
        Mode::Copy => Value::Null,
        Mode::Git {
            base,
            head,
            git,
            hooks,
        } => {
            if record["workcell"]["mode"] != "worktree"
                || record["workcell"]["base_commit"] != *base
            {
                return Err(error("workcell_mode_mismatch"));
            }
            json!({"base":base,"head":head,"executable":git.executable(),"sha256":crate::host_launcher::executable_digest(git.executable()).map_err(|_|error("cleanup_git_identity"))?,"hooks":hooks.path()})
        }
    };
    if matches!(mode, Mode::Copy) && record["workcell"]["mode"] != "copy" {
        return Err(error("workcell_mode_mismatch"));
    }
    let value = json!({"schema":1,"session":run.session,"task":run.prepared.task_id(),"attempt":run.attempt,"root":root.as_str(),"record_sha256":plugness_ir::canonical::hash(record).map_err(|_|error("cleanup_record"))?,"diff_key":diff,"diff_sha256":plugness_ir::canonical::sha256_hex(bytes),"tree":tree(&run.workcell)?,"git":git,"owner_pid":owner.pid,"owner_birth":owner.birth});
    let bytes = serde_json::to_vec(&value).map_err(|_| error("cleanup_intent"))?;
    // A retry cannot replace the first deletion authority with a newly observed
    // tree. Existing pending authority must be recovered and verified first.
    let changed=store.connection.execute("INSERT INTO result_cache(domain,key,blueprint_hash,data_version,plugness_version,result,created,expires) VALUES(?1,?2,'workcell-cleanup','pending',?3,?4,?5,9223372036854775807) ON CONFLICT(domain,key) DO UPDATE SET result=excluded.result WHERE result_cache.blueprint_hash='workcell-cleanup' AND result_cache.data_version='pending' AND result_cache.result=excluded.result",params![run.prepared.domain().as_str(),key(&run.session),env!("CARGO_PKG_VERSION"),bytes,now]).map_err(|_|error("cleanup_intent"))?;
    if changed != 1 {
        return Err(error("cleanup_already_pending"));
    }
    Ok(())
}
pub(super) fn complete(store: &Store, domain: &DomainId, session: &str) -> Result<(), Error> {
    let n=store.connection.execute("UPDATE result_cache SET data_version='complete' WHERE domain=?1 AND key=?2 AND blueprint_hash='workcell-cleanup' AND data_version='pending'",params![domain.as_str(),key(session)]).map_err(|_|error("cleanup_intent"))?;
    if n != 1 {
        return Err(error("cleanup_intent"));
    }
    Ok(())
}
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, Error> {
    v[key].as_str().ok_or_else(|| error("cleanup_intent"))
}
fn audit(
    store: &mut Store,
    domain: &DomainId,
    v: &Value,
    now: i64,
    reason: &str,
) -> Result<(), Error> {
    store.append_masked_event(domain,&plugness_ir::trail_record::Event{kind:"session_end".into(),time:now,session:Some(text(v,"session")?.into()),task:Some(text(v,"task")?.into()),attempt:Some(text(v,"attempt")?.into()),actor:"plugness".into(),live_revision:0,payload:json!({"outcome":if reason=="cleanup_complete"{"cleanup_complete"}else{"cleanup_failed"},"reason":reason,"diff_key":v["diff_key"],"operator_alert":reason!="cleanup_complete"})}).map_err(|_|error("cleanup_audit_failed"))?;
    Ok(())
}
/// Called during R0 after owned host termination. An active cleanup owner is
/// left alone. The private immutable session and ledger terminal state remain
/// authoritative; the pending row alone cannot authorize deleting another tree.
pub fn recover_pending(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    now: i64,
) -> Result<usize, Error> {
    let rows = {
        let mut q=store.connection.prepare("SELECT result FROM result_cache WHERE domain=?1 AND blueprint_hash='workcell-cleanup' AND data_version='pending' ORDER BY key LIMIT 10001").map_err(|_|error("cleanup_intent"))?;
        q.query_map([domain.as_str()], |r| r.get::<_, Vec<u8>>(0))
            .map_err(|_| error("cleanup_intent"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| error("cleanup_intent"))?
    };
    if rows.len() > 10000 {
        return Err(error("cleanup_limit"));
    }
    let mut count = 0;
    for bytes in rows {
        if bytes.len() > 32 * 1024 * 1024 {
            return Err(error("cleanup_limit"));
        }
        let v = plugness_ir::document::parse_unique_json(&bytes)
            .map_err(|_| error("cleanup_intent"))?;
        if v["schema"] != 1 {
            return Err(error("cleanup_intent"));
        }
        let pid = v["owner_pid"]
            .as_u64()
            .and_then(|p| u32::try_from(p).ok())
            .filter(|p| *p > 0)
            .ok_or_else(|| error("cleanup_owner"))?;
        if plugness_platform::process_identity::capture(pid)
            .map_err(|_| error("cleanup_owner"))?
            .is_some_and(|p| v["owner_birth"] == p.birth)
        {
            continue;
        }
        let session = text(&v, "session")?
            .parse()
            .map_err(|_| error("cleanup_record"))?;
        let record = crate::session_record::read(root, domain, &session)
            .map_err(|_| error("cleanup_record"))?;
        if plugness_ir::canonical::hash(&record).map_err(|_| error("cleanup_record"))?
            != text(&v, "record_sha256")?
            || record["task_id"] != v["task"]
            || record["attempt_id"] != v["attempt"]
        {
            return Err(error("cleanup_record"));
        }
        let task = text(&v, "task")?;
        let terminal = store
            .session_task(domain, task)
            .map_err(|_| error("ledger_unavailable"))?;
        if !matches!(terminal.state.as_str(), "done" | "failed" | "cancelled") {
            return Err(error("task_not_terminal"));
        }
        let belongs:bool=store.connection.query_row("SELECT EXISTS(SELECT 1 FROM artifact_index WHERE domain=?1 AND key=?2 AND task_id=?3 AND attempt_id=?4)",params![domain.as_str(),text(&v,"diff_key")?,task,text(&v,"attempt")?],|r|r.get(0)).map_err(|_|error("diff_not_saved"))?;
        if !belongs {
            return Err(error("diff_attempt_mismatch"));
        }
        let local =
            crate::artifact_store::Local::open(root).map_err(|_| error("artifact_unavailable"))?;
        let diff = local
            .get(store, domain, text(&v, "diff_key")?, now)
            .map_err(|_| error("diff_integrity_failed"))?;
        if plugness_ir::canonical::sha256_hex(&diff) != text(&v, "diff_sha256")? {
            return Err(error("diff_integrity_failed"));
        }
        let configured = text(&v, "root")?
            .parse()
            .map_err(|_| error("unsafe_workcell"))?;
        let workspace = crate::workcell_paths::WorkcellRoot::open(root, &configured)
            .map_err(|_| error("unsafe_workcell"))?;
        let path = workspace
            .task_path(domain, task)
            .map_err(|_| error("unsafe_workcell"))?;
        if Path::new(text(&record["workcell"], "path")?) != path {
            return Err(error("workcell_identity_mismatch"));
        }
        audit(store, domain, &v, now, "cleanup_interrupted")?;
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(error("cleanup_read")),
            Ok(_) => {
                let bound = workspace
                    .bind_existing(domain, task)
                    .map_err(|_| error("unsafe_workcell"))?;
                let captured = v["tree"]
                    .as_object()
                    .ok_or_else(|| error("cleanup_intent"))?;
                for (name, actual) in tree(bound.path())? {
                    if captured.get(&name) != Some(&actual) {
                        return Err(error("cleanup_tree_changed"));
                    }
                }
                if record["workcell"]["mode"] == "copy" && v["git"].is_null() {
                    let mut files = vec![];
                    let mut dirs = vec![];
                    inventory(bound.path(), &mut files, &mut dirs, 0)?;
                    for file in files {
                        remove_owned_file(&file)?;
                    }
                    for dir in dirs {
                        std::fs::remove_dir(dir).map_err(|_| error("cleanup_failed"))?;
                    }
                    drop(bound);
                    std::fs::remove_dir(&path).map_err(|_| error("cleanup_failed"))?;
                } else if record["workcell"]["mode"] == "worktree"
                    && record["workcell"]["base_commit"] == v["git"]["base"]
                {
                    let git = &v["git"];
                    let executable = PathBuf::from(text(git, "executable")?);
                    if crate::host_launcher::executable_digest(&executable)
                        .map_err(|_| error("cleanup_git_identity"))?
                        != text(git, "sha256")?
                    {
                        return Err(error("cleanup_git_identity"));
                    }
                    let runner = crate::git_process::Runner::new(&executable)
                        .map_err(|_| error("cleanup_git_identity"))?;
                    let hooks = plugness_platform::PrivateDirectory::open(
                        crate::agent_auth::native_path(Path::new(text(git, "hooks")?)),
                    )
                    .map_err(|_| error("cleanup_git_identity"))?;
                    crate::session_checkpoint_git::verify_resume(
                        &path,
                        root,
                        text(git, "base")?,
                        text(git, "head")?,
                        &runner,
                        &hooks,
                        Duration::from_secs(30),
                    )
                    .map_err(|_| error("git_workcell_changed"))?;
                    drop(bound);
                    let ctx = crate::workcell_git::Context {
                        git: &runner,
                        hooks: hooks.path(),
                        launch_cwd: root
                            .ancestors()
                            .last()
                            .ok_or_else(|| error("invalid_root"))?,
                        deadline: Instant::now() + Duration::from_secs(30),
                    };
                    ctx.run(
                        root,
                        &[
                            "worktree",
                            "remove",
                            "--force",
                            path.to_str()
                                .ok_or_else(|| error("invalid_workcell_path"))?,
                        ],
                    )
                    .map_err(|_| error("git_cleanup_failed"))?;
                } else {
                    return Err(error("workcell_mode_mismatch"));
                }
            }
        }
        audit(store, domain, &v, now, "cleanup_complete")?;
        complete(store, domain, text(&v, "session")?)?;
        count += 1;
    }
    Ok(count)
}
