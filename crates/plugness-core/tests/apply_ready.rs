#![cfg(feature = "test-fixtures")]
use plugness_core::{
    config_apply, config_plan,
    host_probe::{self, Adapter, Key, Observation},
};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::PathBuf};
struct Fixture {
    root: PathBuf,
    bundle: PathBuf,
    core: PathBuf,
    ir: Option<plugness_types::ProjectPath>,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("plugness-ready-{}-{:?}", std::process::id(), std::thread::current().id()));
        fs::create_dir(&root).unwrap();
        let bundle = root.join("bundle");
        fs::create_dir(&bundle).unwrap();
        fs::create_dir(bundle.join("hosts")).unwrap();
        let core = PathBuf::from(env!("CARGO_BIN_EXE_plugness"));
        let frontend = bundle.join(if cfg!(windows) {
            "plugness-frontend-fake.exe"
        } else {
            "plugness-frontend-fake"
        });
        fs::copy(env!("CARGO_BIN_EXE_plugness-test-frontend"), &frontend).unwrap();
        let hash = plugness_ir::canonical::sha256_hex(&fs::read(&frontend).unwrap());
        fs::write(bundle.join("frontends.lock"),serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":plugness_core::frontend_launch::platform().unwrap(),"sha256":hash}]})).unwrap()).unwrap();
        fs::write(root.join("fake-mode.txt"), "plan-ir").unwrap();
        fs::write(bundle.join("hosts/claude.yaml"),"formatVersion: 1\nprofile:\n  host: claude\n  manifest_version: synthetic-v1\n  version_range: {min: null, max: null}\n  achievable: {EGR: L1, FNC: L1, POL: L1}\n  mechanisms: {EGR: [fixture], FNC: [fixture], POL: [fixture]}\n  hook_timeout: 5s\n  tools: []\n  instruction_limit: 8192\n  class_support: {models: [m], efforts: [high]}\n  hook_bindings: [{event: PreToolUse, matcher: '*', timeout_seconds: 2}]\n  permission_bindings: [{category: deny, rule: Bash(rm *)}]\ninput_extractors: []\npayload_fields: {}\ncontrolled_options: []\n").unwrap();
        Self { root, bundle, core, ir: None }
    }
    fn request(&self) -> config_plan::Request<'_> {
        config_plan::Request {
            direct_ir: self.ir.as_ref(),
            project_root: &self.root,
            bundle_root: &self.bundle,
            search_directories: std::slice::from_ref(&self.bundle),
            host: "claude",
            blueprint: Some("worker"),
            domain: None,
            set: &[],
            core_version: "0.1.0",
        }
    }
    fn evidence(&self) -> host_probe::HostEvidence {
        let preview = config_plan::inspect(self.request());
        let digest: plugness_types::Sha256 = preview.data["inspection"]["snapshot_id"]
            .as_str()
            .unwrap()
            .strip_prefix("sha256:")
            .unwrap()
            .parse()
            .unwrap();
        let manifest = plugness_core::manifest_load::load(&self.bundle, "claude").unwrap();
        let host = plugness_core::host_launcher::Prepared {
            executable: self.core.clone(),
            executable_sha256: plugness_core::host_launcher::executable_digest(&self.core).unwrap(),
            version: "0.1.0".into(),
            arguments: vec![],
        };
        struct FixtureAdapter;
        impl Adapter for FixtureAdapter {
            fn supports(&self, _: &Key) -> bool {
                true
            }
            fn exercise(&mut self, _: &Key) -> Result<Observation, &'static str> {
                Ok(Observation {
                    forbidden_action_attempted: true,
                    denied: true,
                    forbidden_effect_observed: false,
                    cleanup_confirmed: true,
                    model_requests: 0,
                    nonloopback_requests: 0,
                    level: plugness_types::Level::L1,
                })
            }
        }
        let mut cache = host_probe::Cache::default();
        let mut requirements = BTreeMap::new();
        for (component, controls) in [
            ("EGR", vec!["forbidden-url"]),
            ("FNC", vec!["outside-write"]),
            ("POL", vec!["deny-command"]),
            (
                "runtime",
                vec![
                    "configuration_isolation",
                    "launcher_attach",
                    "tool_inventory",
                ],
            ),
        ] {
            let mut keys = vec![];
            for control in controls {
                let key = Key {
                    host: "claude".into(),
                    host_version: host.version.clone(),
                    executable_sha256: host.executable_sha256.clone(),
                    manifest_version: "synthetic-v1".into(),
                    manifest_sha256: manifest.sha256.as_str().into(),
                    blueprint_sha256: digest.as_str().into(),
                    mechanism: if component == "runtime" {
                        "runtime"
                    } else {
                        "fixture"
                    }
                    .into(),
                    control: control.into(),
                };
                cache.probe(&mut FixtureAdapter, key.clone(), 100, 900_000);
                keys.push(key);
            }
            requirements.insert(component.into(), keys);
        }
        host_probe::HostEvidence::capture(&cache, &host, &manifest, &digest, &requirements, 100)
            .unwrap()
    }
    fn ready(&self) -> config_plan::Ready {
        config_plan::prepare_measured(self.request(), &self.evidence(), &self.core, 100)
            .unwrap_or_else(|e| panic!("{} {}", e.text, e.data))
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
#[test]
fn sealed_plan_confirmation_apply_repeat_and_stale_manifest() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("CLAUDE.md"), b"user bytes\r\n").unwrap();
    let ready = fixture.ready();
    assert!(!fixture.root.join(".plugness").exists());
    let dry = config_apply::execute_ready(
        ready,
        config_apply::Options {
            confirmed: false,
            dry_run: true,
        },
        "20261202T010203Z",
        100,
    );
    assert_eq!(dry.exit_code, 0);
    assert!(!fixture.root.join(".plugness").exists());
    let rejected = config_apply::execute_ready(
        fixture.ready(),
        config_apply::Options {
            confirmed: false,
            dry_run: false,
        },
        "20261202T010203Z",
        100,
    );
    assert_eq!(rejected.exit_code, 2);
    assert!(!fixture.root.join(".plugness").exists());
    let rollback = config_apply::execute_ready(
        fixture.ready(),
        config_apply::Options {
            confirmed: true,
            dry_run: false,
        },
        "20261202T010203Z",
        99,
    );
    assert_eq!(rollback.exit_code, 4);
    assert!(!fixture.root.join(".plugness").exists());
    let first = config_apply::execute_ready(
        fixture.ready(),
        config_apply::Options {
            confirmed: true,
            dry_run: false,
        },
        "20261202T010203Z",
        100,
    );
    assert_eq!(first.exit_code, 0, "{}", first.data);
    let record = fs::read(fixture.root.join(".plugness/state/applied.json")).unwrap();
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let shim = fixture.root.join(".plugness/generated/bin/claude");
        assert_eq!(
            fs::metadata(&shim).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert!(
            fs::read_to_string(&shim)
                .unwrap()
                .starts_with("#!/bin/sh\n")
        );
    }
    #[cfg(windows)]
    {
        let shim = fixture.root.join(".plugness/generated/bin/claude.exe");
        let args = vec![std::ffi::OsString::from("argument with spaces")];
        let command = plugness_core::host_launcher::native_dispatch(&shim, &args).unwrap();
        assert_eq!(
            std::path::Path::new(command.get_program())
                .canonicalize()
                .unwrap(),
            fixture.core.canonicalize().unwrap()
        );
        assert_eq!(command.get_args().last(), Some(args[0].as_os_str()));
        let descriptor = fixture
            .root
            .join(".plugness/generated/bin/claude.launcher.json");
        let original = fs::read(&descriptor).unwrap();
        fs::write(
            &descriptor,
            b"{\"schema\":1,\"core\":\"C:/bad.exe\",\"sha256\":\"bad\"}",
        )
        .unwrap();
        assert!(plugness_core::host_launcher::native_dispatch(&shim, &args).is_err());
        fs::write(descriptor, original).unwrap();
    }
    assert!(
        fs::read(fixture.root.join("CLAUDE.md"))
            .unwrap()
            .starts_with(b"user bytes\r\n")
    );
    let second = config_apply::execute_ready(
        fixture.ready(),
        config_apply::Options {
            confirmed: true,
            dry_run: false,
        },
        "20261202T010204Z",
        100,
    );
    assert_eq!(second.exit_code, 0, "{}", second.data);
    assert!(second.data["apply"]["backup"].is_null());
    assert_eq!(
        fs::read(fixture.root.join(".plugness/state/applied.json")).unwrap(),
        record
    );
    let stale = fixture.ready();
    fs::write(fixture.bundle.join("hosts/claude.yaml"), b"changed").unwrap();
    let result = config_apply::execute_ready(
        stale,
        config_apply::Options {
            confirmed: true,
            dry_run: false,
        },
        "20261202T010205Z",
        100,
    );
    assert_ne!(result.exit_code, 0);
    assert_eq!(
        fs::read(fixture.root.join(".plugness/state/applied.json")).unwrap(),
        record
    );
}

#[test]
fn direct_ir_measured_apply_without_a_frontend_lock() {
    let mut fixture = Fixture::new();
    fixture.ir = Some("config.json".parse().unwrap());
    fs::remove_file(fixture.bundle.join("frontends.lock")).unwrap();
    let path = fixture.root.join("config.json");
    let doc = include_bytes!("../../../examples/direct-ir/config.json");
    fs::write(&path, doc).unwrap();
    let ready = fixture.ready();
    let options = || config_apply::Options { confirmed: true, dry_run: false };
    fs::write(&path, b"{}").unwrap();
    let stale = config_apply::execute_ready(ready, options(), "20261202T010203Z", 100);
    assert_ne!(stale.exit_code, 0);
    fs::write(&path, doc).unwrap();
    let result = config_apply::execute_ready(fixture.ready(), options(), "20261202T010203Z", 100);
    assert_eq!(result.exit_code, 0, "{}", result.data);
    assert!(fixture.root.join(".plugness/state/applied.json").is_file());
}
