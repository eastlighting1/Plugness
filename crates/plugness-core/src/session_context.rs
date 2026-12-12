//! Current Ledger facts for reinjection, captured in one read transaction.
use crate::{
    session_store::{self, Error, Task},
    sqlite_store::Store,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
pub struct Summary {
    pub task: Task,
    pub parent: Option<String>,
    pub check: Value,
    pub artifacts: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn repair_context_joins_exact_check_details_without_trusting_foreign_feedback() {
        let root=std::env::temp_dir().join(format!("plugness-check-feedback-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
        let _cleanup=Cleanup(root.clone());
        let domain="default".parse().unwrap();
        let mut store=Store::open(&root,&domain,Default::default()).unwrap();
        store.connection.execute_batch("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin,epoch,lease_owner,lease_expires) VALUES('default','task','worker','running',1,1,'plugness',1,'owner',1000); INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'session','codex','fixture',1);").unwrap();
        let mut event=plugness_ir::trail_record::Event{kind:"check_result".into(),time:2,session:Some("session".into()),
            task:Some("task".into()),attempt:Some("attempt".into()),actor:"plugness".into(),live_revision:0,
            payload:json!({"result":"fail"})};
        let seq=store.append_masked_event(&domain,&event).unwrap()["seq"].as_u64().unwrap();
        let details=json!({"event":"output_check_details","check_result_ref":seq,"check":"output",
            "result":{"result":"fail","schema_result":"fail","pointers":["/validation"],"command_result":[],"reason":"schema_invalid"}});
        event.kind="host_event".into();event.payload=details.clone();
        store.append_masked_event(&domain,&event).unwrap();
        event.actor="host".into();event.payload["result"]["pointers"]=json!(["/forged"]);
        store.append_masked_event(&domain,&event).unwrap();
        event.actor="plugness".into();event.attempt=Some("other-attempt".into());
        store.append_masked_event(&domain,&event).unwrap();
        let context=store.session_context(&domain,"task","attempt","session").unwrap();
        assert_eq!(context.check["result"],"fail");
        assert_eq!(context.check["details"],details);
        event.kind="check_result".into();event.actor="plugness".into();event.attempt=Some("attempt".into());
        event.payload=json!({"result":"pass"});store.append_masked_event(&domain,&event).unwrap();
        let context=store.session_context(&domain,"task","attempt","session").unwrap();
        assert_eq!(context.check,json!({"result":"pass"}));
        let shield=json!({"direction":"output","result":"block","artifact_version":"v2",
            "reason":"output_shield_block","findings":[{"rule":"forbidden","location":"src/a:after"}]});
        event.kind="shield".into();event.payload=shield.clone();
        store.append_masked_event(&domain,&event).unwrap();
        for (actor,attempt,version) in [("host","attempt","v2"),("plugness","other","v2"),("plugness","attempt","other-version")] {
            event.actor=actor.into();event.attempt=Some(attempt.into());event.payload=shield.clone();
            event.payload["artifact_version"]=json!(version);event.payload["reason"]=json!("wrong-match");
            store.append_masked_event(&domain,&event).unwrap();
        }
        event.kind="check_result".into();event.actor="plugness".into();event.attempt=Some("attempt".into());
        event.payload=json!({"result":"fail","artifact_version":"v2"});store.append_masked_event(&domain,&event).unwrap();
        event.kind="shield".into();event.payload=shield.clone();event.payload["reason"]=json!("too-late");
        store.append_masked_event(&domain,&event).unwrap();
        let context=store.session_context(&domain,"task","attempt","session").unwrap();
        assert_eq!(context.check["details"],json!({"event":"output_shield_details","artifact_version":"v2",
            "reason":"output_shield_block","findings":shield["findings"]}));
    }
}
impl Store {
    pub fn session_context(
        &mut self,
        domain: &DomainId,
        task: &str,
        attempt: &str,
        session: &str,
    ) -> Result<Summary, Error> {
        self.check_domain(domain)?;
        let tx = self.connection.transaction()?;
        let task = session_store::read(&tx, domain, task)?;
        let artifacts:Option<String>=tx.query_row("SELECT artifact_keys FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND session_id=?4 AND ended IS NULL",params![domain.as_str(),task.id,attempt,session],|r|r.get(0)).optional()?;
        let artifacts = serde_json::from_str::<Vec<String>>(
            &artifacts.ok_or(Error::Rejected("attempt_inactive"))?,
        )
        .map_err(|_| Error::InvalidInput)?;
        let parent = tx.query_row(
            "SELECT parent_task_id FROM tasks WHERE domain=?1 AND task_id=?2",
            params![domain.as_str(), task.id],
            |r| r.get(0),
        )?;
        let latest:Option<(u64,String)>=tx.query_row("SELECT seq,payload FROM trail WHERE domain=?1 AND task=?2 AND type='check_result' ORDER BY seq DESC LIMIT 1",params![domain.as_str(),task.id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        let check = if let Some((seq,payload))=latest {
            let mut check:Value=serde_json::from_str(&payload).map_err(|_|Error::InvalidInput)?;
            // Join the specific Core check result, not an arbitrary host/user
            // message or a previous attempt's unrelated repair feedback.
            let details:Option<String>=tx.query_row("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND actor='plugness' AND type='host_event' AND json_extract(payload,'$.event')='output_check_details' AND json_extract(payload,'$.check_result_ref')=?4 ORDER BY seq DESC LIMIT 1",params![domain.as_str(),task.id,attempt,seq],|r|r.get(0)).optional()?;
            if let Some(details)=details {
                let details:Value=serde_json::from_str(&details).map_err(|_|Error::InvalidInput)?;
                if !check.is_object(){return Err(Error::InvalidInput);}
                check["details"]=details;
            } else if check["result"]=="fail" {
                if let Some(version)=check["artifact_version"].as_str() {
                    let shield:Option<String>=tx.query_row("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND actor='plugness' AND type='shield' AND seq<?4 AND json_extract(payload,'$.direction')='output' AND json_extract(payload,'$.result')='block' AND json_extract(payload,'$.artifact_version')=?5 ORDER BY seq DESC LIMIT 1",params![domain.as_str(),task.id,attempt,seq,version],|r|r.get(0)).optional()?;
                    if let Some(shield)=shield {
                        let shield:Value=serde_json::from_str(&shield).map_err(|_|Error::InvalidInput)?;
                        check["details"]=serde_json::json!({"event":"output_shield_details","artifact_version":shield["artifact_version"],"reason":shield["reason"],"findings":shield["findings"]});
                    }
                }
            }
            check
        } else {Value::Null};
        tx.commit()?;
        Ok(Summary {
            task,
            parent,
            check,
            artifacts,
        })
    }
}
