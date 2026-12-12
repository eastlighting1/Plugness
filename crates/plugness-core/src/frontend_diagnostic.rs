//! Core FEP failure mapping (Annex B 7.6.8 and IF-FEP-04/06/07/10/11/32).
//! Raw process output, operating-system messages and executable paths are not
//! diagnostic prose: they may contain secrets. Candidate identities are validated.
use crate::{
    frontend_discovery, frontend_handshake, frontend_launch, frontend_lock, frontend_process,
    frontend_session, frontend_wire,
};
use plugness_ir::diagnostic::{Diagnostic, Severity};
use std::time::Duration;

#[derive(Debug)]
pub struct Failure {
    pub diagnostic: Diagnostic,
    pub reason: &'static str,
    pub exit_code: u8,
    pub cleanup_failed: bool,
    /// Validated standard/application RPC error code, without arbitrary data.
    pub remote_code: Option<i64>,
    /// All probed candidates, including nonmatches. No absolute paths or
    /// arbitrary frontend data are copied into this user-facing evidence.
    pub candidates: Vec<Candidate>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    pub version: String,
    pub found_entry: bool,
}

fn safe_name(name: &str) -> String {
    name.parse::<plugness_types::Name>()
        .map(|_| name.to_owned())
        .unwrap_or_else(|_| "<invalid-name>".into())
}
fn failure(
    code: &'static str,
    reason: &'static str,
    name: &str,
    message: String,
    exit_code: u8,
) -> Failure {
    Failure {
        diagnostic: Diagnostic::new(code, Severity::Error, message, safe_name(name)),
        reason,
        exit_code,
        cleanup_failed: false,
        remote_code: None,
        candidates: Vec::new(),
    }
}
fn generic(name: &str, reason: &'static str, exit_code: u8) -> Failure {
    failure(
        "PLG-8302",
        reason,
        name,
        format!("frontend \"{}\" failed: {reason}", safe_name(name)),
        exit_code,
    )
}

fn cleanup_failed(mut result: Failure) -> Failure {
    result.cleanup_failed = true;
    let hint = result.diagnostic.hint.get_or_insert_with(String::new);
    if !hint.is_empty() {
        hint.push_str("; ");
    }
    hint.push_str("frontend process cleanup failed; child exit was not confirmed");
    result
}

/// Operation-aware mapping of remote failures. Only code/method/reason triples
/// named in IF-FEP-13 and the method catalog are copied as symbolic reasons.
/// Invalid-parameter errors from the frontend are configuration failures (3,
/// C section 4.2); CLI usage parsing errors are handled separately by the CLI.
pub fn operation(
    name: &str,
    method: &str,
    error: &frontend_process::Error,
    timeout: Option<Duration>,
) -> Failure {
    use frontend_process::Error as P;
    match error {
        P::Cleanup { original, .. } => cleanup_failed(operation(name, method, original, timeout)),
        P::Remote(response) => remote(name, method, response),
        P::Session(frontend_session::Error::HandshakeRejected(response))
            if method == "handshake" =>
        {
            remote(name, method, response)
        }
        _ => process(name, error, timeout),
    }
}

fn remote(name: &str, method: &str, response: &frontend_wire::Response) -> Failure {
    let frontend_wire::Response::Error { code, data, .. } = response else {
        return generic(name, "frontend_failure", 3);
    };
    let known_code = matches!(code, -32700 | -32603..=-32600 | -32004..=-32001);
    let reason = data.get("reason").and_then(serde_json::Value::as_str);
    let known_method = matches!(
        method,
        "handshake"
            | "detect"
            | "compile"
            | "schema"
            | "fmt"
            | "migrate"
            | "init"
            | "explain"
            | "packs.list"
            | "packs.show"
            | "packs.eject"
            | "export"
            | "query"
    );
    let optional = known_method && !matches!(method, "handshake" | "detect" | "compile");
    let mut result = match (*code, method, reason) {
        (-32602, "init", Some("unknown_preset")) => generic(name, "unknown_preset", 3),
        (-32602, "explain", Some("unknown_code")) => generic(name, "unknown_code", 3),
        (-32602, "packs.show" | "packs.eject", Some("unknown_pack")) => {
            generic(name, "unknown_pack", 3)
        }
        (-32602, "query", Some("sparql_syntax")) => generic(name, "sparql_syntax", 3),
        (-32602, "query", Some("sparql_not_read_only")) => generic(name, "sparql_not_read_only", 3),
        (-32602, "query", Some("invalid_limit")) => generic(name, "invalid_limit", 3),
        (-32004, "export", Some("export_roundtrip_mismatch")) => {
            generic(name, "export_roundtrip_mismatch", 3)
        }
        (-32001, _, Some("fep_not_initialized")) if known_method => {
            generic(name, "fep_not_initialized", 3)
        }
        (-32002, _, Some("fep_version_mismatch")) if known_method => process(
            name,
            &frontend_process::Error::Session(frontend_session::Error::Negotiation(
                frontend_handshake::Error::VersionMismatch,
            )),
            None,
        ),
        (-32003, _, Some("frontend_op_unsupported")) if optional => process(
            name,
            &frontend_process::Error::Session(frontend_session::Error::Negotiation(
                frontend_handshake::Error::UnsupportedMethod,
            )),
            None,
        ),
        _ => generic(name, "frontend_failure", 3),
    };
    result.remote_code = known_code.then_some(*code);
    result
}

