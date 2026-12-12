//! Read-only frontend compatibility observations for doctor, without compilation.
use crate::{
    frontend_discovery, frontend_launch,
    frontend_lock::Lock,
    frontend_process::{Limits, Process},
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
pub fn inspect(root: &Path, bundle: &Path, directories: &[PathBuf]) -> Value {
    let failed = |reason| json!({"compatible":false,"reason":reason,"entries":[]});
    let Ok(platform) = frontend_launch::platform() else {
        return failed("unsupported_platform");
    };
    let Ok(lock) = Lock::load(&bundle.join("frontends.lock")) else {
        return failed("frontend_lock_unavailable_or_invalid");
    };
    let Ok(installed) = frontend_discovery::installed(&lock, platform, directories) else {
        return failed("frontend_discovery_failed");
    };
    let entries: Vec<_> = lock.entries().filter(|entry| entry.platform() == platform).map(|entry| {
        let Some(found) = installed.iter().find(|found| found.entry.name() == entry.name() && found.entry.version() == entry.version()) else {
            return json!({"name":entry.name(),"version":entry.version(),"compatible":false,"reason":"executable_missing"});
        };
        let result = Process::spawn(entry, &found.executable, root, Limits::default()).map_err(|_| "executable_unverified_or_unavailable").and_then(|mut process| {
            process.handshake(env!("CARGO_PKG_VERSION")).map_err(|_| "protocol_ir_or_version_incompatible")?;
            process.shutdown().map_err(|_| "frontend_shutdown_failed")
        });
        json!({"name":entry.name(),"version":entry.version(),"compatible":result.is_ok(),"reason":result.err()})
    }).collect();
    let compatible = !entries.is_empty() && entries.iter().all(|entry| entry["compatible"] == true);
    json!({"compatible":compatible,"platform":platform,"protocol":plugness_types::FRONTEND_PROTOCOL,"irVersion":plugness_types::IR_VERSION,"entries":entries})
}
