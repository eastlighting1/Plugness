use plugness_core::{
    ledger_transition::{Actor, Event, TransitionRequest},
    session_store::{Claim, StartAttempt},
    sqlite_store::{Options, PATH, Store},
};
use plugness_types::DomainId;
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-ledger-transitions-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self {
            root,
            domain: "default".parse().unwrap(),
        }
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn running(&self) -> Store {
        let mut store = self.store();
        store
            .create_session_task(&self.domain, "task", &"worker".parse().unwrap(), 0)
            .unwrap();
        store
            .claim_session_task(
                &self.domain,
                &Claim {
                    task_id: "task",
                    owner: "owner",
                    lease_id: "lease",
                    clock: 1,
                    lease_ms: 100,
                    max_concurrent: 1,
                    budget_open: true,
                },
            )
            .unwrap();
        let hash = "a".repeat(64).parse().unwrap();
        let start = StartAttempt {
            task_id: "task",
            owner: "owner",
            attempt_id: "attempt",
            session_id: "session",
            host: "codex",
            fingerprint: &hash,
            clock: 2,
            host_pid: None,
        };
        store.start_session_attempt(&self.domain, &start).unwrap();
        store.session_running(&self.domain, &start, true).unwrap();
        store
    }
    fn event(&self, store: &mut Store, clock: i64, event: Event) -> String {
        store
            .ledger_transition(
                &self.domain,
                &TransitionRequest {
                    task_id: "task",
                    clock,
                    actor: Actor::Core,
                    event,
                },
            )
            .unwrap()
            .state
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
fn report() -> Event {
    Event::ReportDone {
        attempt: "attempt".into(),
        contract_version: 1,
        summary: "Complete".into(),
        artifacts: vec!["default/task/output".into()],
        evidence: json!({"tests":"passed"}),
    }
}

#[test]
fn check_error_approval_expires_with_valid_creation_audit() {
    let f=Fixture::new();let mut store=f.running();f.event(&mut store,3,report());
    f.event(&mut store,4,Event::CheckFailed {attempt:"attempt".into(),retry_limit:0,persistent_error:true});
    let batch=store.expire_approvals(&f.domain,600004,100).unwrap();
    assert_eq!(batch.changed.len(),1);
    assert_eq!(batch.changed[0].status,plugness_ir::approval::Status::Timeout);
    assert!(batch.changed[0].approval_id.parse::<plugness_ir::approval::ApprovalId>().is_ok());
    assert_eq!(store.session_task(&f.domain,"task").unwrap().state,"failed");
    assert!(!batch.remaining);
}
#[test]
fn legacy_check_error_expiry_repairs_only_verified_terminal_alert() {
    for tampered in [false,true] {
        let f=Fixture::new();let mut store=f.running();f.event(&mut store,3,report());
        f.event(&mut store,4,Event::CheckFailed {attempt:"attempt".into(),retry_limit:0,persistent_error:true});
        let connection=rusqlite::Connection::open(f.root.join(PATH)).unwrap();
        let legacy="check-error-attempt-4";
        connection.execute("UPDATE approvals SET approval_id=?1",[legacy]).unwrap();
        if tampered {connection.execute("UPDATE approvals SET subject_digest=?1",["b".repeat(64)]).unwrap();}
        store.append_masked_event(&f.domain,&plugness_ir::trail_record::Event {kind:"approval_request".into(),time:4,
            session:None,task:Some("task".into()),attempt:Some("attempt".into()),actor:"plugness".into(),live_revision:0,
            payload:json!({"approval_id":legacy,"reason":"check_error"})}).unwrap();
        let result=store.expire_approvals(&f.domain,600004,100);
        if tampered {
            assert!(result.is_err());
            let status:String=connection.query_row("SELECT status FROM approvals WHERE approval_id=?1",[legacy],|r|r.get(0)).unwrap();
            assert_eq!(status,"pending");
        } else {
            let changed=result.unwrap().changed;
            assert_eq!(changed.len(),1);assert_eq!(changed[0].status,plugness_ir::approval::Status::Timeout);
            assert_ne!(changed[0].approval_id,legacy);
            let preserved:i64=connection.query_row("SELECT count(*) FROM trail WHERE json_extract(payload,'$.legacy_approval_id')=?1",[legacy],|r|r.get(0)).unwrap();
            assert_eq!(preserved,1);
            assert_eq!(store.session_task(&f.domain,"task").unwrap().reason.as_deref(),Some("check_error"));
        }
    }
}
#[test]
fn waiting_resume_retry_fail_recovery_and_stall_transitions() {
    let f = Fixture::new();
    let mut s = f.running();
    assert_eq!(
        f.event(
            &mut s,
            3,
            Event::Wait {
                owner: "owner".into(),
                reason: "paused".into(),
                deadline: None
            }
        ),
        "waiting"
    );
    assert_eq!(
        f.event(
            &mut s,
            4,
            Event::Resume {
                owner: "owner".into(),
                event: "resume".into(),
                budget_open: true,
                stop_set: false
            }
        ),
        "running"
    );
    f.event(&mut s, 5, report());
    assert_eq!(
        f.event(
            &mut s,
            6,
            Event::CheckRetry {
                attempt: "attempt".into(),
                retry_limit: 1,
                feedback: "fix".into()
            }
        ),
        "running"
    );
    f.event(&mut s, 7, report());
    assert_eq!(
        f.event(
            &mut s,
            8,
            Event::CheckFailed {
                attempt: "attempt".into(),
                retry_limit: 1,
                persistent_error: false
            }
        ),
        "failed"
    );
    for max_attempts in [1, 2] {
        let f = Fixture::new();
        let mut s = f.running();
        f.event(
            &mut s,
            3,
            Event::Cancel {
                reason: "stalled".into(),
            },
        );
        let result = f.event(
            &mut s,
            4,
            Event::HostTerminated {
                max_attempts,
                not_before: 10,
            },
        );
        assert_eq!(
            result,
            if max_attempts == 1 {
                "failed"
            } else {
                "queued"
            }
        );
    }
    let f = Fixture::new();
    let mut s = f.running();
    assert_eq!(
        f.event(
            &mut s,
            3,
            Event::HostLost {
                confirmed_absent: true,
                max_attempts: 2,
                not_before: 10
            }
        ),
        "queued"
    );
    let f = Fixture::new();
    let mut s = f.running();
    f.event(
        &mut s,
        3,
        Event::Wait {
            owner: "owner".into(),
            reason: "input".into(),
            deadline: Some(4),
        },
    );
    assert_eq!(
        f.event(&mut s, 4, Event::WaitExpired { host_gone: false }),
        "failed"
    );
    assert_eq!(
        s.session_task(&f.domain, "task").unwrap().reason.as_deref(),
        Some("input_timeout")
    );
    let f = Fixture::new();
    let mut s = f.running();
    assert_eq!(
        f.event(
            &mut s,
            3,
            Event::FailRunning {
                reason: "no_progress".into(),
                max_attempts: 1
            }
        ),
        "failed"
    );
}

#[test]
fn claimed_sweep_and_check_error_preserve_human_review() {
    let f = Fixture::new();
    let mut s = f.store();
    s.create_session_task(&f.domain, "task", &"worker".parse().unwrap(), 0)
        .unwrap();
    s.claim_session_task(
        &f.domain,
        &Claim {
            task_id: "task",
            owner: "owner",
            lease_id: "lease",
            clock: 1,
            lease_ms: 2,
            max_concurrent: 1,
            budget_open: true,
        },
    )
    .unwrap();
    assert!(s.sweep_leases(&f.domain, 3, 2, 5).unwrap().is_empty());
    assert_eq!(s.session_task(&f.domain, "task").unwrap().state, "queued");
    assert_eq!(s.session_task(&f.domain, "task").unwrap().not_before, 8);
    let f = Fixture::new();
    let mut s = f.running();
    f.event(&mut s, 3, report());
    s.record_ledger_check(&f.domain, "task", "attempt", "v1", "error", 4)
        .unwrap();
    assert_eq!(
        f.event(
            &mut s,
            5,
            Event::CheckFailed {
                attempt: "attempt".into(),
                retry_limit: 3,
                persistent_error: true
            }
        ),
        "failed"
    );
    let db = rusqlite::Connection::open(f.root.join(PATH)).unwrap();
    let count: u64 = db
        .query_row(
            "SELECT COUNT(*) FROM approvals WHERE status='pending' AND task_id='task'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
    let latest:String=db.query_row("SELECT json_extract(payload,'$.result') FROM trail WHERE type='check_result' ORDER BY seq DESC LIMIT 1",[],|r|r.get(0)).unwrap();
    assert_eq!(latest, "error");
}

#[test]
fn reconcile_requires_write_result_and_cancel_history() {
    use plugness_ir::trail_record::Event as Audit;
    fn write(s: &mut Store, d: &DomainId, kind: &str, clock: i64) {
        s.append_masked_event(
            d,
            &Audit {
                kind: kind.into(),
                time: clock,
                session: Some("session".into()),
                task: Some("task".into()),
                attempt: Some("attempt".into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"idempotency_key":"write-1","source":"status_query"}),
            },
        )
        .unwrap();
    }
    let f = Fixture::new();
    let mut s = f.running();
    write(&mut s, &f.domain, "write_intent", 3);
    assert_eq!(f.event(&mut s, 4, Event::WriteUnconfirmed), "reconcile");
    assert!(
        s.ledger_transition(
            &f.domain,
            &TransitionRequest {
                task_id: "task",
                clock: 5,
                actor: Actor::Core,
                event: Event::Reconciled
            }
        )
        .is_err()
    );
    assert_eq!(s.sweep_leases(&f.domain, 102, 3, 0).unwrap(), vec!["task"]);
    write(&mut s, &f.domain, "write_result", 5);
    assert_eq!(f.event(&mut s, 6, Event::Reconciled), "running");
    let f = Fixture::new();
    let mut s = f.running();
    write(&mut s, &f.domain, "write_intent", 3);
    f.event(
        &mut s,
        4,
        Event::Cancel {
            reason: "cancel_requested".into(),
        },
    );
    assert_eq!(
        f.event(
            &mut s,
            5,
            Event::HostTerminated {
                max_attempts: 2,
                not_before: 5
            }
        ),
        "reconcile"
    );
    write(&mut s, &f.domain, "write_result", 6);
    assert_eq!(f.event(&mut s, 7, Event::Reconciled), "cancelled");
    let f = Fixture::new();
    let mut s = f.running();
    write(&mut s, &f.domain, "write_intent", 3);
    f.event(&mut s, 4, Event::WriteUnconfirmed);
    let db = rusqlite::Connection::open(f.root.join(PATH)).unwrap();
    let seq: u64 = db
        .query_row(
            "SELECT COALESCE(MAX(seq),0)+1 FROM trail WHERE domain='default'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let id = plugness_ir::approval::ApprovalId::from_sequence(seq).unwrap();
    let digest = "a".repeat(64);
    s.append_masked_event(&f.domain,&plugness_ir::trail_record::Event{kind:"approval_request".into(),time:4,session:None,task:Some("task".into()),attempt:None,actor:"plugness".into(),live_revision:0,payload:json!({"approval_id":id.as_str(),"kind":"reconcile","subject_digest":digest,"summary":"write","expires":5})}).unwrap();
    db.execute("INSERT INTO approvals(domain,approval_id,kind,task_id,status,subject_digest,subject_summary,requested,expires) VALUES('default',?1,'reconcile','task','pending',?2,'write',4,5)",rusqlite::params![id.as_str(),digest]).unwrap();
    assert_eq!(f.event(&mut s, 5, Event::ReconcileTimedOut), "failed");
    assert_eq!(
        s.session_task(&f.domain, "task").unwrap().reason.as_deref(),
        Some("unreconciled")
    );
}
// verifies: RT-LDG-38
#[test]
fn report_check_accept_exact_version_and_read_only_views() {
    let f = Fixture::new();
    let mut s = f.running();
    assert_eq!(f.event(&mut s, 3, report()), "checking");
    let before = s.ledger_status(&f.domain, "task").unwrap();
    assert_eq!(
        before["attempts"][0]["artifacts"],
        json!(["default/task/output"])
    );
    let version = plugness_ir::canonical::sha256_hex(b"delivered output");
    let reference = s
        .record_ledger_check(&f.domain, "task", "attempt", &version, "pass", 4)
        .unwrap();
    let missing = Event::Accept {
        attempt: "attempt".into(),
        artifact_version: version.clone(),
        check_result_ref: reference,
        rationale: "ok".into(),
        auto_accept: true,
    };
    assert!(
        s.ledger_transition(
            &f.domain,
            &TransitionRequest {
                task_id: "task",
                clock: 5,
                actor: Actor::Core,
                event: missing
            }
        )
        .is_err()
    );
    let local = plugness_core::artifact_store::Local::open(&f.root).unwrap();
    let permit = plugness_core::artifact_store::DeliveryPermit::after_checks(true, true).unwrap();
    local
        .put(
            &mut s,
            &f.domain,
            plugness_core::artifact_store::Put {
                task_id: "task",
                attempt_id: "attempt",
                name: "output",
                bytes: b"delivered output",
                new_version: false,
                clock: 4,
                live_revision: 0,
            },
            &permit,
        )
        .unwrap();
    let bad = Event::Accept {
        attempt: "attempt".into(),
        artifact_version: "v2".into(),
        check_result_ref: reference,
        rationale: "ok".into(),
        auto_accept: true,
    };
    assert!(
        s.ledger_transition(
            &f.domain,
            &TransitionRequest {
                task_id: "task",
                clock: 5,
                actor: Actor::Core,
                event: bad
            }
        )
        .is_err()
    );
    assert_eq!(s.session_task(&f.domain, "task").unwrap().state, "checking");
    assert_eq!(
        f.event(
            &mut s,
            5,
            Event::Accept {
                attempt: "attempt".into(),
                artifact_version: version.clone(),
                check_result_ref: reference,
                rationale: "ok".into(),
                auto_accept: true
            }
        ),
        "done"
    );
    assert_eq!(
        s.ledger_collect(&f.domain, "task").unwrap()["acceptance"]["artifact_version"],
        version
    );
    assert!(
        s.ledger_transition(
            &f.domain,
            &TransitionRequest {
                task_id: "task",
                clock: 6,
                actor: Actor::Operator,
                event: Event::Cancel {
                    reason: "cancel_requested".into()
                }
            }
        )
        .is_err()
    );
}
#[test]
fn denied_guard_and_trail_failure_roll_back_every_row() {
    let f = Fixture::new();
    let mut s = f.running();
    let mut bad = report();
    if let Event::ReportDone { evidence, .. } = &mut bad {
        *evidence = serde_json::Value::Null;
    }
    assert!(
        s.ledger_transition(
            &f.domain,
            &TransitionRequest {
                task_id: "task",
                clock: 3,
                actor: Actor::Core,
                event: bad
            }
        )
        .is_err()
    );
    assert_eq!(s.session_task(&f.domain, "task").unwrap().state, "running");
    let db = rusqlite::Connection::open(f.root.join(PATH)).unwrap();
    db.execute_batch("CREATE TRIGGER fail_transition BEFORE INSERT ON trail WHEN NEW.type='state_transition' BEGIN SELECT RAISE(ABORT,'injected'); END;").unwrap();
    assert!(
        s.ledger_transition(
            &f.domain,
            &TransitionRequest {
                task_id: "task",
                clock: 3,
                actor: Actor::Core,
                event: report()
            }
        )
        .is_err()
    );
    assert_eq!(s.session_task(&f.domain, "task").unwrap().state, "running");
    assert_eq!(
        s.ledger_status(&f.domain, "task").unwrap()["attempts"][0]["artifacts"],
        json!([])
    );
}
#[test]
fn heartbeat_keeps_claim_duration_and_expired_check_cannot_resume() {
    let f = Fixture::new();
    let mut s = f.running();
    assert_eq!(
        s.heartbeat_lease(&f.domain, "task", "owner", 10).unwrap(),
        110
    );
    assert!(s.heartbeat_lease(&f.domain, "task", "other", 11).is_err());
    f.event(&mut s, 12, report());
    assert_eq!(
        s.heartbeat_lease(&f.domain, "task", "owner", 20).unwrap(),
        120
    );
    assert!(
        s.session_task(&f.domain, "task")
            .unwrap()
            .lease_owner
            .is_none()
    );
    assert_eq!(s.sweep_leases(&f.domain, 121, 3, 0).unwrap(), vec!["task"]);
    assert!(
        s.ledger_transition(
            &f.domain,
            &TransitionRequest {
                task_id: "task",
                clock: 121,
                actor: Actor::Core,
                event: Event::CheckRetry {
                    attempt: "attempt".into(),
                    retry_limit: 1,
                    feedback: "retry".into()
                }
            }
        )
        .is_err()
    );
    assert_eq!(
        s.ledger_status(&f.domain, "task").unwrap()["attempts"][0]["check_failures"],
        0
    );
}
#[test]
fn cancel_wait_and_queued_atomic_terminal_sequence() {
    let f = Fixture::new();
    let mut s = f.running();
    assert_eq!(
        f.event(
            &mut s,
            3,
            Event::Wait {
                owner: "owner".into(),
                reason: "input".into(),
                deadline: Some(30)
            }
        ),
        "waiting"
    );
    assert_eq!(
        f.event(
            &mut s,
            4,
            Event::Cancel {
                reason: "cancel_requested".into()
            }
        ),
        "cancelling"
    );
    assert_eq!(s.sweep_leases(&f.domain, 102, 3, 0).unwrap(), vec!["task"]);
    assert_eq!(
        f.event(
            &mut s,
            103,
            Event::HostTerminated {
                max_attempts: 3,
                not_before: 103
            }
        ),
        "cancelled"
    );
    s.create_session_task(&f.domain, "queued", &"worker".parse().unwrap(), 104)
        .unwrap();
    let result = s
        .ledger_transition(
            &f.domain,
            &TransitionRequest {
                task_id: "queued",
                clock: 105,
                actor: Actor::Operator,
                event: Event::Cancel {
                    reason: "cancel_requested".into(),
                },
            },
        )
        .unwrap();
    assert_eq!(result.state, "cancelled");
}
