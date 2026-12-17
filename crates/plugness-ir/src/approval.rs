//! Pure approval values and lifecycle. These values are not authorization receipts.
use crate::canonical::{self, MAX_SAFE_INTEGER};
use plugness_types::{DomainId, Name, Sha256};
use serde_json::json;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vocabulary {
    A3,
    C,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ask,
    LiveChange,
    Reconcile,
    RouteReview,
}
impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::LiveChange => "live_change",
            Self::Reconcile => "reconcile",
            Self::RouteReview => "route_review",
        }
    }
    pub fn parse_external(value: &str, vocabulary: Vocabulary) -> Result<Self, &'static str> {
        if vocabulary == Vocabulary::A3 && value == "tool_call" {
            Ok(Self::Ask)
        } else {
            value.parse()
        }
    }
}
impl FromStr for Kind {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "ask" => Ok(Self::Ask),
            "live_change" => Ok(Self::LiveChange),
            "reconcile" => Ok(Self::Reconcile),
            "route_review" => Ok(Self::RouteReview),
            _ => Err("invalid_approval_kind"),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending,
    Approved,
    Denied,
    Timeout,
    Cancelled,
    Consumed,
}
impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Denied => "denied",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::Consumed => "consumed",
        }
    }
    pub fn parse_external(value: &str, vocabulary: Vocabulary) -> Result<Self, &'static str> {
        match (vocabulary, value) {
            (Vocabulary::A3, "expired") | (Vocabulary::C, "timed_out") => Ok(Self::Timeout),
            _ => value.parse(),
        }
    }
}
impl FromStr for Status {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pending" => Ok(Self::Pending),
            "approved" => Ok(Self::Approved),
            "denied" => Ok(Self::Denied),
            "timeout" => Ok(Self::Timeout),
            "cancelled" => Ok(Self::Cancelled),
            "consumed" => Ok(Self::Consumed),
            _ => Err("invalid_approval_status"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ApprovalId(String);
impl ApprovalId {
    pub fn from_sequence(sequence: u64) -> Result<Self, &'static str> {
        if sequence == 0 || sequence > MAX_SAFE_INTEGER as u64 {
            return Err("invalid_approval_id");
        }
        Ok(Self(format!("apr-{sequence}")))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn sequence(&self) -> u64 {
        self.0[4..].parse().expect("validated approval ID")
    }
}
impl FromStr for ApprovalId {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let sequence = value.strip_prefix("apr-").ok_or("invalid_approval_id")?;
        if sequence.is_empty()
            || sequence.len() > 16
            || sequence.starts_with('0')
            || !sequence.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err("invalid_approval_id");
        }
        Self::from_sequence(sequence.parse().map_err(|_| "invalid_approval_id")?)
    }
}
pub fn validate_summary(summary: &str) -> Result<(), &'static str> {
    if summary.chars().take(501).count() > 500 {
        Err("approval_summary_too_long")
    } else {
        Ok(())
    }
}

/// Source metadata must come from the validated persisted ask record, not a
/// callback or caller-created permission object. Digest construction is pure.
pub struct AskSubject<'a> {
    pub domain: &'a DomainId,
    pub session: &'a Name,
    pub tool: &'a str,
    pub input_digest: &'a Sha256,
    pub snapshot_id: &'a Sha256,
    pub decision_seq: u64,
    pub rule_id: Option<&'a str>,
    pub role: &'a str,
    pub task: Option<&'a str>,
    pub attempt: Option<&'a str>,
    pub host: &'a str,
    pub phase: &'a str,
}
impl AskSubject<'_> {
    pub fn digest(&self) -> Result<Sha256, &'static str> {
        ApprovalId::from_sequence(self.decision_seq)?;
        text(self.tool)?;
        if let Some(rule) = self.rule_id {
            text(rule)?;
        }
        if let Some(attempt) = self.attempt {
            text(attempt)?;
        }
        if let Some(task) = self.task {
            if !crate::brief_render::valid_task_id(task) {
                return Err("invalid_approval_task");
            }
        }
        if !matches!(self.role, "main" | "sub") {
            return Err("invalid_approval_role");
        }
        if !matches!(self.host, "claude" | "codex") {
            return Err("invalid_approval_host");
        }
        if !matches!(
            self.phase,
            "pre_tool"
                | "approval_request"
                | "connector_call"
                | "proxy_request"
                | "link_call"
                | "delegate"
        ) {
            return Err("invalid_approval_phase");
        }
        canonical::hash(&json!({"kind":"ask","domain":self.domain.as_str(),"session":self.session.as_str(),"tool":self.tool,"input_digest":self.input_digest.as_str(),"snapshot_id":self.snapshot_id.as_str(),"decision_seq":self.decision_seq,"rule_id":self.rule_id,"role":self.role,"task":self.task,"attempt":self.attempt,"host":self.host,"phase":self.phase}))
            .map_err(|_|"invalid_approval_subject")?.parse().map_err(|_|"invalid_approval_subject")
    }
}
fn text(value: &str) -> Result<(), &'static str> {
    if value.is_empty() || value.len() > 4096 || value.chars().any(char::is_control) {
        Err("invalid_approval_text")
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub id: ApprovalId,
    pub kind: Kind,
    pub status: Status,
    pub subject_digest: Sha256,
    pub requested: i64,
    pub expires: i64,
    pub decided: Option<i64>,
    pub consumed: Option<i64>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    Approve,
    Deny,
    Cancel,
}

