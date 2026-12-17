//! Check explicit command evidence before evaluating a Codex approval request.
//! This does not establish sandbox enforcement or authorize host execution.
use crate::manifest_document::Manifest;
use plugness_ir::{
    codex_approval::{Kind, Parsed},
    decision::Effect,
    input_extractors::{Extracted, Extraction, Matcher},
    shell_command, tool_fence,
};
use std::path::Path;

pub fn assess(
    manifest: &Manifest,
    parsed: &Parsed,
    tool: &str,
    cwd: &Path,
) -> Result<(), &'static str> {
    const REASON: &str = "enforcement_below_required";
    if parsed.kind() != Kind::Command || manifest.profile.host != "codex" {
        return Err(REASON);
    }
    let metadata = manifest.tool_metadata.get(tool).ok_or(REASON)?;
    if metadata.kind != tool_fence::Kind::Shell || metadata.effect != Effect::Exec {
        return Err(REASON);
    }
    let command = parsed
        .command()
        .filter(|command| !command.trim().is_empty())
        .ok_or(REASON)?;
    let reported = Path::new(parsed.cwd().ok_or(REASON)?);
    if !reported.is_absolute() || !cwd.is_absolute() {
        return Err(REASON);
    }
    let reported = reported.canonicalize().map_err(|_| REASON)?;
    let observed = cwd.canonicalize().map_err(|_| REASON)?;
    if !reported.is_dir() || !observed.is_dir() || reported != observed {
        return Err(REASON);
    }
    let extracted = manifest
        .extractors
        .extract(tool, Matcher::Argv, &parsed.decision_input());
    let raw = match manifest.extractors.format(tool, Matcher::Argv) {
        Some(plugness_ir::input_extractors::Format::PowerShellCommand) => {
            shell_command::parse_powershell_list(command)
        }
        Some(plugness_ir::input_extractors::Format::CmdCommand) => {
            shell_command::parse_cmd(command).map(|argv| vec![argv])
        }
        _ => shell_command::parse_list(command),
    };
    match (raw, extracted) {
        (Ok(raw), Extraction::Known(Extracted::Argv(argv))) if raw == [argv.as_slice()] => Ok(()),
        (Ok(raw), Extraction::Known(Extracted::Commands(commands))) if raw == commands => Ok(()),
        (Err(raw), Extraction::UnsupportedCommand(construct)) if raw.construct == construct => {
            Ok(())
        }
        _ => Err(REASON),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::codex_wire::{Id, Message};
    use serde_json::{Map, Value, json};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-codex-evidence-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn manifest(pointer: &str, format: &str) -> Manifest {
        Manifest::from_value(&json!({
            "formatVersion":1,"profile":{"host":"codex","manifest_version":"test","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Shell"],"instruction_limit":100},
            "input_extractors":[{"tool":"Shell","matcher":"argv","pointer":pointer,"format":format}],
            "tool_metadata":{"Shell":{"kind":"shell","effect":"exec"}},"payload_fields":{},"controlled_options":[]
        })).unwrap()
    }
    fn parsed(method: &str, mut params: Value) -> Parsed {
        params["threadId"] = json!("thread");
        params["turnId"] = json!("turn");
        params["itemId"] = json!("item");
        Parsed::parse(&Message::Request {
            id: Id::String("original".into()),
            method: method.into(),
            params: Some(params),
            extra: Map::new(),
        })
        .unwrap()
    }
    fn command(params: Value) -> Parsed {
        parsed(plugness_ir::codex_approval::COMMAND_METHOD, params)
    }

    #[test]
    fn declared_windows_grammars_are_used_for_both_evidence_views() {
        let root = Root::new();
        for (format, text) in [
            ("powershell_command", "git commit -m 'it''s safe'"),
            ("cmd_command", r#"tool "C:\work dir\a""#),
        ] {
            let manifest = manifest("/params/command", format);
            let request = command(json!({"command":text,"cwd":root.0}));
            assert_eq!(assess(&manifest, &request, "Shell", &root.0), Ok(()));
        }
    }
    #[test]
    fn explicit_raw_command_and_canonical_directory_match_extracted_evidence() {
        let root = Root::new();
        let manifest = manifest("/params/command", "posix_command");
        let request = command(json!({"command":"printf '%s' 'two words'","cwd":root.0.join(".")}));
        assert_eq!(assess(&manifest, &request, "Shell", &root.0), Ok(()));
        let unsupported = command(json!({"command":"echo a | cat","cwd":root.0}));
        assert_eq!(assess(&manifest, &unsupported, "Shell", &root.0), Ok(()));
        // Success leaves the original unsupported command intact for the
        // subsequent runtime ask floor; it does not approve the command.
        assert_eq!(unsupported.command(), Some("echo a | cat"));
        let argv_manifest = super::tests::manifest("/params/argv", "argv");
        let explicit =
            command(json!({"command":"echo 'two words'","argv":["echo","two words"],"cwd":root.0}));
        assert_eq!(assess(&argv_manifest, &explicit, "Shell", &root.0), Ok(()));
    }

    #[test]
    fn missing_or_mismatched_evidence_never_uses_actions_or_grant_root() {
        let root = Root::new();
        let manifest = manifest("/params/command", "posix_command");
        let other = root.0.join("other");
        fs::create_dir(&other).unwrap();
        let file = root.0.join("file");
        fs::write(&file, b"x").unwrap();
        for params in [
            json!({"cwd":root.0,"commandActions":[{"type":"unknown","command":"echo safe"}]}),
            json!({"command":"echo safe","grantRoot":root.0}),
            json!({"command":"   ","cwd":root.0}),
            json!({"command":"echo safe","cwd":"."}),
            json!({"command":"echo safe","cwd":other}),
            json!({"command":"echo safe","cwd":file}),
            json!({"command":"echo safe","cwd":root.0.join("missing")}),
        ] {
            assert_eq!(
                assess(&manifest, &command(params), "Shell", &root.0),
                Err("enforcement_below_required")
            );
        }
        let request = command(json!({"command":"echo unsafe","argv":["echo","safe"],"cwd":root.0}));
        for extraction in [
            super::tests::manifest("/params/argv", "argv"),
            super::tests::manifest("/missing", "posix_command"),
        ] {
            assert!(assess(&extraction, &request, "Shell", &root.0).is_err());
        }
        let request =
            command(json!({"command":"echo unsafe | cat","argv":["echo","safe"],"cwd":root.0}));
        assert!(
            assess(
                &super::tests::manifest("/params/argv", "argv"),
                &request,
                "Shell",
                &root.0
            )
            .is_err()
        );
    }

    #[test]
    fn file_network_host_and_metadata_are_not_command_enforcement_evidence() {
        let root = Root::new();
        let mut manifest = manifest("/params/command", "posix_command");
        let file = parsed(
            plugness_ir::codex_approval::FILE_METHOD,
            json!({"grantRoot":root.0}),
        );
        let network = command(
            json!({"command":"echo safe","cwd":root.0,"networkApprovalContext":{"host":"example.com","protocol":"https"}}),
        );
        for request in [file, network] {
            assert_eq!(
                assess(&manifest, &request, "Shell", &root.0),
                Err("enforcement_below_required")
            );
        }
        let request = command(json!({"command":"echo safe","cwd":root.0}));
        assert!(assess(&manifest, &request, "Unknown", &root.0).is_err());
        manifest.profile.host = "claude".into();
        assert!(assess(&manifest, &request, "Shell", &root.0).is_err());
        manifest.profile.host = "codex".into();
        manifest.tool_metadata.get_mut("Shell").unwrap().kind = tool_fence::Kind::Other;
        assert!(assess(&manifest, &request, "Shell", &root.0).is_err());
        manifest.tool_metadata.get_mut("Shell").unwrap().kind = tool_fence::Kind::Shell;
        manifest.tool_metadata.get_mut("Shell").unwrap().effect = Effect::Read;
        assert!(assess(&manifest, &request, "Shell", &root.0).is_err());
    }
}
