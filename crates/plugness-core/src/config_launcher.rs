//! Compiled launcher admission bridge. There is no JSON/environment adapter
//! loader: only trusted Rust code can provide process-local probe evidence.
use crate::{
    config_plan::Output,
    config_run::{Execution, Request},
};
use serde_json::json;
pub struct Admission<'a> {
    pub prepared: crate::session_preflight::Prepared,
    pub evidence: &'a crate::host_probe::HostEvidence,
    pub fingerprint: plugness_ir::fingerprint::Input<'a>,
    pub options: crate::session_lifecycle::Options<'a>,
    pub execution: Execution<'a>,
    pub store: &'a mut crate::sqlite_store::Store,
    pub driver: &'a mut dyn crate::session_driver::Driver,
    pub executor: &'a mut dyn crate::output_check::Executor,
    pub shield: &'a mut dyn crate::session_delivery::OutputShield,
    pub clock: &'a dyn crate::clock::Clock,
}
/// The compiled adapter performs actual configuration/host probes and lends
/// their process-local evidence and owned execution resources for one launch.
/// `launch` is the only admitted path to the shared session coordinator.
pub trait TrustedLauncher {
    fn with_admission(
        &mut self,
        request: Request<'_>,
        launch: &mut dyn FnMut(Admission<'_>) -> Output,
    ) -> Output;
}
pub struct Native;
impl TrustedLauncher for Native {
    fn with_admission(
        &mut self,
        request: Request<'_>,
        launch: &mut dyn FnMut(Admission<'_>) -> Output,
    ) -> Output {
        crate::native_launcher::with_admission(request,launch)
    }
}
fn failure(reason: &'static str) -> Output {
    Output {
        exit_code: 4,
        data: json!({"reason":reason,"model_started":false}),
        diagnostics: vec![],
        text: reason.into(),
    }
}
struct Executor<'a>(&'a mut dyn crate::output_check::Executor);
impl crate::output_check::Executor for Executor<'_> {
    fn release_session(&mut self){self.0.release_session()}
    fn bind_session(&mut self,run:&crate::session_lifecycle::Running,store:&mut crate::sqlite_store::Store,clock:&dyn crate::clock::Clock)->Result<(),&'static str>{self.0.bind_session(run,store,clock)}

    fn run(&mut self, c: &crate::output_check::CommandSpec) -> crate::output_check::CommandResult {
        self.0.run(c)
    }
}
struct Shield<'a>(&'a mut dyn crate::session_delivery::OutputShield);

#[cfg(test)]
mod cleanup_tests {
    use super::*;
    use crate::output_check::Executor as _;
    #[test]
    fn launcher_releases_executor_workcell_binding_before_cleanup() {
        struct Bound(Option<plugness_platform::DirectoryBinding>);
        impl crate::output_check::Executor for Bound {
            fn run(&mut self,c:&crate::output_check::CommandSpec)->crate::output_check::CommandResult {
                crate::output_check::CommandResult::error(&c.id,"not_executed")
            }
            fn release_session(&mut self){self.0.take();}
        }
        let root=std::env::temp_dir().join(format!("plugness-launcher-release-{}",std::process::id()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_dir(&self.0);}}
        let _cleanup=Cleanup(root.clone());
        let mut bound=Bound(Some(plugness_platform::DirectoryBinding::open(&root).unwrap()));
        let mut wrapper=Executor(&mut bound);
        wrapper.release_session();
        std::fs::remove_dir(&root).unwrap();
        wrapper.release_session();
        assert!(bound.0.is_none());
    }
}
impl crate::session_delivery::OutputShield for Shield<'_> {
    fn check(
        &mut self,
        s: &[String],
        o: &serde_json::Value,
        f: &[crate::session_delivery::File],
    ) -> Result<(), &'static str> {
        self.0.check(s, o, f)
    }
}
pub fn run(request: Request<'_>, adapter: &mut dyn TrustedLauncher) -> Output {
    if request.direct_ir.is_some() && (request.golden.is_some() || !request.set.is_empty()) {
        return failure("direct_ir_conflict");
    }
    let mut called = false;
    let result = adapter.with_admission(request, &mut |admitted| {
        if called {
            return failure("launcher_admission_reused");
        };
        called = true;
        let now = match admitted
            .clock
            .now_ms()
            .ok()
            .and_then(|n| u64::try_from(n).ok())
        {
            Some(n) => n,
            None => return failure("launcher_clock"),
        };
        if let Err(reason) = admitted.evidence.recheck(now) {
            return failure(reason);
        }
        if admitted.prepared.root().canonicalize().ok() != request.project_root.canonicalize().ok()
            || admitted.prepared.host() != request.host
            || admitted.prepared.domain().as_str() != request.domain
            || admitted.prepared.golden_id() != request.golden
            || request
                .blueprint
                .is_some_and(|b| b != admitted.prepared.blueprint().as_str())
            || !admitted.prepared.matches_host_evidence(admitted.evidence)
        {
            return failure("launcher_admission_identity_mismatch");
        }
        if request.timeout.is_zero() || admitted.execution.poll.deadline > request.timeout {
            return failure("launcher_deadline_mismatch");
        }
        if admitted.prepared.recheck().is_err() {
            return failure("launcher_sources_changed");
        }
        crate::config_run::execute(
            admitted.prepared,
            admitted.fingerprint,
            admitted.options,
            admitted.execution,
            admitted.store,
            admitted.driver,
            &mut Executor(admitted.executor),
            &mut Shield(admitted.shield),
            admitted.clock,
        )
    });
    if !called && result.exit_code == 0 {
        failure("launcher_admission_missing")
    } else {
        result
    }
}