/// `timeout` is the actual applied deadline supplied by the caller, if known;
/// no default duration is guessed after an error has lost that evidence.
pub fn process(name: &str, error: &frontend_process::Error, timeout: Option<Duration>) -> Failure {
    use frontend_handshake::Error as H;
    use frontend_process::Error as P;
    use frontend_session::Error as S;
    match error {
        P::Cleanup { original, .. } => cleanup_failed(process(name, original, timeout)),
        P::Launch(frontend_launch::Error::Lock(frontend_lock::Error::HashMismatch {
            expected,
            actual,
        })) => {
            let mut result = failure(
                "PLG-8102",
                "frontend_hash_mismatch",
                name,
                format!(
                    "frontend \"{}\" hash {} differs from frontends.lock ({})",
                    safe_name(name),
                    actual.as_str(),
                    expected.as_str()
                ),
                3,
            );
            result.diagnostic.hint =
                Some("reinstall the frontend or update the lock after review".into());
            result
        }
        P::Session(S::Negotiation(H::VersionMismatch)) => failure(
            "PLG-8103",
            "fep_version_mismatch",
            name,
            format!(
                "frontend \"{}\" has an incompatible protocol or IR version",
                safe_name(name)
            ),
            3,
        ),
        P::Timeout | P::ShutdownTimeout => {
            let limit = timeout
                .map(|duration| format!("{} ms", duration.as_millis()))
                .unwrap_or_else(|| "configured deadline".into());
            failure(
                "PLG-8104",
                "frontend_timeout",
                name,
                format!(
                    "frontend \"{}\" exceeded the time limit {limit}",
                    safe_name(name)
                ),
                3,
            )
        }
        P::Session(S::Negotiation(H::UnsupportedMethod)) => {
            let mut result = generic(name, "frontend_op_unsupported", 1);
            result.diagnostic.message = "not supported by this frontend".into();
            result
        }
        P::Session(S::Wire(frontend_wire::Error::OutputTooLarge)) => {
            failure("PLG-8002", "frontend_output_too_large", name, format!("frontend {} exceeded the output limit", safe_name(name)), 3)
        }
        P::ResultProtocol(_)
        | P::Session(S::Wire(frontend_wire::Error::Protocol(_)))
        | P::Session(S::Negotiation(H::Protocol(_)))
        | P::Session(S::AlreadyInitialized) => generic(name, "fep_protocol_violation", 3),
        P::Session(S::NotInitialized) => generic(name, "fep_not_initialized", 3),
        // A remote error's arbitrary message/data is not safe to echo. Detailed
        // operation-specific remote reasons require their own validated adapter.
        _ => generic(name, "frontend_failure", 3),
    }
}

