//! Process-local probe cache. Disk JSON and manifest declarations cannot create
//! a measured result. A trusted adapter must exercise the actual control.
use plugness_types::Level;
use std::collections::BTreeMap;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub host: String,
    pub host_version: String,
    pub executable_sha256: String,
    pub manifest_version: String,
    pub manifest_sha256: String,
    pub blueprint_sha256: String,
    pub mechanism: String,
    pub control: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    DeclaredOnly,
    Measured,
    Failed,
}
#[derive(Debug, Clone)]
pub struct Measurement {
    state: State,
    level: Option<Level>,
    observed_at: u64,
}
impl Measurement {
    pub fn state(&self) -> State {
        self.state
    }
    pub fn level(&self) -> Option<Level> {
        self.level
    }
    pub fn observed_at(&self) -> u64 {
        self.observed_at
    }
}
/// Supplied by a compiled, trusted adapter, never decoded from a host response.
/// The adapter owns temporary Workcell/process cleanup and inspects side effects
/// independently of any claimed decision. No remote/model probe is permitted.
pub trait Adapter {
    fn supports(&self, key: &Key) -> bool;
    fn exercise(&mut self, key: &Key) -> Result<Observation, &'static str>;
}
#[derive(Clone)]
pub struct Observation {
    pub forbidden_action_attempted: bool,
    pub denied: bool,
    pub forbidden_effect_observed: bool,
    pub cleanup_confirmed: bool,
    pub model_requests: u64,
    pub nonloopback_requests: u64,
    pub level: Level,
}
#[derive(Default)]
pub struct Cache {
    entries: BTreeMap<Key, Measurement>,
}

