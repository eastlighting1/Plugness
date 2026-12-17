//! Trail pages and ledger entries for people. `--json` keeps every field.
use serde_json::Value;
use std::fmt::Write as _;

fn word<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("-")
}
fn short(digest: &str) -> String {
    let plain = digest.strip_prefix("sha256:").unwrap_or(digest);
    if plain.len() < 16 || !plain.bytes().all(|b| b.is_ascii_hexdigit()) {
        return digest.to_owned();
    }
    format!("sha256:{}", &plain[..12])
}
/// One line of one Trail text. Records hold text from tools and people, so
/// nothing in it may start a line or move the cursor of a terminal.
fn line(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    match clean.char_indices().nth(200) {
        Some((end, _)) => format!("{}…", &clean[..end]),
        None => clean,
    }
}
/// `approve --list` for people.
pub(crate) fn approvals(data: &Value) -> Option<String> {
    let rows = data["requests"].as_array()?;
    if rows.is_empty() {
        return Some("No open requests\n".into());
    }
    let now = crate::ipc_runtime::unix_millis().ok()?;
    let mut out = String::new();
    for row in rows {
        let who = row["handle"].as_str().or(row["session"].as_str().filter(|s| !s.is_empty()));
        let left = row["expires"].as_i64()?.saturating_sub(now).max(0) / 1000;
        let left = match left {
            0..120 => format!("{left}s"),
            120..7200 => format!("{}m", left / 60),
            _ => format!("{}h", left / 3600),
        };
        let summary: String = word(row, "summary")
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let _ = writeln!(
            out,
            "{}  {}  {summary}  expires in {left}",
            word(row, "request_id"),
            who.unwrap_or("-"),
        );
    }
    Some(out)
}
/// What the record is about, how it ended, and what explains it.
fn parts(kind: &str, p: &Value) -> (String, String, String) {
    let arrow = |from: &str, to: &str| format!("{} → {}", word(p, from), word(p, to));
    let reason = p["reason"].as_str().unwrap_or_default().to_owned();
    match kind {
        "decision" => {
            let rule = match p["rule_id"].as_str() {
                Some(rule) => format!("rule {rule}"),
                None => reason,
            };
            let what = p["tool"].as_str().or(p["phase"].as_str()).unwrap_or("-");
            (what.into(), word(p, "decision").into(), rule)
        }
        "delegation" => match p["step"].as_str() {
            Some("link") => (
                arrow("caller", "callee"),
                "link".into(),
                format!("depth {}", p["depth"]),
            ),
            Some("link_end") => (arrow("caller", "callee"), word(p, "result").into(), reason),
            step => (
                format!("→ {}", word(p, "target")),
                step.unwrap_or("-").into(),
                p["task_type"].as_str().unwrap_or_default().to_owned(),
            ),
        },
        "message" if p["dead_letter"] == true => {
            (word(p, "message_id").into(), "dead_letter".into(), reason)
        }
        "message" if p["to"].is_string() => (arrow("from", "to"), word(p, "type").into(), reason),
        "message" => (
            word(p, "type").into(),
            String::new(),
            p["summary"].as_str().or(p["text"].as_str()).unwrap_or_default().into(),
        ),
        "artifact" => (
            word(p, "key").into(),
            word(p, "op").into(),
            p["checksum"].as_str().map(short).unwrap_or_default(),
        ),
        "state_transition" if p["to"].is_string() => (arrow("from", "to"), String::new(), reason),
        "state_transition" => (word(p, "handle").into(), word(p, "new_session").into(), reason),
        "session_start" => (
            word(p, "blueprint").into(),
            String::new(),
            format!("snapshot {}", short(word(p, "snapshot_id"))),
        ),
        "shield" => {
            let source = p["source"].as_str().or(p["phase"].as_str()).unwrap_or("delivery");
            let mut found: Vec<String> = p["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| format!("{} {}", word(f, "rule"), word(f, "location")))
                .collect();
            found.dedup();
            let why = if found.is_empty() { reason } else { found.join(", ") };
            (format!("{} {source}", word(p, "direction")), word(p, "result").into(), why)
        }
        "egress" => (
            format!("{} {}", word(p, "method"), word(p, "host")),
            word(p, "decision").into(),
            if p["phase"] == "complete" { "completed".into() } else { reason },
        ),
        "acceptance" => (
            format!("by {}", word(p, "accepted_by")),
            String::new(),
            p["rationale"].as_str().unwrap_or_default().into(),
        ),
        "alarm" => (
            word(p, "alarm_id").into(),
            word(p, "state").into(),
            format!("value {}, threshold {}", p["value"], p["threshold"]),
        ),
        "approval_request" => (
            word(p, "approval_id").into(),
            "requested".into(),
            p["summary"].as_str().unwrap_or_default().into(),
        ),
        "approval_decision" => (
            word(p, "approval_id").into(),
            word(p, "outcome").into(),
            format!("by {}", word(p, "decided_by")),
        ),
        "write_intent" | "write_result" => {
            let tool = match p["connector"].as_str() {
                Some(connector) => format!("{connector}.{}", word(p, "tool")),
                None => word(p, "tool").to_owned(),
            };
            let key = format!("key {}", word(p, "idempotency_key"));
            (tool, p["outcome"].as_str().unwrap_or_default().into(), key)
        }
        _ => {
            let name = ["event", "type", "operation", "command", "kind", "method", "connector"]
                .iter()
                .find_map(|key| p[*key].as_str());
            let changed = p["keys"].as_object().map(|keys| {
                keys.keys().map(String::as_str).collect::<Vec<_>>().join(", ")
            });
            let result = p["result"].as_str().or(p["outcome"].as_str()).or(p["phase"].as_str());
            let what = match (&changed, name, p["tool"].as_str()) {
                (Some(changed), ..) => changed.clone(),
                (None, Some("connector"), Some(tool)) => {
                    format!("{}.{tool}", word(p, "connector"))
                }
                (None, Some(name), _) => name.to_owned(),
                _ => String::new(),
            };
            let why = p["error"].as_str().map_or(reason, str::to_owned);
            (what, result.unwrap_or_default().to_owned(), why)
        }
    }
}
fn when(ms: i64) -> String {
    crate::extension_runtime::rfc3339(ms).unwrap_or_default()
}
/// `trail query`: one line for each record.
pub(crate) fn records(records: &[Value]) -> String {
    let mut rows = Vec::with_capacity(records.len());
    for record in records {
        let kind = record["type"].as_str().unwrap_or("-");
        let (what, result, why) = if record["payload"].is_object() {
            parts(kind, &record["payload"])
        } else {
            ("(payload removed)".into(), String::new(), String::new())
        };
        let time = record["time"].as_i64().map(when).unwrap_or_default();
        rows.push([
            format!("seq {}", record["seq"]),
            time,
            kind.to_owned(),
            line(&what),
            line(&result),
            format!("live_rev {}", record["live_revision"]),
            line(&why),
        ]);
    }
    table(&rows)
}
fn table<const N: usize>(rows: &[[String; N]]) -> String {
    let width: Vec<usize> = (0..N)
        .map(|i| rows.iter().map(|r| r[i].chars().count().min(60)).max().unwrap_or(0))
        .collect();
    rows.iter()
        .map(|row| {
            let cells = row.iter().zip(&width).filter(|(_, w)| **w > 0);
            let cells: Vec<String> = cells.map(|(cell, w)| format!("{cell:<w$}")).collect();
            cells.join("  ").trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
/// `trail verify`: the size, the end and the state of each chain.
pub(crate) fn chains(domains: &[Value]) -> String {
    let mut out = String::new();
    for item in domains {
        let count = item["records"].as_u64().unwrap_or(0);
        let range = if count > 0 { format!(", seq 1..{count}") } else { String::new() };
        let head = item["head_hash"].as_str().map(|h| format!(", head {h}")).unwrap_or_default();
        let state = item["cause"].as_str().unwrap_or("ok");
        let at = item["first_mismatch_seq"].as_u64().map(|s| format!(" at seq {s}")).unwrap_or_default();
        let _ = write!(out, "trail {}: {count} records{range}{head}\nchain: {state}{at}\n", word(item, "domain"));
    }
    out.trim_end().to_owned()
}
/// `ledger show`: one task, what came of it, and what was said about it.
pub(crate) fn task(data: &Value) -> Option<String> {
    let task = data["task"].as_object().map(|_| &data["task"])?;
    let mut rows: Vec<[String; 2]> = Vec::new();
    let mut row = |name: &str, text: String| rows.push([name.to_owned(), line(&text)]);
    let owner = task["handle"].as_str().or(task["blueprint"].as_str()).unwrap_or("-");
    let kind = task["task_type"].as_str().map(|k| format!("{k}   ")).unwrap_or_default();
    row("task", format!("{}   {kind}{owner}", word(task, "task_id")));
    let state = match (data["accepted_by"].as_str(), task["reason"].as_str()) {
        (Some(by), _) if task["state"] == "done" => format!("done (accepted by {by})"),
        (_, Some(reason)) => format!("{} ({reason})", word(task, "state")),
        _ if task["state"] == "checking" && data["check"]["result"] == "pass" => {
            "checking (submitted, awaiting acceptance)".into()
        }
        _ => word(task, "state").into(),
    };
    row("state", state);
    if let Some(parent) = task["parent_task_id"].as_str() {
        row("parent", parent.into());
    }
    if task["contract_version"].as_u64().is_some_and(|v| v > 1) {
        row("contract", format!("v{}", task["contract_version"]));
    }
    let attempts = data["attempts"].as_array().map(Vec::as_slice).unwrap_or_default();
    row("attempts", task["attempt_count"].to_string());
    for attempt in attempts {
        let end = attempt["outcome"].as_str().unwrap_or("open");
        let when = attempt["ended"].as_str().or(attempt["started"].as_str()).unwrap_or("-");
        row("", format!("{}   {end} {when}   session {}", word(attempt, "attempt_id"), word(attempt, "session_id")));
    }
    if data["check"].is_object() {
        let check = &data["check"];
        let mut text = check["name"].as_str().map(|n| format!("{n}   ")).unwrap_or_default();
        text.push_str(word(check, "result"));
        for command in check["commands"].as_array().into_iter().flatten() {
            let _ = write!(text, "   {} exit {}", word(command, "id"), command["exit_code"]);
        }
        row("check", text);
    }
    let mut keys: Vec<&str> = attempts
        .iter()
        .flat_map(|a| a["artifact_keys"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    keys.dedup();
    if !keys.is_empty() {
        row("artifacts", keys.join("   "));
    }
    if let Some(cost) = task["cost_usd"].as_str().and_then(|c| c.parse::<f64>().ok()).filter(|c| *c > 0.0) {
        row("cost", format!("${cost:.2}"));
    }
    if let Some(children) = data["children"].as_object().filter(|c| !c.is_empty()) {
        let counts: Vec<String> = children.iter().map(|(state, n)| format!("{n} {state}")).collect();
        row("children", counts.join(" · "));
    }
    for review in data["reviews"].as_array().into_iter().flatten() {
        let said = &review["result"];
        let verdict = said["verdict"].as_str().map(|v| format!("   verdict {v}"));
        let state = format!("   {}", word(review, "state"));
        row("review", format!("{}{}", word(review, "task_id"), verdict.unwrap_or(state)));
        for (key, label) in [("findings", "finding"), ("unchecked_items", "unchecked")] {
            for item in said[key].as_array().into_iter().flatten().filter_map(Value::as_str) {
                row("", format!("{label}: {item}"));
            }
        }
    }
    Some(table(&rows) + "\n")
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn a_decision_names_tool_result_rule_and_revision() {
        let text = records(&[
            json!({"seq":7,"time":0,"type":"decision","live_revision":41,"payload":{"tool":"settle.get_status","decision":"allow","rule_id":"p/read-status"}}),
            json!({"seq":8,"time":0,"type":"delegation","live_revision":41,"payload":{"step":"link","caller":"settlement@payments","callee":"fx-rate@payments","depth":1}}),
            json!({"seq":9,"time":0,"type":"message","live_revision":41,"payload":{"type":"feedback","text":"one\ntwo\u{1b}[2J"}}),
            json!({"seq":10,"time":0,"type":"message","live_revision":41,"payload":null}),
        ]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4);
        for expected in ["seq 7", "settle.get_status", "allow", "rule p/read-status", "live_rev 41"] {
            assert!(lines[0].contains(expected), "{}", lines[0]);
        }
        assert!(lines[1].contains("settlement@payments → fx-rate@payments"));
        assert!(!text.contains('\u{1b}'));
        assert!(lines[3].contains("payload removed"));
    }
    #[test]
    fn a_broken_chain_names_its_place() {
        assert_eq!(
            chains(&[
                json!({"domain":"payments","records":84,"head_hash":"sha256:ab","cause":null,"first_mismatch_seq":null}),
                json!({"domain":"shop","records":2,"head_hash":null,"cause":"hash_mismatch","first_mismatch_seq":2}),
            ]),
            "trail payments: 84 records, seq 1..84, head sha256:ab\nchain: ok\ntrail shop: 2 records, seq 1..2\nchain: hash_mismatch at seq 2"
        );
    }
    #[test]
    fn a_task_shows_its_review() {
        let text = task(&json!({
            "task":{"task_id":"shop-412.1","handle":"implementer@shop","task_type":"bugfix","state":"done","reason":null,"parent_task_id":"shop-412","contract_version":1,"attempt_count":1,"cost_usd":"0.000000"},
            "attempts":[{"attempt_id":"a1","outcome":"submitted","ended":"t","session_id":"s","artifact_keys":["shop/shop-412.1/workcell.diff"]}],
            "accepted_by":"lead@shop",
            "check":{"name":"code-check","result":"pass","commands":[{"id":"regression","exit_code":0}]},
            "reviews":[{"task_id":"shop-412.2","state":"done","result":{"verdict":"approve","findings":["f"],"unchecked_items":["u"]}}]
        }))
        .unwrap();
        for expected in ["done (accepted by lead@shop)", "regression exit 0", "verdict approve", "finding: f", "unchecked: u"] {
            assert!(text.contains(expected), "{text}");
        }
    }
}