impl Record {
    pub fn pending(
        id: ApprovalId,
        kind: Kind,
        subject_digest: Sha256,
        requested: i64,
        expires: i64,
    ) -> Result<Self, &'static str> {
        let value = Self {
            id,
            kind,
            status: Status::Pending,
            subject_digest,
            requested,
            expires,
            decided: None,
            consumed: None,
        };
        value.validate()?;
        Ok(value)
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        clock(self.requested)?;
        clock(self.expires)?;
        if self.expires <= self.requested {
            return Err("invalid_approval_window");
        }
        if let Some(decided) = self.decided {
            clock(decided)?;
            if decided < self.requested {
                return Err("invalid_approval_time");
            }
        }
        if let Some(consumed) = self.consumed {
            clock(consumed)?;
        }
        let valid = match self.status {
            Status::Pending => self.decided.is_none() && self.consumed.is_none(),
            Status::Approved | Status::Denied | Status::Cancelled => {
                self.decided.is_some_and(|time| time < self.expires) && self.consumed.is_none()
            }
            Status::Timeout => {
                self.decided.is_some_and(|time| time >= self.expires) && self.consumed.is_none()
            }
            Status::Consumed => self
                .decided
                .zip(self.consumed)
                .is_some_and(|(decided, consumed)| decided <= consumed && consumed < self.expires),
        };
        if valid {
            Ok(())
        } else {
            Err("invalid_approval_state")
        }
    }
}
fn clock(value: i64) -> Result<(), &'static str> {
    if (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&value) {
        Ok(())
    } else {
        Err("invalid_approval_clock")
    }
}

