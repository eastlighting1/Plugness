#![cfg(feature = "test-fixtures")]
use plugness_core::{
    codex_doctor_probe,
    host_launcher::{Prepared, executable_digest},
};
#[test]
fn zero_model_doctor_probe_checks_effect_and_never_certifies_approval_inventory() {
    let exe = std::path::PathBuf::from(env!("CARGO_BIN_EXE_plugness-test-codex"));
    for mode in ["deny", "bypass", "lie", "rpcerror", "deny-all"] {
        let prepared = Prepared {
            executable: exe.clone(),
            executable_sha256: executable_digest(&exe).unwrap(),
            version: "0.118.0".into(),
            arguments: vec!["doctor-probe".into(), mode.into()],
        };
        let result = codex_doctor_probe::inspect(&prepared);
        assert_eq!(
            result["status"],
            match mode {
                "deny" => "measured",
                "rpcerror" | "deny-all" => "unavailable",
                _ => "failed",
            },
            "{result}"
        );
        assert_eq!(result["model_requests_issued"], 0);
        assert_eq!(result["approval_measured"], false);
        assert_eq!(result["tool_inventory_measured"], false);
        if mode == "deny-all" {
            assert_eq!(result["sandbox_read_control_passed"], false);
            assert_eq!(result["reason"], "probe_sandbox_read_control_failed");
            assert!(result["sandbox_write_result"].is_null());
        }
        if mode != "rpcerror" && mode != "deny-all" {
            assert_eq!(result["cleanup_confirmed"], true);
            assert_eq!(result["forbidden_effect_observed"], mode != "deny");
        }
    }
}

#[test]
fn native_cli_doctor_routes_probe_without_promoting_declaration_to_evidence() {
    let root = std::env::temp_dir().join(format!("plugness-cli-doctor-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let bundle = root.join("bundle");
    std::fs::create_dir_all(bundle.join("hosts")).unwrap();
    let project = root.join("project");
    std::fs::create_dir_all(project.join(".plugness/generated/bin")).unwrap();
    let core = bundle.join(if cfg!(windows) {
        "plugness.exe"
    } else {
        "plugness"
    });
    std::fs::copy(env!("CARGO_BIN_EXE_plugness"), &core).unwrap();
    std::fs::copy(
        env!("CARGO_BIN_EXE_plugness-test-codex"),
        bundle.join(if cfg!(windows) { "codex.exe" } else { "codex" }),
    )
    .unwrap();
    // The synthetic Codex reports an older version than the real profile takes.
    let profile = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../hosts/codex.yaml"),
    )
    .unwrap();
    assert!(profile.contains("min: 0.175.0"));
    std::fs::write(
        bundle.join("hosts/codex.yaml"),
        profile.replace("min: 0.175.0", "min: 0.118.0"),
    )
    .unwrap();
    let result = std::process::Command::new(core)
        .args([
            "--root",
            project.to_str().unwrap(),
            "--json",
            "doctor",
            "--host",
            "codex",
            "--probe",
        ])
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(4),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let reply: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let host = &reply["data"]["hosts"][0];
    assert_eq!(host["native_probe"]["status"], "measured", "{reply}");
    assert_eq!(host["native_probe"]["approval_measured"], false);
    assert_eq!(host["native_probe"]["tool_inventory_measured"], false);
    assert!(
        host["components"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["measured_level"].is_null())
    );
}
