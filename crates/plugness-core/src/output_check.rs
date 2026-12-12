//! Snapshot-bound Output Check: schema first, then ordered commands, fail closed.
pub(crate) mod schema;
use plugness_ir::{canonical, schema as ir_schema};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail,
    Error,
}
impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Error => "error",
        }
    }
}
#[derive(Clone, Debug)]
pub struct CommandSpec {
    pub id: String,
    pub argv: Vec<String>,
    pub cwd: String,
    pub timeout: Duration,
    pub ok_exit: Vec<i32>,
}
#[derive(Clone, Debug)]
pub struct CommandResult {
    pub id: String,
    pub verdict: Verdict,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub stdout_sha256: String,
    pub stderr_sha256: String,
    pub reason: Option<&'static str>,
}
impl CommandResult {
    pub fn error(id: &str, reason: &'static str) -> Self {
        Self {
            id: id.into(),
            verdict: Verdict::Error,
            exit_code: None,
            duration_ms: 0,
            stdout_sha256: String::new(),
            stderr_sha256: String::new(),
            reason: Some(reason),
        }
    }
    pub fn to_value(&self) -> Value {
        json!({"id":self.id,"result":self.verdict.as_str(),"exit_code":self.exit_code,"duration_ms":self.duration_ms,"stdout_sha256":self.stdout_sha256,"stderr_sha256":self.stderr_sha256,"reason":self.reason})
    }
}
/// Production executors must enforce the pinned Fence. No implementation may
/// silently fall back to uncontained/unrestricted execution.
pub trait Executor {
    fn bind_session(&mut self,_run:&crate::session_lifecycle::Running,_store:&mut crate::sqlite_store::Store,_clock:&dyn crate::clock::Clock)->std::result::Result<(),&'static str>{Ok(())}

    /// Called only after a terminal result, before deleting the Workcell.
    /// Release filesystem bindings; repair turns keep the pinned executor.
    fn release_session(&mut self) {}

