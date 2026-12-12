use plugness_core::{
    frontend_files::{self, Operation},
    frontend_publish::{self, Error, Intent, State},
};
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "frontend-publish-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn files(op: Operation, entries: serde_json::Value) -> frontend_files::ResultFiles {
    let value = match op {
        Operation::Format => json!({"changes":entries,"diagnostics":[]}),
        Operation::Migrate => json!({"plan":entries,"diagnostics":[]}),
        _ => json!({"files":entries,"diagnostics":[]}),
    };
    frontend_files::parse(op, &value, "fake").unwrap()
}
#[test]
fn formatter_backups_work_after_snapshot_created_private_state() {
    let r = Root::new();
    let value = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]});
    let normalized =
        plugness_ir::document::normalize_direct_ir(&value, &"config.json".parse().unwrap())
            .unwrap();
    let artifacts = plugness_core::snapshot_publication::Artifacts::from_candidate(
        plugness_ir::snapshot::candidate(&normalized.value).unwrap(),
        &Default::default(),
    )
    .unwrap();
    plugness_core::snapshot_publication::publish(&r.0, &artifacts).unwrap();
    fs::write(r.0.join("a.yaml"), b"old").unwrap();
    let result = files(
        Operation::Format,
        json!([{"path":"a.yaml","changed":true,"content":"new"}]),
    );
    let report = frontend_publish::prepare(&r.0, Operation::Format, &result, 1000)
        .unwrap()
        .commit(Intent {
            confirmed: true,
            ..Default::default()
        })
        .unwrap();
    assert!(report.failure.is_none(), "{:?}", report.failure);
    assert_eq!(
        fs::read(report.backup.unwrap().join("a.yaml")).unwrap(),
        b"old"
    );
    assert_eq!(fs::read(r.0.join("a.yaml")).unwrap(), b"new");
}
#[test]
fn preview_confirmation_backups_and_force_are_separate() {
    let r = Root::new();
    fs::write(r.0.join("a.yaml"), b"old").unwrap();
    let f = files(
        Operation::Format,
        json!([{"path":"a.yaml","changed":true,"content":"new"}]),
    );
    let p = frontend_publish::prepare(&r.0, Operation::Format, &f, 1000).unwrap();
    assert_eq!(p.changed_paths().collect::<Vec<_>>(), ["a.yaml"]);
    assert!(!r.0.join(".plugness").exists());
    assert!(matches!(
        p.commit(Intent::default()),
        Err(Error::ConfirmationRequired)
    ));
    let report = frontend_publish::prepare(&r.0, Operation::Format, &f, 1000)
        .unwrap()
        .commit(Intent {
            confirmed: true,
            ..Default::default()
        })
        .unwrap();
    assert!(report.failure.is_none(), "{:?}", report.failure);
    assert_eq!(fs::read(r.0.join("a.yaml")).unwrap(), b"new");
    assert_eq!(
        fs::read(report.backup.unwrap().join("a.yaml")).unwrap(),
        b"old"
    );
    let f = files(Operation::Init, json!([{"path":"a.yaml","content":"new"}]));
    assert!(matches!(
        frontend_publish::prepare(&r.0, Operation::Init, &f, 1000)
            .unwrap()
            .commit(Intent::default()),
        Err(Error::Exists)
    ));
    assert!(
        frontend_publish::prepare(&r.0, Operation::Init, &f, 1000)
            .unwrap()
            .commit(Intent {
                force: true,
                ..Default::default()
            })
            .unwrap()
            .failure
            .is_none()
    );
}
#[test]
fn migrate_needs_write_and_confirmation_and_eject_never_overwrites() {
    let r = Root::new();
    let f = files(
        Operation::Migrate,
        json!([{"path":"a.yaml","summary":"upgrade","content":"new"}]),
    );
    assert!(matches!(
        frontend_publish::prepare(&r.0, Operation::Migrate, &f, 1000)
            .unwrap()
            .commit(Intent {
                confirmed: true,
                ..Default::default()
            }),
        Err(Error::WriteRequired)
    ));
    let result = frontend_publish::prepare(&r.0, Operation::Migrate, &f, 1000)
        .unwrap()
        .commit(Intent {
            confirmed: true,
            write: true,
            force: false,
        })
        .unwrap();
    assert_eq!(result.files[0].state, State::Written);
    let f = files(
        Operation::PackEject,
        json!([{"path":"a.yaml","content":"new"}]),
    );
    assert!(matches!(
        frontend_publish::prepare(&r.0, Operation::PackEject, &f, 1000)
            .unwrap()
            .commit(Intent {
                force: true,
                ..Default::default()
            }),
        Err(Error::Exists)
    ));
}
#[test]
fn stale_plan_unsafe_paths_limits_and_schema() {
    let r = Root::new();
    let f = files(Operation::Init, json!([{"path":"a.yaml","content":"new"}]));
    let p = frontend_publish::prepare(&r.0, Operation::Init, &f, 1000).unwrap();
    fs::write(r.0.join("a.yaml"), b"concurrent").unwrap();
    assert!(matches!(p.commit(Intent::default()), Err(Error::Changed)));
    assert_eq!(fs::read(r.0.join("a.yaml")).unwrap(), b"concurrent");
    assert!(frontend_publish::prepare(&r.0, Operation::Init, &f, 1).is_err());
    let f = files(
        Operation::Init,
        json!([{"path":".plugness/state/ledger.db","content":"oops"}]),
    );
    assert!(frontend_publish::prepare(&r.0, Operation::Init, &f, 1000).is_err());
    let schema =
        json!({"schemas":[{"kind":"Project","file":"project.json","schema":{"type":"object"}}]});
    let p = frontend_publish::prepare_schema(&r.0, &schema, 1000).unwrap();
    assert!(!r.0.join(".plugness").exists());
    assert!(p.commit(Intent::default()).unwrap().failure.is_none());
    assert!(r.0.join(".plugness/schema/project.json").exists());
    let schema = json!({"schemas":[{"kind":"Project","file":"nested/a.json","schema":{}}]});
    assert!(frontend_publish::prepare_schema(&r.0, &schema, 1000).is_err());
}
#[cfg(feature = "test-fixtures")]
#[test]
fn real_fake_frontend_plan_publishes_only_after_core_commit() {
    use plugness_core::{
        frontend_launch,
        frontend_lock::Lock,
        frontend_process::{Limits, Process},
    };
    use sha2::{Digest, Sha256};
    use std::path::Path;
    let r = Root::new();
    fs::write(r.0.join("fake-mode.txt"), "files-good").unwrap();
    let exe = Path::new(env!("CARGO_BIN_EXE_plugness-test-frontend"));
    let hash = format!("{:x}", Sha256::digest(fs::read(exe).unwrap()));
    let platform = frontend_launch::platform().unwrap();
    let lock=Lock::parse(&serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":platform,"sha256":hash}]})).unwrap()).unwrap();
    let mut process = Process::spawn(
        lock.entry("fake", "0.1.0", platform).unwrap(),
        exe,
        &r.0,
        Limits::default(),
    )
    .unwrap();
    process.handshake("0.1.0").unwrap();
    let result = process
        .file_operation(Operation::Init, json!({"preset":"starter"}))
        .unwrap();
    assert!(!r.0.join("config.yaml").exists());
    let report = frontend_publish::prepare(&r.0, Operation::Init, &result, 1024)
        .unwrap()
        .commit(Intent::default())
        .unwrap();
    assert!(report.failure.is_none());
    assert_eq!(fs::read(r.0.join("config.yaml")).unwrap(), b"new");
}

#[test]
fn protects_locks_and_case_aliased_ancestor_and_error_diagnostics() {
    let r = Root::new();
    for path in [
        "frontends.lock",
        "packs.lock",
        ".plugness/frontends.lock",
        ".plugness/packs.lock",
        "packs.lock",
        ".git/config",
        ".hg/store",
        ".svn/entries",
    ] {
        let f = files(Operation::Init, json!([{"path":path,"content":"bad"}]));
        assert!(frontend_publish::prepare(&r.0, Operation::Init, &f, 1000).is_err());
    }
    let f = files(
        Operation::Init,
        json!([{"path":"Foo","content":"a"},{"path":"foo/x","content":"b"}]),
    );
    assert!(frontend_publish::prepare(&r.0, Operation::Init, &f, 1000).is_err());
    let mut f = files(Operation::Init, json!([{"path":"a","content":"bad"}]));
    f.diagnostics.push(json!({"severity":"error"}));
    assert!(frontend_publish::prepare(&r.0, Operation::Init, &f, 1000).is_err());
    assert_eq!(fs::read_dir(&r.0).unwrap().count(), 0);
}
#[cfg(windows)]
#[test]
fn partial_failure_preserves_all_original_backups_and_reports_prior_writes() {
    use std::os::windows::fs::OpenOptionsExt;
    let r = Root::new();
    for name in ["a", "b", "c"] {
        fs::write(r.0.join(name), b"old").unwrap();
    }
    let f = files(
        Operation::Init,
        json!([{"path":"a","content":"new"},{"path":"b","content":"new"},{"path":"c","content":"new"}]),
    );
    let p = frontend_publish::prepare(&r.0, Operation::Init, &f, 1000).unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(r.0.join("b"))
        .unwrap();
    let report = p
        .commit(Intent {
            force: true,
            ..Default::default()
        })
        .unwrap();
    assert!(report.failure.is_some());
    assert_eq!(
        report.files.iter().map(|f| &f.state).collect::<Vec<_>>(),
        [&State::Written, &State::Failed, &State::NotWritten]
    );
    let backup = report.backup.unwrap();
    for name in ["a", "b", "c"] {
        assert_eq!(fs::read(backup.join(name)).unwrap(), b"old");
    }
    assert_eq!(fs::read(r.0.join("a")).unwrap(), b"new");
    assert_eq!(fs::read(r.0.join("b")).unwrap(), b"old");
    assert_eq!(fs::read(r.0.join("c")).unwrap(), b"old");
    drop(held);
}
#[cfg(unix)]
#[test]
fn refuses_observed_symlink_ancestors_and_leaf() {
    let r = Root::new();
    let outside = Root::new();
    std::os::unix::fs::symlink(&outside.0, r.0.join("link")).unwrap();
    let f = files(
        Operation::Init,
        json!([{"path":"link/file","content":"bad"}]),
    );
    assert!(frontend_publish::prepare(&r.0, Operation::Init, &f, 1000).is_err());
    assert_eq!(fs::read_dir(&outside.0).unwrap().count(), 0);
}
