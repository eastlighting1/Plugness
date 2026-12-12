//! Connection-owned replay cursors; events are sourced only from committed masked Trail rows.
use super::*;
#[derive(Default)]
pub struct Subscriptions {
    next: u64,
    rows: std::collections::BTreeMap<String, (String, u64)>,
}
impl Subscriptions {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn subscribe(&mut self, session: String, after: u64) -> Result<Value, RpcError> {
        if self.rows.len() >= 64 {
            return Err(protocol(-32015, "ipc_busy"));
        }
        self.next = self
            .next
            .checked_add(1)
            .ok_or_else(|| protocol(-32015, "ipc_busy"))?;
        let id = format!("sub-{}", self.next);
        self.rows.insert(id.clone(), (session, after));
        Ok(ok(json!({"subscription":id})))
    }
    pub fn unsubscribe(&mut self, id: &str) -> Value {
        ok(json!({"removed":self.rows.remove(id).is_some()}))
    }
}
impl Service<'_> {
    pub(super) fn event_call(
        &mut self,
        gate: &Gate<'_>,
        method: &str,
        p: &Value,
    ) -> Result<Value, RpcError> {
        gate.operator()
            .map_err(|_| protocol(-32013, "ipc_forbidden"))?
            .run(|| {
                let mut subscriptions = gate
                    .subscriptions
                    .lock()
                    .map_err(|_| protocol(-32603, "internal_error"))?;
                if method == "events.unsubscribe" {
                    strict(p, &["subscription"], &["subscription"])?;
                    return Ok(subscriptions.unsubscribe(text(p, "subscription")?));
                }
                strict(p, &["session", "from_seq"], &["session"])?;
                let session = text(p, "session")?;
                let exists: u64 = self
                    .store
                    .connection
                    .query_row(
                        "SELECT COUNT(*) FROM attempts WHERE domain=?1 AND session_id=?2",
                        rusqlite::params![self.domain.as_str(), session],
                        |r| r.get(0),
                    )
                    .map_err(|_| protocol(-32603, "store_failed"))?;
                if exists == 0 {
                    return Ok(failure("session_absent"));
                }
                let after = match p.get("from_seq") {
                    Some(Value::Number(n)) => n
                        .as_u64()
                        .ok_or_else(|| protocol(-32602, "invalid_params"))?,
                    None | Some(Value::Null) => self
                        .store
                        .connection
                        .query_row(
                            "SELECT COALESCE(MAX(seq),0) FROM trail WHERE domain=?1",
                            [self.domain.as_str()],
                            |r| r.get(0),
                        )
                        .map_err(|_| protocol(-32603, "store_failed"))?,
                    _ => return Err(protocol(-32602, "invalid_params")),
                };
                subscriptions.subscribe(session.into(), after)
            })
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?
    }
    pub(super) fn events(&mut self, gate: &Gate<'_>) -> Result<Vec<Message>, RpcError> {
        let mut subscriptions = gate
            .subscriptions
            .lock()
            .map_err(|_| protocol(-32603, "internal_error"))?;
        if subscriptions.rows.is_empty() {
            return Ok(Vec::new());
        }
        gate.operator().map_err(|_|protocol(-32012,"ipc_unauthorized"))?.run(||{
   let mut messages=Vec::new();let mut remove=Vec::new();let mut bytes=0usize;
   'subscriptions: for (id,(session,cursor)) in &mut subscriptions.rows {
     let mut q=self.store.connection.prepare("SELECT seq,time,type,payload FROM trail WHERE domain=?1 AND seq>?2 AND (session=?3 OR task IN (SELECT task_id FROM attempts WHERE domain=?1 AND session_id=?3)) ORDER BY seq LIMIT 10001").map_err(|_|protocol(-32603,"store_failed"))?;
     let rows=q.query_map(rusqlite::params![self.domain.as_str(),*cursor,session.as_str()],|r|Ok((r.get::<_,u64>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).map_err(|_|protocol(-32603,"store_failed"))?.collect::<Result<Vec<_>,_>>().map_err(|_|protocol(-32603,"store_failed"))?;
     if rows.len()>10000 {let seq=rows.last().unwrap().0;messages.push(notification(id,session,self.domain.as_str(),seq,self.clock,"error",json!({"plg":"PLG-9056","reason":"events_dropped","message":"subscription overflow; resume with from_seq"})));remove.push(id.clone());continue;}
     for (seq,time,kind,raw) in rows.into_iter().take(128){let mut payload:Value=serde_json::from_str(&raw).map_err(|_|protocol(-32603,"trail_invalid"))?;if kind=="approval_request"{if let Some(source)=payload["decision_seq"].as_u64(){let raw:Option<String>=self.store.connection.query_row("SELECT payload FROM trail WHERE domain=?1 AND seq=?2 AND type='decision'",rusqlite::params![self.domain.as_str(),source],|r|r.get(0)).ok();if let Some(raw)=raw{if let Ok(source)=serde_json::from_str::<Value>(&raw){payload["tool"]=source["tool"].clone();payload["command"]=source["tool_input"]["command"].clone();}}}}
if let Some((kind,data))=project(&kind,&payload){let message=notification(id,session,self.domain.as_str(),seq,time,kind,data);let length=match plugness_ir::ipc_wire::encode_line(&message){Ok(line)=>line.len(),Err(_)=>{messages.push(notification(id,session,self.domain.as_str(),seq,self.clock,"error",json!({"plg":"PLG-9056","reason":"events_dropped","message":"event exceeds frame limit"})));remove.push(id.clone());break;}};if bytes+length>plugness_ir::ipc_wire::MAX_LINE_BYTES{break 'subscriptions;}bytes+=length;messages.push(message);}*cursor=seq;}
   }
   for id in remove {subscriptions.rows.remove(&id);}Ok(messages)
  }).map_err(|_|protocol(-32012,"ipc_unauthorized"))?
    }
}
fn notification(
    id: &str,
    session: &str,
    domain: &str,
    seq: u64,
    time: i64,
    kind: &str,
    data: Value,
) -> Message {
    Message::Notification {
        method: "event".into(),
        params: Some(
            json!({"subscription":id,"event":{"seq":seq,"time":rfc3339(time),"domain":domain,"session":session,"type":kind,"data":data}}),
        ),
    }
}
fn project<'a>(kind: &'a str, p: &Value) -> Option<(&'a str, Value)> {
    Some(match kind {
        "decision" => (
            "decision",
            json!({"tool":p["tool"],"decision":p["decision"],"rule_id":p["rule_id"],"reason":p["reason"],"live_revision":p["live_revision"]}),
        ),
        "approval_request" => (
            "approval_request",
            json!({"request_id":p["request_id"].as_str().or(p["approval_id"].as_str()).or(p["id"].as_str()),"tool":p["tool"],"command":p["command"],"summary":p["summary"],"expires":p["expires"].as_i64().map(rfc3339).map(Value::String).unwrap_or_else(||p["expires"].clone())}),
        ),
        "config_applied" => (
            "config_applied",
            json!({"revision":p["revision"],"changes":p["changes"]}),
        ),
        "state_transition" => (
            "state_change",
            json!({"from":p["from"],"to":p["to"],"reason":p["reason"]}),
        ),
        "check_result" => ("check", json!({"result":p["result"],"detail":p["detail"]})),
        "host_event" if p["event"] == "turn_started" => ("turn_started", json!({"turn":p["turn"]})),
        "host_event" if p["event"] == "turn_ended" => {
            ("turn_ended", json!({"turn":p["turn"],"usage":p["usage"]}))
        }
        "host_event" if p["event"] == "host_output" => (
            "host_output",
            json!({"stream":p["stream"],"text":p["text"]}),
        ),
        _ => return None,
    })
}
pub fn rfc3339(ms: i64) -> String {
    let day = ms.div_euclid(86400000);
    let z = day + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + i64::from(m <= 2);
    let secs = ms.rem_euclid(86400000) / 1000;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60,
        ms.rem_euclid(1000)
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn event_time_and_terminal_projection() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339(951782400000), "2000-02-29T00:00:00.000Z");
        let (kind, data) = project(
            "state_transition",
            &json!({"from":"cancelling","to":"cancelled","reason":"host_exited"}),
        )
        .unwrap();
        assert_eq!(kind, "state_change");
        assert_eq!(data["to"], "cancelled");
        assert!(project("write_intent", &json!({})).is_none());
    }
    #[test]
    fn bounded_subscription_ownership() {
        let mut s = Subscriptions::default();
        for _ in 0..64 {
            s.subscribe("session".into(), 0).ok().unwrap();
        }
        assert_eq!(s.subscribe("session".into(), 0).unwrap_err().code, -32015);
        assert_eq!(s.unsubscribe("sub-1")["data"]["removed"], true);
        assert_eq!(s.unsubscribe("sub-1")["data"]["removed"], false);
    }
}