    fn run(&mut self, command: &CommandSpec) -> CommandResult;
}
pub struct Contract {
    name: String,
    schema: Option<Value>,
    commands: Vec<CommandSpec>,
    retries: u64,
    auto_accept: bool,
    identity: String,
    extensions: Vec<String>,
}
pub struct Result {
    pub verdict: Verdict,
    pub schema_result: Verdict,
    pub pointers: Vec<String>,
    pub commands: Vec<CommandResult>,
    pub reason: Option<&'static str>,
}
impl Result {
    pub fn to_value(&self) -> Value {
        json!({"result":self.verdict.as_str(),"schema_result":self.schema_result.as_str(),"pointers":self.pointers,"command_result":self.commands.iter().map(CommandResult::to_value).collect::<Vec<_>>(),"reason":self.reason})
    }
}
impl Contract {
    /// The caller uses the pinned snapshot with validated Live tightening,
    /// never a Workcell-supplied schema or command definition.
    pub fn from_snapshot(name: &str, spec: &Value) -> std::result::Result<Self, &'static str> {
        let normalized = ir_schema::normalize_spec("Check", name, spec, &Value::Null)
            .map_err(|_| "invalid_check")?;
        if normalized.value != *spec {
            return Err("check_not_normalized");
        }
        let mut commands = Vec::new();
        for c in spec["commands"].as_array().ok_or("invalid_commands")? {
            let duration = c["timeout"]
                .as_str()
                .ok_or("invalid_timeout")?
                .parse::<plugness_types::Duration>()
                .map_err(|_| "invalid_timeout")?;
            commands.push(CommandSpec {
                id: c["id"].as_str().unwrap().into(),
                argv: c["run"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| a.as_str().unwrap().into())
                    .collect(),
                cwd: c["cwd"].as_str().unwrap().into(),
                timeout: Duration::from_millis(duration.as_millis()),
                ok_exit: c["ok_exit"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n.as_i64().unwrap() as i32)
                    .collect(),
            });
        }
        Ok(Self {
            name: name.into(),
            schema: spec.get("schema").cloned(),
            commands,
            retries: spec["retries"].as_u64().unwrap(),
            auto_accept: spec["auto_accept"].as_bool().unwrap(),
            identity: canonical::hash(spec)
                .map_err(|_| "invalid_check")?
                .to_string(),
            extensions: spec["extensions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap().into())
                .collect(),
        })
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn identity(&self) -> &str {
        &self.identity
    }
    pub fn retries(&self) -> u64 {
        self.retries
    }
    pub fn auto_accept(&self) -> bool {
        self.auto_accept
    }
    pub fn commands(&self) -> &[CommandSpec] {
        &self.commands
    }
    /// Reject malformed/duplicate JSON before any command can start.
    pub fn evaluate_json(&self, bytes: &[u8], executor: &mut impl Executor) -> Result {
        if bytes.len() > 1024 * 1024 {
            return Result {
                verdict: Verdict::Fail,
                schema_result: Verdict::Fail,
                pointers: vec![String::new()],
                commands: vec![],
                reason: Some("report_limit"),
            };
        }
        match plugness_ir::document::parse_unique_json(bytes) {
            Ok(value) => self.evaluate(&value, executor),
            Err(_) => Result {
                verdict: Verdict::Fail,
                schema_result: Verdict::Fail,
                pointers: vec![String::new()],
                commands: vec![],
                reason: Some("invalid_report_json"),
            },
        }
    }
    pub fn evaluate(&self, summary: &Value, executor: &mut impl Executor) -> Result {
        if !schema::bounded(summary) {
            return Result {
                verdict: Verdict::Fail,
                schema_result: Verdict::Fail,
                pointers: vec![String::new()],
                commands: vec![],
                reason: Some("report_limit"),
            };
        }
        let pointers = match self
            .schema
            .as_ref()
            .map(|s| schema::validate(s, summary))
            .transpose()
        {
            Ok(p) => p.unwrap_or_default(),
            Err(reason) => {
                return Result {
                    verdict: Verdict::Error,
                    schema_result: Verdict::Error,
                    pointers: vec![],
                    commands: vec![],
                    reason: Some(reason),
                };
            }
        };
        let mut result = Result {
            verdict: if pointers.is_empty() {
                Verdict::Pass
            } else {
                Verdict::Fail
            },
            schema_result: if pointers.is_empty() {
                Verdict::Pass
            } else {
                Verdict::Fail
            },
            pointers,
            commands: vec![],
            reason: None,
        };
        if result.verdict != Verdict::Pass {
            return result;
        }
        for command in &self.commands {
            let mut outcome =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| executor.run(command)))
                    .unwrap_or_else(|_| CommandResult::error(&command.id, "checker_panic"));
            // Executor result cannot alter command identity or manufacture a pass
            // from a signal, unknown exit or nonmatching accepted exit code.
            if outcome.id != command.id
                || (outcome.verdict != Verdict::Error
                    && (outcome
                        .stdout_sha256
                        .parse::<plugness_types::Sha256>()
                        .is_err()
                        || outcome
                            .stderr_sha256
                            .parse::<plugness_types::Sha256>()
                            .is_err()))
                || (outcome.verdict != Verdict::Error && outcome.exit_code.is_none())
            {
                outcome = CommandResult::error(&command.id, "invalid_command_result");
            }
            if outcome.verdict != Verdict::Error {
                outcome.verdict = if command.ok_exit.contains(&outcome.exit_code.unwrap()) {
                    Verdict::Pass
                } else {
                    Verdict::Fail
                };
            }
            if outcome.verdict == Verdict::Error {
                result.verdict = Verdict::Error;
            } else if outcome.verdict == Verdict::Fail && result.verdict == Verdict::Pass {
                result.verdict = Verdict::Fail;
            }
            result.commands.push(outcome);
        }
        // Extension checking belongs to M4. An unavailable checker must never
        // turn a configured completion condition into unconditional acceptance.
        if !self.extensions.is_empty() {
            result.verdict = Verdict::Error;
            result.reason = Some("check_extension_unavailable");
        }
        result
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Acceptable,
    Repair { used_retries: u64 },
    Failed,
    RetryError,
    AttachCheckError,
}
/// Keeps checker infrastructure errors separate from agent repair attempts.
pub struct Attempts {
    maximum: u64,
    used: u64,
    errors: u8,
}
impl Attempts {
    pub fn new(contract: &Contract) -> Self {
        Self {
            maximum: contract.retries,
            used: 0,
            errors: 0,
        }
    }
    pub fn tighten(&mut self, retries: u64) -> std::result::Result<(), &'static str> {
        if retries > self.maximum {
            return Err("retry_limit_increase");
        }
        self.maximum = retries;
        Ok(())
    }
    pub fn used_retries(&self) -> u64 {
        self.used
    }
    pub fn observe(&mut self, result: Verdict) -> Next {
        match result {
            Verdict::Pass => {
                self.errors = 0;
                Next::Acceptable
            }
            Verdict::Fail => {
                self.errors = 0;
                if self.used >= self.maximum {
                    Next::Failed
                } else {
                    self.used += 1;
                    Next::Repair {
                        used_retries: self.used,
                    }
                }
            }
            Verdict::Error => {
                self.errors = self.errors.saturating_add(1);
                if self.errors == 1 {
                    Next::RetryError
                } else {
                    Next::AttachCheckError
                }
            }
        }
    }
}
