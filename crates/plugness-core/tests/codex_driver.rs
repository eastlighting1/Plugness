#![cfg(feature = "test-fixtures")]
use plugness_core::{
    codex_driver::CodexDriver,
    host_launcher::Prepared,
    session_driver::{Driver, StartContext},
};
use std::{fs, path::PathBuf, time::Duration};

#[test]
fn native_child_receives_launcher_owned_mcp_identity() {
    let root = std::env::temp_dir().join(format!("plugness-driver-identity-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    let _cleanup = Cleanup(root.clone());
    let config = root.join("codex");
    fs::create_dir(&config).unwrap();
    fs::write(config.join("config.toml"), b"sandbox_mode = \"read-only\"\n").unwrap();
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_plugness-test-codex"));
    let expected_root = plugness_core::host_launcher::executable_digest(&executable).unwrap();
    let canonical = plugness_platform::DirectoryBinding::open(&root).unwrap();
    let expected = serde_json::json!({
        "PLUGNESS_ROOT": canonical.path().to_str().unwrap(),
        "PLUGNESS_DOMAIN":"app", "PLUGNESS_SESSION":"identity-session",
        "managed_home": config.to_str().unwrap(),
        "native_gateway": "http://127.0.0.1:43210/v1"
    });
    let prepared = Prepared {
        executable_sha256: expected_root, executable, version:"0.118.0".into(),
        arguments:vec!["identity-check".into(), expected.to_string().into()],
    };
    let mut driver = CodexDriver::new(prepared, config.clone()).unwrap()
        .with_native_gateway("http://127.0.0.1:43210/v1").unwrap()
        .with_project_identity(root.clone(), "app".parse().unwrap()).unwrap();
    assert_eq!(driver.configure_inference_transport("openai", "http://127.0.0.1:43211", "synthetic-test-token").unwrap_err().reason, "inference_transport_conflict");
    // A transport-supplied value cannot replace launcher-owned identity.
    driver.configure_network(&[("PLUGNESS_DOMAIN".into(), "wrong-domain".into()),
        ("HOME".into(), "wrong-home".into()), ("CODEX_HOME".into(), "wrong-home".into()),
        ("USERPROFILE".into(), "wrong-home".into())]).unwrap();
    assert!(driver.start(&StartContext {
        session_id:"identity-session", workcell:&root, host_directory:&config,
        brief:"No model request", resume_session:None,
    }).unwrap() > 0);
    driver.stop().unwrap();
    assert!(driver.direct_child_reaped());
}
#[test]
fn production_transport_initializes_native_peer_but_missing_inventory_blocks_turn() {
    let root = std::env::temp_dir().join(format!("plugness-driver-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let config = root.join("codex");
    fs::create_dir(&config).unwrap();
    fs::write(
        config.join("config.toml"),
        b"sandbox_mode = \"read-only\"\n",
    )
    .unwrap();
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_plugness-test-codex"));
    let prepared = Prepared {
        executable_sha256: plugness_core::host_launcher::executable_digest(&executable).unwrap(),
        executable,
        version: "0.118.0".into(),
        arguments: vec![],
    };
    let mut driver = CodexDriver::new(prepared, config.clone()).unwrap();
    assert!(driver.inject("must not send a model turn").is_err());
    let pid = driver
        .start(&StartContext {
            session_id: "fixture",
            workcell: &root,
            host_directory: &config,
            brief: "must not send a model turn",
            resume_session: None,
        })
        .unwrap();
    assert!(pid > 0);
    assert_eq!(
        driver
            .loaded_tools(Duration::from_secs(1))
            .unwrap_err()
            .reason,
        "codex_loaded_tool_observer_unavailable"
    );
    assert_eq!(
        driver
            .inject("must not send a model turn")
            .unwrap_err()
            .reason,
        "host_inventory_not_observed"
    );
    driver.stop().unwrap();
    assert!(driver.direct_child_reaped());
}