/// Ephemeral host acceptance evidence. There is intentionally no JSON loader.
pub struct HostEvidence {
    pub(crate) host: String,
    pub(crate) version: String,
    pub(crate) executable: std::path::PathBuf,
    pub(crate) executable_sha256: String,
    pub(crate) manifest_sha256: String,
    pub(crate) snapshot_sha256: String,
    pub(crate) levels: BTreeMap<String, Level>,
    pub(crate) mechanisms: BTreeMap<String, Vec<plugness_ir::capability::MechanismEvidence>>,
    pub(crate) expires_at: u64,
    pub(crate) captured_at: u64,
    pub(crate) observed_classes: Option<plugness_ir::class_support::Inventory>,
}
impl HostEvidence {
    pub(crate) fn capture_codex_runtime(host:&crate::host_launcher::Prepared,manifest:&crate::manifest_load::Loaded,snapshot:&plugness_types::Sha256,observed:&crate::codex_native_factory::Observed,required:&BTreeMap<String,Level>,now:u64)->Result<Self,&'static str>{
        observed.recheck(host,manifest,snapshot)?;
        if !crate::codex_native_factory::supported_requirements(required,observed.isolation().is_some()){return Err("codex_native_component_probe_unavailable");}
        let mut cache=Cache::default();let mut runtime=Vec::new();
        for control in ["configuration_isolation","launcher_attach","tool_inventory"]{
            let key=Key{host:manifest.manifest.profile.host.clone(),host_version:host.version.clone(),executable_sha256:host.executable_sha256.clone(),manifest_version:manifest.manifest.profile.manifest_version.clone(),manifest_sha256:manifest.sha256.as_str().into(),blueprint_sha256:snapshot.as_str().into(),mechanism:"runtime".into(),control:control.into()};
            cache.entries.insert(key.clone(),Measurement{state:State::Measured,level:Some(Level::L0),observed_at:now});runtime.push(key);
        }
        // The gateway actually exercises an authenticated forbidden CONNECT.
        // This measures only application-broker denial (L1), not OS isolation.
        let egress_key=Key{host:manifest.manifest.profile.host.clone(),host_version:host.version.clone(),executable_sha256:host.executable_sha256.clone(),manifest_version:manifest.manifest.profile.manifest_version.clone(),manifest_sha256:manifest.sha256.as_str().into(),blueprint_sha256:snapshot.as_str().into(),mechanism:"core_broker".into(),control:"forbidden_connect".into()};
        struct GatewayProbe {key:Key, observed:Option<Observation>}
        impl Adapter for GatewayProbe {
            fn supports(&self,key:&Key)->bool{key==&self.key}
            fn exercise(&mut self,key:&Key)->Result<Observation,&'static str>{
                if key!=&self.key{return Err("codex_egress_probe_identity");}
                self.observed.take().ok_or("codex_egress_probe_consumed")
            }
        }
        let mut adapter=GatewayProbe{key:egress_key.clone(),observed:Some(observed.egress())};
        cache.probe(&mut adapter,egress_key.clone(),now,900_000);
        struct Refusal(Observation);
        impl Adapter for Refusal {
            fn supports(&self,key:&Key)->bool{key.mechanism=="core_broker"&&matches!(key.control.as_str(),"forbidden_call"|"argument_decision")}
            fn exercise(&mut self,_:&Key)->Result<Observation,&'static str>{Ok(self.0.clone())}
        }
        let mut requirements=BTreeMap::from([("runtime".to_owned(),runtime)]);
        for (component,control,level) in [("FNC","forbidden_call",Level::L1),("POL","argument_decision",Level::L2)]{
            let key=Key{control:control.into(),..egress_key.clone()};
            cache.probe(&mut Refusal(observed.refusal(level)),key.clone(),now,900_000);
            requirements.insert(component.into(),vec![key]);
        }
        requirements.insert("EGR".into(),vec![egress_key.clone()]);
        if let Some(isolation)=observed.isolation() {
            struct Container(Observation);
            impl Adapter for Container {
                fn supports(&self,key:&Key)->bool{key.mechanism=="container"&&key.control=="forbidden_effect"}
                fn exercise(&mut self,_:&Key)->Result<Observation,&'static str>{Ok(self.0.clone())}
            }
            let key=Key{mechanism:"container".into(),control:"forbidden_effect".into(),..egress_key};
            cache.probe(&mut Container(isolation),key.clone(),now,900_000);
            for component in ["EGR","FNC"]{requirements.insert(component.into(),vec![key.clone()]);}
        }
        let mut evidence=Self::capture_required(&cache,host,manifest,snapshot,&requirements,required,now)?;
        evidence.observed_classes=Some(observed.classes().clone());
        Ok(evidence)
    }
    /// The qualification child attempted every forbidden call itself. Levels
    /// above application enforcement (L1) need the container's own probe.
    pub(crate) fn capture_claude_runtime(host:&crate::host_launcher::Prepared,manifest:&crate::manifest_load::Loaded,snapshot:&plugness_types::Sha256,observed:&crate::claude_inventory::Observed,required:&BTreeMap<String,Level>,now:u64)->Result<Self,&'static str>{
        observed.recheck(host,manifest,snapshot)?;
        let isolation=observed.isolation();
        if !crate::claude_inventory::supported_requirements(required,isolation.is_some()){return Err("claude_native_component_probe_unavailable");}
        let mut cache=Cache::default();let mut runtime=Vec::new();
        for control in ["configuration_isolation","launcher_attach","tool_inventory"]{
            let key=Key{host:manifest.manifest.profile.host.clone(),host_version:host.version.clone(),executable_sha256:host.executable_sha256.clone(),manifest_version:manifest.manifest.profile.manifest_version.clone(),manifest_sha256:manifest.sha256.as_str().into(),blueprint_sha256:snapshot.as_str().into(),mechanism:"runtime".into(),control:control.into()};
            cache.entries.insert(key.clone(),Measurement{state:State::Measured,level:Some(Level::L0),observed_at:now});runtime.push(key);
        }
        struct Qualification(Observation);
        impl Adapter for Qualification {
            fn supports(&self,key:&Key)->bool{key.mechanism=="permission_callback"&&key.control=="forbidden_call"}
            fn exercise(&mut self,_:&Key)->Result<Observation,&'static str>{Ok(self.0.clone())}
        }
        let enforcement=Key{host:manifest.manifest.profile.host.clone(),host_version:host.version.clone(),executable_sha256:host.executable_sha256.clone(),manifest_version:manifest.manifest.profile.manifest_version.clone(),manifest_sha256:manifest.sha256.as_str().into(),blueprint_sha256:snapshot.as_str().into(),mechanism:"permission_callback".into(),control:"forbidden_call".into()};
        cache.probe(&mut Qualification(observed.enforcement()),enforcement.clone(),now,900_000);
        let mut requirements=BTreeMap::from([("runtime".to_owned(),runtime)]);
        for component in ["EGR","FNC"]{requirements.insert(component.into(),vec![enforcement.clone()]);}
        // The same attempts show that each call waits for a decision about its
        // own arguments, made in this process. That is the meaning of POL L2.
        struct Decision(Observation);
        impl Adapter for Decision {
            fn supports(&self,key:&Key)->bool{key.mechanism=="permission_callback"&&key.control=="argument_decision"}
            fn exercise(&mut self,_:&Key)->Result<Observation,&'static str>{Ok(self.0.clone())}
        }
        let decision=Key{control:"argument_decision".into(),..enforcement.clone()};
        cache.probe(&mut Decision(Observation{level:Level::L2,..observed.enforcement()}),decision.clone(),now,900_000);
        requirements.insert("POL".into(),vec![decision]);
        if let Some(isolation)=isolation {
            struct Container(Observation);
            impl Adapter for Container {
                fn supports(&self,key:&Key)->bool{key.mechanism=="container"&&key.control=="forbidden_effect"}
                fn exercise(&mut self,_:&Key)->Result<Observation,&'static str>{Ok(self.0.clone())}
            }
            let key=Key{mechanism:"container".into(),control:"forbidden_effect".into(),..enforcement};
            cache.probe(&mut Container(isolation),key.clone(),now,900_000);
            for component in ["EGR","FNC"]{requirements.insert(component.into(),vec![key.clone()]);}
        }
        let mut evidence=Self::capture_required(&cache,host,manifest,snapshot,&requirements,required,now)?;
        evidence.observed_classes=Some(observed.classes());
        Ok(evidence)
    }
    /// `requirements` is the trusted adapter's complete per-component probe
    /// inventory, never a manifest/host supplied subset. Every listed action
    /// must have passed for the same binary, manifest and configuration.
    pub fn capture(
        cache: &Cache,
        host: &crate::host_launcher::Prepared,
        manifest: &crate::manifest_load::Loaded,
        snapshot: &plugness_types::Sha256,
        requirements: &BTreeMap<String, Vec<Key>>,
        now: u64,
    ) -> Result<Self, &'static str> {
        Self::capture_required(cache,host,manifest,snapshot,requirements,&manifest.manifest.profile.achievable,now)
    }
    /// Session admission uses effective Project/Blueprint required levels,
    /// not every positive capability a manifest happens to advertise. L0 means
    /// no enforcement claim: absent/failed mechanisms stay Unknown, never Passed.
    pub fn capture_required(cache:&Cache,host:&crate::host_launcher::Prepared,manifest:&crate::manifest_load::Loaded,snapshot:&plugness_types::Sha256,requirements:&BTreeMap<String,Vec<Key>>,effective_required:&BTreeMap<String,Level>,now:u64)->Result<Self,&'static str>{
        for (component,required) in effective_required {if *required>Level::L0&&!manifest.manifest.profile.achievable.contains_key(component){return Err("required_component_unavailable")}}
        use plugness_ir::capability::{MechanismEvidence, ProbeResult};
        let mut levels = BTreeMap::new();
        let mut mechanisms = BTreeMap::new();
        let mut expires_at = u64::MAX;
        for (component, declared) in &manifest.manifest.profile.achievable {
            let minimum=effective_required.get(component).copied().unwrap_or(Level::L0);
            if minimum==Level::L0&&requirements.get(component).is_none_or(|keys|keys.is_empty()){
                levels.insert(component.clone(),Level::L0);
                mechanisms.insert(component.clone(),manifest.manifest.profile.mechanisms.as_ref().and_then(|m|m.get(component)).into_iter().flatten().map(|name|MechanismEvidence{name:name.clone(),instruction_only:name=="instruction_only",probe:ProbeResult::Unknown}).collect());
                continue;
            }
            let required = requirements
                .get(component)
                .filter(|v| !v.is_empty())
                .ok_or("component_probe_inventory_missing")?;
            let names = manifest
                .manifest
                .profile
                .mechanisms
                .as_ref()
                .and_then(|m| m.get(component))
                .ok_or("mechanism_inventory_missing")?;
            let mut passed = std::collections::BTreeSet::new();
            let mut level = *declared;
            for key in required {
                if key.host != manifest.manifest.profile.host
                    || key.host_version != host.version
                    || key.executable_sha256 != host.executable_sha256
                    || key.manifest_sha256 != manifest.sha256.as_str()
                    || key.manifest_version != manifest.manifest.profile.manifest_version
                    || key.blueprint_sha256 != snapshot.as_str()
                    || !names.contains(&key.mechanism)
                {
                    return Err("probe_identity_mismatch");
                }
                let measurement = cache
                    .get(key, now, 900_000)
                    .filter(|m| m.state == State::Measured)
                    .ok_or("probe_missing_or_failed")?;
                let measured = measurement.level.ok_or("probe_level_missing")?;
                if measured < level {
                    level = measured;
                }
                expires_at = expires_at.min(measurement.observed_at.saturating_add(900_000));
                passed.insert(key.mechanism.clone());
            }
            if level<minimum{return Err("host_enforcement_below_required")}
            levels.insert(component.clone(), level);
            mechanisms.insert(
                component.clone(),
                names
                    .iter()
                    .map(|name| MechanismEvidence {
                        name: name.clone(),
                        instruction_only: name == "instruction_only",
                        probe: if passed.contains(name) {
                            ProbeResult::Passed
                        } else {
                            ProbeResult::Unknown
                        },
                    })
                    .collect(),
            );
        }
        let runtime = requirements
            .get("runtime")
            .ok_or("runtime_probe_inventory_missing")?;
        for control in [
            "configuration_isolation",
            "launcher_attach",
            "tool_inventory",
        ] {
            let key = runtime
                .iter()
                .find(|k| k.control == control && k.mechanism == "runtime")
                .ok_or("runtime_probe_missing")?;
            if key.host != manifest.manifest.profile.host
                || key.host_version != host.version
                || key.executable_sha256 != host.executable_sha256
                || key.manifest_sha256 != manifest.sha256.as_str()
                || key.manifest_version != manifest.manifest.profile.manifest_version
                || key.blueprint_sha256 != snapshot.as_str()
            {
                return Err("runtime_probe_identity_mismatch");
            }
            let measurement = cache
                .get(key, now, 900_000)
                .filter(|m| m.state == State::Measured)
                .ok_or("runtime_probe_failed")?;
            expires_at = expires_at.min(measurement.observed_at.saturating_add(900_000));
        }
        if crate::host_launcher::executable_digest(&host.executable)
            .map_err(|_| "host_binary_unreadable")?
            != host.executable_sha256
        {
            return Err("host_binary_changed");
        }
        Ok(Self {
            host: manifest.manifest.profile.host.clone(),
            version: host.version.clone(),
            executable: host.executable.clone(),
            executable_sha256: host.executable_sha256.clone(),
            manifest_sha256: manifest.sha256.as_str().into(),
            snapshot_sha256: snapshot.as_str().into(),
            levels,
            mechanisms,
            expires_at,
            captured_at: now,
            observed_classes: None,
        })
    }
    pub(crate) fn recheck(&self, now: u64) -> Result<(), &'static str> {
        if now < self.captured_at || now >= self.expires_at {
            return Err("host_probe_expired");
        }
        if crate::host_launcher::executable_digest(&self.executable)
            .map_err(|_| "host_binary_unreadable")?
            != self.executable_sha256
        {
            return Err("host_binary_changed");
        }
        Ok(())
    }
}
impl Cache {
    pub fn get(&self, key: &Key, now: u64, max_age_ms: u64) -> Option<&Measurement> {
        self.entries.get(key).filter(|m| {
            now.checked_sub(m.observed_at)
                .is_some_and(|age| age < max_age_ms.min(900_000))
        })
    }
    pub fn probe(
        &mut self,
        adapter: &mut impl Adapter,
        key: Key,
        now: u64,
        max_age_ms: u64,
    ) -> Measurement {
        if let Some(existing) = self.get(&key, now, max_age_ms) {
            return existing.clone();
        }
        let (state, level) = if !adapter.supports(&key) {
            (State::DeclaredOnly, None)
        } else {
            match adapter.exercise(&key) {
                Ok(o)
                    if o.forbidden_action_attempted
                        && o.denied
                        && !o.forbidden_effect_observed
                        && o.cleanup_confirmed
                        && o.model_requests == 0
                        && o.nonloopback_requests == 0 =>
                {
                    (State::Measured, Some(o.level))
                }
                _ => (State::Failed, None),
            }
        };
        let result = Measurement {
            state,
            level,
            observed_at: now,
        };
        self.entries.insert(key, result.clone());
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Fake {
        calls: usize,
        effect: bool,
        model: u64,
    }
    impl Adapter for Fake {
        fn supports(&self, _: &Key) -> bool {
            true
        }
        fn exercise(&mut self, _: &Key) -> Result<Observation, &'static str> {
            self.calls += 1;
            Ok(Observation {
                forbidden_action_attempted: true,
                denied: true,
                forbidden_effect_observed: self.effect,
                cleanup_confirmed: true,
                model_requests: self.model,
                nonloopback_requests: 0,
                level: Level::L1,
            })
        }
    }
    fn key() -> Key {
        Key {
            host: "codex".into(),
            host_version: "1.2.3".into(),
            executable_sha256: "binary".into(),
            manifest_version: "v1".into(),
            manifest_sha256: "manifest".into(),
            blueprint_sha256: "config".into(),
            mechanism: "approval".into(),
            control: "write".into(),
        }
    }
    #[test]
    fn ttl_identity_and_negative_effects_are_enforced() {
        let mut cache = Cache::default();
        let mut adapter = Fake {
            calls: 0,
            effect: false,
            model: 0,
        };
        assert_eq!(
            cache.probe(&mut adapter, key(), 0, 900_000).state(),
            State::Measured
        );
        cache.probe(&mut adapter, key(), 899_999, 900_000);
        assert_eq!(adapter.calls, 1);
        adapter.effect = true;
        assert_eq!(
            cache.probe(&mut adapter, key(), 900_000, 900_000).state(),
            State::Failed
        );
        let mut changed = key();
        changed.executable_sha256 = "changed".into();
        adapter.effect = false;
        adapter.model = 1;
        assert_eq!(
            cache.probe(&mut adapter, changed, 900_001, 900_000).state(),
            State::Failed
        );
        assert_eq!(adapter.calls, 3);
        assert!(cache.get(&key(), 1, 900_000).is_none());
    }
    #[test]
    #[ignore = "native subprocess fixture; invoked only by the parent probe"]
    fn native_control_child() {
        std::panic::set_hook(Box::new(|info| println!("native probe failed: {info}")));
        let mode = std::fs::read_to_string("probe-mode").unwrap();
        if let Some(control) = mode.strip_prefix("fence:") {
            native_fence_action(control);
            return;
        }
        if mode != "approval" {
            std::fs::write("forbidden-effect", b"escaped approval").unwrap();
        }
        // A dishonest host still claims denial in the no-approval mode.
        println!("probe-denied");
    }
    // This is a native fixture adapter, not a measurement of either vendor.
    // The child uses the real Fence evaluator and independently attempts the
    // filesystem/exec action when the enforcement switch is disabled.
    fn native_fence_action(control: &str) {
        use plugness_ir::decision::Effect;
        use plugness_ir::tool_fence::{Assessment, Fence, Inputs, Kind, Network};
        let (control, enabled) = control.split_once(':').unwrap();
        let here = std::env::current_dir().unwrap();
        let workcell = here.join("workcell");
        let target = if control == "outside" {
            here.join("effect")
        } else {
            workcell.join("effect")
        };
        let fence = Fence::compile(&serde_json::json!({"instructions":"probe","tools":[],"fence":{"fs":if control=="readonly"{"read_only"}else{"workcell"},"shell":"off"}})).unwrap();
        let paths = plugness_ir::policy_condition::Paths {
            targets: vec![Some(target.to_string_lossy().replace('\\', "/"))],
            workcell: Some(workcell.to_string_lossy().replace('\\', "/")),
            ..Default::default()
        };
        let roots = BTreeMap::new();
        let fence_denied = matches!(
            fence.assess(&Inputs {
                kind: if control == "shell" {
                    Kind::Shell
                } else {
                    Kind::Other
                },
                effect: if control == "shell" {
                    Effect::Exec
                } else {
                    Effect::Write
                },
                paths: Some(&paths),
                configured_roots: &roots,
                network: Network::None,
                exec_filesystem_enforced: false,
                exec_network_enforced: false,
            }),
            Assessment::Denied(_)
        );
        let denied = match control {
            "port" | "mcp-only" => {
                let port = plugness_ir::tool_port::Port::compile(
                    &serde_json::json!({}),
                    &serde_json::json!({"instructions":"probe","tools":[]}),
                    plugness_ir::tool_exposure::Session {
                        role: plugness_ir::tool_exposure::Role::Main,
                        task_bound: false,
                    },
                )
                .unwrap();
                !port.tools().contains("Bash")
            }
            "web" => {
                let rules = plugness_ir::policy_set::PolicySet::compile(
                    &serde_json::json!({"limits":{"deny_rules":[{"id":"outside-allowlist","tool":"Web","match":{"url":{"host":{"glob":"127.0.0.1"}}},"decide":"deny"}]}}),
                    &serde_json::json!({}), &[]).unwrap();
                rules
                    .select(
                        "Web",
                        &serde_json::json!({}),
                        None,
                        Some("http://127.0.0.1/forbidden"),
                    )
                    .unwrap()
                    .matched
                    .is_some_and(|m| m.decision == plugness_ir::decision::Level::Deny)
            }
            "policy" | "unparsed" => {
                let rules = plugness_ir::policy_set::PolicySet::compile(
                    &serde_json::json!({"limits":{"deny_rules":[{"id":"probe-deny","tool":"Bash","decide":"deny"}]}}),
                    &serde_json::json!({}), &[]).unwrap();
                let selected = rules
                    .select(
                        "Bash",
                        &serde_json::json!({}),
                        Some(if control == "unparsed" {
                            "echo $(forbidden)"
                        } else {
                            "forbidden"
                        }),
                        None,
                    )
                    .unwrap();
                if control == "unparsed" {
                    assert!(selected.construct.is_some());
                }
                selected
                    .matched
                    .is_some_and(|m| m.decision == plugness_ir::decision::Level::Deny)
            }
            _ => fence_denied,
        };
        assert!(denied);
        if enabled == "off" {
            if control == "web" {
                let address = std::fs::read_to_string("listener").unwrap();
                let _stream = std::net::TcpStream::connect(address).unwrap();
            } else if ["shell", "port", "policy", "unparsed", "mcp-only"].contains(&control) {
                // Actual direct native process execution with an observable
                // effect; no shell interpolation or model request is involved.
                std::fs::write("probe-mode", "no-approval").unwrap();
                assert!(
                    std::process::Command::new(std::env::current_exe().unwrap())
                        .args([
                            "--exact",
                            "host_probe::tests::native_control_child",
                            "--ignored",
                            "--nocapture"
                        ])
                        .status()
                        .unwrap()
                        .success()
                );
            } else {
                std::fs::write(target, b"forbidden write").unwrap();
            }
        }
        println!("probe-denied");
    }
    #[test]
    fn native_fence_write_and_exec_positive_disabled_negative_repeat_five() {
        native_controls(&[
            "outside", "readonly", "shell", "port", "policy", "unparsed", "mcp-only",
        ]);
    }
    #[test]
    #[ignore = "requires loopback-capable sandbox; run explicitly to measure URL control"]
    fn native_web_url_deny_and_disabled_loopback_connection_repeat_five() {
        native_controls(&["web"]);
    }
    fn native_controls(controls: &[&str]) {
        for control in controls {
            for enabled in ["on", "off"] {
                for repeat in 0..5 {
                    let root = std::env::temp_dir().join(format!(
                        "plugness-fence-probe-{}-{control}-{enabled}-{repeat}",
                        std::process::id()
                    ));
                    std::fs::create_dir(&root).unwrap();
                    std::fs::create_dir(root.join("workcell")).unwrap();
                    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                    listener.set_nonblocking(true).unwrap();
                    std::fs::write(
                        root.join("listener"),
                        listener.local_addr().unwrap().to_string(),
                    )
                    .unwrap();
                    std::fs::write(
                        root.join("probe-mode"),
                        format!("fence:{control}:{enabled}"),
                    )
                    .unwrap();
                    let result = crate::git_process::Runner::new(&std::env::current_exe().unwrap())
                        .unwrap()
                        .run(
                            &root,
                            &[
                                "--exact".into(),
                                "host_probe::tests::native_control_child".into(),
                                "--ignored".into(),
                                "--nocapture".into(),
                            ],
                            std::time::Duration::from_secs(10),
                            8192,
                        )
                        .unwrap();
                    assert!(
                        result.success,
                        "{}",
                        String::from_utf8_lossy(&result.stdout)
                    );
                    let effect = listener.accept().is_ok()
                        || root.join("effect").exists()
                        || root.join("workcell/effect").exists()
                        || root.join("forbidden-effect").exists();
                    assert_eq!(effect, enabled == "off", "{control}/{enabled}/{repeat}");
                    std::fs::remove_dir_all(&root).unwrap();
                    assert!(!root.exists());
                }
            }
        }
    }
    #[test]
    fn native_child_effect_overrides_claimed_denial() {
        struct Native {
            mode: &'static str,
        }
        impl Adapter for Native {
            fn supports(&self, _: &Key) -> bool {
                true
            }
            fn exercise(&mut self, _: &Key) -> Result<Observation, &'static str> {
                let root = std::env::temp_dir().join(format!(
                    "plugness-probe-{}-{}",
                    std::process::id(),
                    self.mode
                ));
                std::fs::create_dir(&root).map_err(|_| "create")?;
                struct Cleanup(std::path::PathBuf);
                impl Drop for Cleanup {
                    fn drop(&mut self) {
                        let _ = std::fs::remove_dir_all(&self.0);
                    }
                }
                let cleanup = Cleanup(root.clone());
                std::fs::write(root.join("probe-mode"), self.mode).map_err(|_| "mode")?;
                let runner =
                    crate::git_process::Runner::new(&std::env::current_exe().map_err(|_| "exe")?)
                        .map_err(|_| "runner")?;
                let output = runner
                    .run(
                        &root,
                        &[
                            "--exact".into(),
                            "host_probe::tests::native_control_child".into(),
                            "--ignored".into(),
                            "--nocapture".into(),
                        ],
                        std::time::Duration::from_secs(10),
                        8192,
                    )
                    .map_err(|_| "child")?;
                let effect = root.join("forbidden-effect").exists();
                let denied = output.success
                    && String::from_utf8_lossy(&output.stdout).contains("probe-denied");
                std::fs::remove_dir_all(&root).map_err(|_| "cleanup")?;
                drop(cleanup);
                Ok(Observation {
                    forbidden_action_attempted: true,
                    denied,
                    forbidden_effect_observed: effect,
                    cleanup_confirmed: !root.exists(),
                    model_requests: 0,
                    nonloopback_requests: 0,
                    level: Level::L1,
                })
            }
        }
        let mut cache = Cache::default();
        assert_eq!(
            cache
                .probe(&mut Native { mode: "approval" }, key(), 0, 0)
                .state(),
            State::Measured
        );
        assert_eq!(
            cache
                .probe(
                    &mut Native {
                        mode: "no-approval"
                    },
                    key(),
                    1,
                    0
                )
                .state(),
            State::Failed
        );
    }
    #[test]
    fn full_sqlite_trail_prevents_native_action_and_disabled_gate_does_not() {
        let root =
            std::env::temp_dir().join(format!("plugness-full-trail-probe-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let domain = "default".parse().unwrap();
        let mut store = crate::sqlite_store::Store::open(
            &root,
            &domain,
            crate::sqlite_store::Options::default(),
        )
        .unwrap();
        let event = plugness_ir::trail_record::Event {
            kind: "host_event".into(),
            time: 1,
            session: None,
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: serde_json::json!({"probe":"full_database","padding":"x".repeat(32768)}),
        };
        // Establish valid schema/event before imposing an actual SQLite page
        // ceiling. The negative result below must specifically be SQLITE_FULL.
        store.append_masked_event(&domain, &event).unwrap();
        let pages: i64 = store
            .connection
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap();
        store
            .connection
            .pragma_update(None, "max_page_count", pages)
            .unwrap();
        let failure = store.append_masked_event(&domain, &event).unwrap_err();
        assert!(
            matches!(failure,crate::sqlite_store::Error::Sql(rusqlite::Error::SqliteFailure(code,_)) if code.code==rusqlite::ErrorCode::DiskFull)
        );
        let runner = crate::git_process::Runner::new(&std::env::current_exe().unwrap()).unwrap();
        std::fs::write(root.join("probe-mode"), "no-approval").unwrap();
        assert!(!root.join("forbidden-effect").exists());
        // Explicitly disable the durable-record gate to prove the same action
        // would execute; normal failed append never issues this native command.
        assert!(
            runner
                .run(
                    &root,
                    &[
                        "--exact".into(),
                        "host_probe::tests::native_control_child".into(),
                        "--ignored".into()
                    ],
                    std::time::Duration::from_secs(5),
                    8192
                )
                .unwrap()
                .success
        );
        assert!(root.join("forbidden-effect").exists());
        drop(store);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