/// Pure proposed transition; persistence must CAS the prior status atomically.
pub fn respond(record: &Record, response: Response, now: i64) -> Result<Record, &'static str> {
    record.validate()?;
    clock(now)?;
    if now < record.requested {
        return Err("approval_clock_regressed");
    }
    if record.status != Status::Pending {
        return Err("approval_already_decided");
    }
    let mut next = record.clone();
    next.status = if now >= record.expires {
        Status::Timeout
    } else {
        match response {
            Response::Approve => Status::Approved,
            Response::Deny => Status::Denied,
            Response::Cancel => Status::Cancelled,
        }
    };
    next.decided = Some(now);
    Ok(next)
}
/// Matching digest and approved state are necessary, not authentication proof.
pub fn consume(record: &Record, expected: &Sha256, now: i64) -> Result<Record, &'static str> {
    record.validate()?;
    clock(now)?;
    if record.status != Status::Approved {
        return Err("approval_not_approved");
    }
    if now < record.decided.expect("validated approved state") {
        return Err("approval_clock_regressed");
    }
    if now >= record.expires {
        return Err("approval_expired");
    }
    if &record.subject_digest != expected {
        return Err("approval_subject_mismatch");
    }
    let mut next = record.clone();
    next.status = Status::Consumed;
    next.consumed = Some(now);
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pending() -> Record {
        Record::pending(
            "apr-1".parse().unwrap(),
            Kind::Ask,
            "a".repeat(64).parse().unwrap(),
            100,
            200,
        )
        .unwrap()
    }
    #[test]
    fn canonical_vocabulary_does_not_silently_accept_external_aliases() {
        for status in [
            Status::Pending,
            Status::Approved,
            Status::Denied,
            Status::Timeout,
            Status::Cancelled,
            Status::Consumed,
        ] {
            assert_eq!(status.as_str().parse(), Ok(status));
        }
        for kind in [Kind::Ask, Kind::LiveChange, Kind::Reconcile] {
            assert_eq!(kind.as_str().parse(), Ok(kind));
        }
        assert!("expired".parse::<Status>().is_err());
        assert!("timed_out".parse::<Status>().is_err());
        assert!("tool_call".parse::<Kind>().is_err());
        assert_eq!(
            Status::parse_external("expired", Vocabulary::A3),
            Ok(Status::Timeout)
        );
        assert_eq!(
            Status::parse_external("timed_out", Vocabulary::C),
            Ok(Status::Timeout)
        );
        assert_eq!(
            Kind::parse_external("tool_call", Vocabulary::A3),
            Ok(Kind::Ask)
        );
        assert!(Status::parse_external("expired", Vocabulary::C).is_err());
    }
    #[test]
    fn id_and_unicode_summary_bounds() {
        assert_eq!(
            ApprovalId::from_sequence(MAX_SAFE_INTEGER as u64)
                .unwrap()
                .sequence(),
            MAX_SAFE_INTEGER as u64
        );
        for id in [
            "apr-0",
            "apr-01",
            "apr-+1",
            "apr-9007199254740992",
            "apr-1x",
        ] {
            assert!(id.parse::<ApprovalId>().is_err());
        }
        assert!(validate_summary(&"가".repeat(500)).is_ok());
        assert!(validate_summary(&"가".repeat(501)).is_err());
    }
    #[test]
    fn timeout_boundary_wins_every_pending_response() {
        for response in [Response::Approve, Response::Deny, Response::Cancel] {
            for time in [200, 201] {
                assert_eq!(
                    respond(&pending(), response, time).unwrap().status,
                    Status::Timeout
                );
            }
        }
        assert_eq!(
            respond(&pending(), Response::Approve, 199).unwrap().status,
            Status::Approved
        );
        assert!(respond(&pending(), Response::Approve, 99).is_err());
        for status in [
            Status::Approved,
            Status::Denied,
            Status::Cancelled,
            Status::Timeout,
        ] {
            let time = if status == Status::Timeout { 200 } else { 150 };
            let mut r = pending();
            r.status = status;
            r.decided = Some(time);
            assert_eq!(
                respond(&r, Response::Approve, 201),
                Err("approval_already_decided")
            );
        }
    }
    // verifies: FR-ATT-02
    #[test]
    fn consume_is_exact_once_unexpired_and_subject_bound() {
        let approved = respond(&pending(), Response::Approve, 150).unwrap();
        let digest = approved.subject_digest.clone();
        assert_eq!(consume(&approved, &digest, 200), Err("approval_expired"));
        assert_eq!(
            consume(&approved, &"b".repeat(64).parse().unwrap(), 160),
            Err("approval_subject_mismatch")
        );
        assert!(consume(&approved, &digest, 149).is_err());
        let used = consume(&approved, &digest, 160).unwrap();
        assert_eq!(used.status, Status::Consumed);
        assert_eq!(used.consumed, Some(160));
        assert_eq!(consume(&used, &digest, 161), Err("approval_not_approved"));
        assert!(consume(&pending(), &digest, 150).is_err());
    }
    #[test]
    fn subject_binds_source_record_scope_and_attempt() {
        let domain = "main".parse().unwrap();
        let session = "session".parse().unwrap();
        let input = "a".repeat(64).parse().unwrap();
        let snapshot = "b".repeat(64).parse().unwrap();
        let mut subject = AskSubject {
            domain: &domain,
            session: &session,
            tool: "Shell",
            input_digest: &input,
            snapshot_id: &snapshot,
            decision_seq: 1,
            rule_id: Some("ask-shell"),
            role: "main",
            task: None,
            attempt: None,
            host: "codex",
            phase: "approval_request",
        };
        let original = subject.digest().unwrap();
        subject.decision_seq = 2;
        assert_ne!(original, subject.digest().unwrap());
        subject.decision_seq = 1;
        subject.attempt = Some("attempt-2");
        assert_ne!(original, subject.digest().unwrap());
        subject.attempt = None;
        subject.role = "operator";
        assert!(subject.digest().is_err());
        subject.role = "main";
        subject.tool = "";
        assert!(subject.digest().is_err());
    }
}