pub fn discovery(error: &frontend_discovery::Error) -> Failure {
    match error {
        frontend_discovery::Error::None(candidates)
        | frontend_discovery::Error::Ambiguous(candidates) => {
            let ambiguous = matches!(error, frontend_discovery::Error::Ambiguous(_));
            let candidates: Vec<_> = candidates
                .iter()
                .map(|candidate| Candidate {
                    name: safe_name(&candidate.name),
                    version: candidate
                        .version
                        .parse::<plugness_ir::version::Version>()
                        .map(|_| candidate.version.clone())
                        .unwrap_or_else(|_| "<invalid-version>".into()),
                    found_entry: candidate.entry.is_some(),
                })
                .collect();
            let names = candidates
                .iter()
                .map(|candidate| format!("{}@{}", candidate.name, candidate.version))
                .collect::<Vec<_>>()
                .join(", ");
            let quantifier = if ambiguous { "several" } else { "none" };
            let mut result = failure(
                "PLG-8301",
                if ambiguous {
                    "frontend_ambiguous"
                } else {
                    "frontend_none"
                },
                "core",
                format!("{quantifier} frontends found an entry file: {names}"),
                3,
            );
            result.diagnostic.hint = Some("pass --frontend".into());
            result.candidates = candidates;
            result
        }
        frontend_discovery::Error::Process { name, source } => process(name, source, None),
        frontend_discovery::Error::Uninstalled(name) => {
            let mut result = generic(name, "frontend_failure", 3);
            result.diagnostic.message =
                format!("frontend \"{}\" is not installed", safe_name(name));
            result
        }
        frontend_discovery::Error::Root(_) => {
            let mut result = generic("core", "frontend_failure", 3);
            result.diagnostic.message =
                "frontend discovery could not access the project root".into();
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn remote_error(code: i64, reason: serde_json::Value) -> frontend_process::Error {
        frontend_process::Error::Remote(frontend_wire::Response::Error {
            code,
            message: "secret remote prose".into(),
            data: serde_json::json!({"reason":reason,"token":"secret remote field"}),
        })
    }
    #[test]
    fn remote_reasons_require_the_catalog_operation_and_error_code() {
        for (method, code, reason) in [
            ("init", -32602, "unknown_preset"),
            ("explain", -32602, "unknown_code"),
            ("packs.show", -32602, "unknown_pack"),
            ("packs.eject", -32602, "unknown_pack"),
            ("query", -32602, "sparql_syntax"),
            ("query", -32602, "sparql_not_read_only"),
            ("query", -32602, "invalid_limit"),
            ("export", -32004, "export_roundtrip_mismatch"),
        ] {
            let mapped = operation("yaml", method, &remote_error(code, reason.into()), None);
            assert_eq!(
                (mapped.diagnostic.code, mapped.reason, mapped.exit_code),
                ("PLG-8302", reason, 3)
            );
            assert_eq!(mapped.remote_code, Some(code));
            assert!(!mapped.diagnostic.to_text().contains("secret remote"));
            let wrong_code = operation("yaml", method, &remote_error(-32603, reason.into()), None);
            assert_eq!(wrong_code.reason, "frontend_failure");
            let wrong_method =
                operation("yaml", "compile", &remote_error(code, reason.into()), None);
            assert_eq!(wrong_method.reason, "frontend_failure");
        }
        let unsupported = operation(
            "yaml",
            "fmt",
            &remote_error(-32003, "frontend_op_unsupported".into()),
            None,
        );
        assert_eq!(
            (unsupported.reason, unsupported.exit_code),
            ("frontend_op_unsupported", 1)
        );
        let required = operation(
            "yaml",
            "compile",
            &remote_error(-32003, "frontend_op_unsupported".into()),
            None,
        );
        assert_eq!(
            (required.reason, required.exit_code),
            ("frontend_failure", 3)
        );
        let version = operation(
            "yaml",
            "handshake",
            &remote_error(-32002, "fep_version_mismatch".into()),
            None,
        );
        assert_eq!(version.diagnostic.code, "PLG-8103");
    }
    #[test]
    fn unknown_remote_reasons_preserve_only_safe_standard_codes() {
        for reason in [
            serde_json::json!("secret=do-not-print"),
            serde_json::Value::Null,
            serde_json::json!({"secret":"nested"}),
            serde_json::json!("unknown_pack"),
        ] {
            for code in [
                -32700, -32600, -32601, -32602, -32603, -32001, -32002, -32003, -32004, 123,
            ] {
                let mapped = operation("yaml", "schema", &remote_error(code, reason.clone()), None);
                assert_eq!(mapped.reason, "frontend_failure");
                assert_eq!(mapped.exit_code, 3);
                assert_eq!(mapped.remote_code, (code != 123).then_some(code));
                assert!(!mapped.diagnostic.to_text().contains("secret"));
            }
        }
        let error = frontend_process::Error::Cleanup {
            original: Box::new(remote_error(-32602, "unknown_preset".into())),
            failure: frontend_process::CleanupFailure {
                child_id: 42,
                kill: None,
                reap: None,
                timed_out: true,
            },
        };
        let mapped = operation("yaml", "init", &error, None);
        assert_eq!(mapped.reason, "unknown_preset");
        assert_eq!(mapped.remote_code, Some(-32602));
        assert!(mapped.cleanup_failed);
    }
    #[test]
    fn selection_preserves_candidates_and_uses_configuration_exit_code() {
        let candidate = |name: &str, found: bool| frontend_discovery::Detection {
            name: name.into(),
            version: "0.1.0".into(),
            executable: "private-path".into(),
            entry: found.then(|| "config.json".parse().unwrap()),
        };
        for ambiguous in [false, true] {
            let candidates = vec![candidate("yaml", ambiguous), candidate("onto", ambiguous)];
            let error = if ambiguous {
                frontend_discovery::Error::Ambiguous(candidates)
            } else {
                frontend_discovery::Error::None(candidates)
            };
            let mapped = discovery(&error);
            assert_eq!(mapped.diagnostic.code, "PLG-8301");
            assert_eq!(mapped.exit_code, 3);
            assert_eq!(mapped.candidates.len(), 2);
            assert_eq!(
                mapped.reason,
                if ambiguous {
                    "frontend_ambiguous"
                } else {
                    "frontend_none"
                }
            );
            assert!(mapped.diagnostic.message.contains("yaml@0.1.0"));
            assert!(!mapped.diagnostic.to_text().contains("private-path"));
        }
        let mapped = discovery(&frontend_discovery::Error::Uninstalled(
            "bad\nsecret".into(),
        ));
        assert!(!mapped.diagnostic.to_text().contains("secret"));
    }
    #[test]
    fn process_errors_map_catalog_codes_without_raw_error_text() {
        use frontend_handshake::Error as H;
        use frontend_process::Error as P;
        use frontend_session::Error as S;
        for (error, code, reason, exit) in [
            (P::Timeout, "PLG-8104", "frontend_timeout", 3),
            (
                P::Session(S::Negotiation(H::VersionMismatch)),
                "PLG-8103",
                "fep_version_mismatch",
                3,
            ),
            (
                P::Session(S::Negotiation(H::UnsupportedMethod)),
                "PLG-8302",
                "frontend_op_unsupported",
                1,
            ),
            (
                P::ResultProtocol("secret output"),
                "PLG-8302",
                "fep_protocol_violation",
                3,
            ),
            (
                P::Session(S::Wire(frontend_wire::Error::OutputTooLarge)),
                "PLG-8002",
                "frontend_output_too_large",
                3,
            ),
            (
                P::Io(std::io::Error::other("secret output")),
                "PLG-8302",
                "frontend_failure",
                3,
            ),
        ] {
            let mapped = process("yaml", &error, Some(Duration::from_secs(30)));
            assert_eq!(
                (mapped.diagnostic.code, mapped.reason, mapped.exit_code),
                (code, reason, exit)
            );
            assert!(plugness_types::errors::lookup(mapped.diagnostic.code).is_some());
            assert!(!mapped.diagnostic.to_text().contains("secret output"));
        }
        let expected = "a".repeat(64).parse().unwrap();
        let actual = "b".repeat(64).parse().unwrap();
        let error = P::Launch(frontend_launch::Error::Lock(
            frontend_lock::Error::HashMismatch { expected, actual },
        ));
        let mapped = process("yaml", &error, None);
        assert_eq!(mapped.diagnostic.code, "PLG-8102");
        assert_eq!(mapped.reason, "frontend_hash_mismatch");
        assert!(mapped.diagnostic.message.contains(&"b".repeat(64)));
        let cleanup = P::Cleanup {
            original: Box::new(P::Timeout),
            failure: frontend_process::CleanupFailure {
                child_id: 42,
                kill: Some(std::io::Error::other("secret output")),
                reap: None,
                timed_out: false,
            },
        };
        let mapped = process("yaml", &cleanup, Some(Duration::from_secs(30)));
        assert_eq!(mapped.reason, "frontend_timeout");
        assert_eq!(mapped.diagnostic.code, "PLG-8104");
        assert!(mapped.cleanup_failed);
        assert!(
            mapped
                .diagnostic
                .hint
                .as_ref()
                .unwrap()
                .contains("child exit was not confirmed")
        );
        assert!(!mapped.diagnostic.to_text().contains("secret output"));
    }
}
