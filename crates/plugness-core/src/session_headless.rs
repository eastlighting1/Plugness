//! Atomic first-hook attachment. Host sessions do not acquire a driver lease.
use crate::{
    session_store::{self, Error},
    sqlite_store::Store,
    trail_store,
};
use plugness_ir::trail_record::Event;
use plugness_types::{DomainId, Name, Sha256};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::json;
pub struct Attach<'a> {
    pub task: &'a str,
    pub blueprint: &'a Name,
    pub session: &'a str,
    pub attempt: &'a str,
    pub host: &'a str,
    pub fingerprint: &'a Sha256,
    pub clock: i64,
    pub live_revision: i64,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Attached {
    pub attempt: String,
    pub created: bool,
}
/// Complete first-hook attachment using successful preflight and the host's
/// exact session ID. No driver claim, Workcell or host spawn is performed.
pub fn attach_prepared(
    prepared: &crate::session_preflight::Prepared,
    input: plugness_ir::fingerprint::Input<'_>,
    store: &mut Store,
    session: &str,
    attempt: &str,
    clock: i64,
) -> Result<Attached, Error> {
    if !matches!(
        input.launched_by,
        Some(plugness_ir::fingerprint::LaunchedBy::Host)
    ) || input
        .workcell
        .as_ref()
        .is_none_or(|w| w.mode != "none" || w.base_commit != "none")
    {
        return Err(Error::InvalidInput);
    }
    let session_name: Name = session.parse().map_err(|_| Error::InvalidInput)?;
    let revision = input
        .live_revision_at_start
        .filter(|r| session_store::time(*r))
        .ok_or(Error::InvalidInput)?;
    prepared
        .recheck()
        .map_err(|_| Error::Rejected("source_changed"))?;
    let existing_record =
        match crate::session_record::read(prepared.root(), prepared.domain(), &session_name) {
            Ok(record) => Some(record),
            Err(crate::session_record::Error::Missing) => None,
            Err(_) => return Err(Error::Rejected("session_record_failed")),
        };
    let (projection, fp) = prepared
        .fingerprint_with_knowledge(
            input,
            existing_record
                .as_ref()
                .map(|r| r["fingerprint"]["knowledge_index_version"].as_i64()),
        )
        .map_err(|_| Error::Rejected("fingerprint_failed"))?;
    let mut knowledge_pin = projection["knowledge_index_version"]
        .as_i64()
        .map(|version| {
            crate::session_knowledge_pin::StartupPin::acquire(
                prepared.root(),
                prepared.domain(),
                session,
                version,
            )
        })
        .transpose()
        .map_err(Error::Rejected)?;
    let request = Attach {
        task: prepared.task_id(),
        blueprint: prepared.blueprint(),
        session,
        attempt,
        host: prepared.host(),
        fingerprint: &fp,
        clock,
        live_revision: revision,
    };
    // Files are prepared first. A crash leaves inert files; no active Ledger
    // attachment is exposed until its task, attempt and audit commit together.
    crate::session_volume::Volume::open(prepared.root(), prepared.domain(), &session_name)
        .map_err(|_| Error::Rejected("session_volume_failed"))?;
    let hash = crate::brief_runtime::persist(prepared.root(), session, prepared.brief())
        .map_err(|_| Error::Rejected("brief_persist_failed"))?;
    let record = json!({"session_id":session,"domain":prepared.domain().as_str(),"blueprint":prepared.blueprint().as_str(),"snapshot_id":prepared.snapshot().as_str(),"task_id":prepared.task_id(),"attempt_id":attempt,"host":prepared.host(),"workcell":{"mode":"none","path":prepared.root(),"base_commit":"none"},"fingerprint":projection,"fingerprint_sha256":fp.as_str(),"brief_sha256":hash,"launched_by":"host","live_revision_at_start":revision,"copy_manifest":null});
    let bound_attempt =
        match crate::session_record::read(prepared.root(), prepared.domain(), &session_name) {
            Ok(existing) => {
                let mut identity = record.clone();
                identity["attempt_id"] = existing["attempt_id"].clone();
                if identity != existing {
                    return Err(Error::Rejected("session_identity_mismatch"));
                }
                existing["attempt_id"]
                    .as_str()
                    .ok_or(Error::InvalidInput)?
                    .to_owned()
            }
            Err(crate::session_record::Error::Missing) => {
                crate::session_record::create(
                    prepared.root(),
                    prepared.domain(),
                    &session_name,
                    &record,
                )
                .map_err(|_| Error::Rejected("session_record_failed"))?;
                attempt.to_owned()
            }
            Err(_) => return Err(Error::Rejected("session_record_failed")),
        };
    let handle = prepared.ir()["resources"]
        .as_array()
        .and_then(|rs| {
            rs.iter()
                .find(|r| r["kind"] == "Blueprint" && r["name"] == prepared.blueprint().as_str())
        })
        .and_then(|r| r["spec"]["handle"].as_str());
    let attached = store.attach_headless_with_handle(
        prepared.domain(),
        &Attach {
            attempt: &bound_attempt,
            ..request
        },
        handle,
    )?;
    if let Some(pin) = knowledge_pin.as_mut() {
        pin.commit();
    }
    Ok(attached)
}
impl Store {
    /// Call only after snapshot, Domain, Blueprint, Brief and capability preflight.
    /// A repeated first hook returns the original attempt without another Trail.
    pub fn attach_headless(
        &mut self,
        domain: &DomainId,
        r: &Attach<'_>,
    ) -> Result<Attached, Error> {
        self.attach_headless_with_handle(domain, r, None)
    }
    pub fn attach_headless_with_handle(
        &mut self,
        domain: &DomainId,
        r: &Attach<'_>,
        handle: Option<&str>,
    ) -> Result<Attached, Error> {
        self.check_domain(domain)?;
        if let Some(handle) = handle {
            crate::multiagent::handle(domain, handle)?;
        }
        if [r.task, r.session, r.attempt]
            .iter()
            .any(|s| !session_store::id(s))
            || !session_store::time(r.clock)
            || !session_store::time(r.live_revision)
            || !matches!(r.host, "claude" | "codex")
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing:Option<(String,String,String,String,String,i64)>=tx.query_row(
            "SELECT a.attempt_id,a.task_id,a.host,a.fingerprint,t.blueprint,a.started FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.session_id=?2 AND a.ended IS NULL",
            params![domain.as_str(),r.session],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?))).optional()?;
        let fingerprint = format!("sha256:{}", r.fingerprint.as_str());
        if let Some((attempt, task, host, fp, blueprint, started)) = existing {
            if task != r.task
                || host != r.host
                || fp != fingerprint
                || blueprint != r.blueprint.as_str()
                || started > r.clock
            {
                return Err(Error::Rejected("session_identity_mismatch"));
            }
            tx.commit()?;
            return Ok(Attached {
                attempt,
                created: false,
            });
        }
        let occupied: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2)",
            params![domain.as_str(), r.task],
            |row| row.get(0),
        )?;
        if occupied {
            return Err(Error::Rejected("task_identity_conflict"));
        }
        tx.execute("INSERT INTO tasks(domain,task_id,blueprint,state,attempt_count,created,updated,origin) VALUES(?1,?2,?3,'running',1,?4,?4,'host')",params![domain.as_str(),r.task,r.blueprint.as_str(),r.clock])?;
        crate::session_store::advance_main_epoch_in(&tx, domain, r.task, r.clock)?;
        tx.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,last_heartbeat) VALUES(?1,?2,?3,1,?4,?5,?6,?7,?7)",params![domain.as_str(),r.attempt,r.task,r.session,r.host,fingerprint,r.clock])?;
        if let Some(handle) = handle {
            let active:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM handles WHERE domain=?1 AND handle=?2 AND session_id IS NOT NULL)",params![domain.as_str(),handle],|r|r.get(0))?;
            if active {
                return Err(Error::Rejected("handle_in_use"));
            }
            tx.execute("INSERT INTO handles(domain,handle,session_id,task_id,version,updated) VALUES(?1,?2,?3,?4,1,?5) ON CONFLICT(domain,handle) DO UPDATE SET session_id=excluded.session_id,task_id=excluded.task_id,version=handles.version+1,updated=excluded.updated",params![domain.as_str(),handle,r.session,r.task,r.clock])?;
            crate::multiagent::audit(
                &tx,
                domain,
                r.clock,
                "state_transition",
                Some(r.task),
                r.live_revision as u64,
                json!({"handle":handle,"old_session":null,"new_session":r.session}),
            )?;
        }
        trail_store::append_in(
            &tx,
            domain,
            &Event {
                kind: "session_start".into(),
                time: r.clock,
                session: Some(r.session.into()),
                task: Some(r.task.into()),
                attempt: Some(r.attempt.into()),
                actor: "host".into(),
                live_revision: r.live_revision as u64,
                payload: json!({"launched_by":"host","workcell":"none","fingerprint":fingerprint,"blueprint":r.blueprint.as_str(),"origin":"host"}),
            },
        )?;
        tx.commit()?;
        Ok(Attached {
            attempt: r.attempt.into(),
            created: true,
        })
    }
}
