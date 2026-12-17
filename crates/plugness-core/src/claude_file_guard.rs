//! Per-call network fact for Claude's in-process file tools. They open no
//! socket themselves; a path on another machine still would, so such a path
//! stays Unknown and the Fence refuses it. No process containment is claimed.
use crate::{fence_host_inputs::Runtime, hook_invocation::Guard};
use plugness_ir::tool_fence::Network;
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
pub(crate) struct FileGuard {
    pub child: Arc<Mutex<plugness_platform::ContainedChild>>,
    pub workcell: PathBuf,
}
impl Guard for FileGuard {
    fn observe(&self, tool: &str, input: &Value, cwd: &Path) -> Result<Runtime, &'static str> {
        if !plugness_platform::path_within(cwd, &self.workcell).map_err(|_| "invocation_cwd")? {
            return Err("invocation_cwd");
        }
        if self
            .child
            .lock()
            .map_err(|_| "invocation_child_lock")?
            .try_wait()
            .map_err(|_| "invocation_child_wait")?
            .is_some()
        {
            return Err("invocation_host_exited");
        }
        Ok(Runtime {
            network: if local_call(tool, input, &self.workcell) {
                Network::None
            } else {
                Network::Unknown
            },
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        })
    }
}
fn local_call(tool: &str, input: &Value, cwd: &Path) -> bool {
    let (required, optional): (&[&str], &[&str]) = match tool {
        "Read" | "Write" | "Edit" | "MultiEdit" => (&["file_path"], &[]),
        "NotebookEdit" => (&["notebook_path"], &[]),
        "Grep" => (&[], &["path"]),
        "Glob" => (&["pattern"], &["path"]),
        _ => return false,
    };
    let check = |key: &str| {
        input[key]
            .as_str()
            .is_some_and(|p| local_path(Path::new(p), cwd))
    };
    required.iter().all(|key| check(key))
        && optional
            .iter()
            .all(|key| input[*key].is_null() || check(key))
}
#[cfg(not(windows))]
fn local_path(path: &Path, _: &Path) -> bool {
    !path.as_os_str().is_empty()
}
/// Only the workcell's own drive is accepted: another letter may be a mapped
/// share. Links are followed by hand so that a share is never contacted.
#[cfg(windows)]
fn local_path(path: &Path, cwd: &Path) -> bool {
    use std::path::{Component, Prefix};
    fn drive(path: &Path) -> Option<u8> {
        match path.components().next()? {
            Component::Prefix(p) => match p.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => Some(d.to_ascii_uppercase()),
                _ => None,
            },
            _ => None,
        }
    }
    let Some(home) = drive(cwd) else {
        return false;
    };
    if path.as_os_str().is_empty() {
        return false;
    }
    let mut pending = cwd.join(path);
    'links: for _ in 0..32 {
        if drive(&pending) != Some(home) {
            return false;
        }
        let parts = pending.components().collect::<Vec<_>>();
        let mut current = PathBuf::new();
        for (index, part) in parts.iter().enumerate() {
            if matches!(part, Component::ParentDir) {
                current.pop();
                continue;
            }
            current.push(part);
            if !matches!(part, Component::Normal(_)) {
                continue;
            }
            let Ok(metadata) = std::fs::symlink_metadata(&current) else {
                // Missing (or a glob pattern): nothing below it can be a link.
                return true;
            };
            if metadata.file_type().is_symlink() {
                let Ok(target) = std::fs::read_link(&current) else {
                    return false;
                };
                current.pop();
                let mut next = current.join(target);
                next.extend(&parts[index + 1..]);
                pending = next;
                continue 'links;
            }
        }
        return true;
    }
    false
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_known_file_tools_receive_a_network_fact() {
        let cwd = std::env::current_dir().unwrap();
        assert!(local_call("Read", &json!({"file_path":"a.txt"}), &cwd));
        assert!(local_call("Grep", &json!({"pattern":"x"}), &cwd));
        for (tool, input) in [
            ("Bash", json!({"command":"echo"})),
            ("WebFetch", json!({"url":"https://example.com"})),
            ("Read", json!({})),
            ("Glob", json!({"pattern":"*","path":7})),
        ] {
            assert!(!local_call(tool, &input, &cwd), "{tool}");
        }
    }
    #[cfg(windows)]
    #[test]
    fn remote_device_and_other_drive_paths_are_not_local() {
        let cwd = Path::new(r"C:\work");
        for path in [
            r"\\server\share\a",
            "//server/share/a",
            r"\\?\UNC\server\share\a",
            r"\\.\pipe\a",
            r"Q:\a",
        ] {
            assert!(!local_path(Path::new(path), cwd), "{path}");
        }
        for path in [r"C:\work\a", r"c:\other", r"\\?\C:\work\a", "sub/a"] {
            assert!(local_path(Path::new(path), cwd), "{path}");
        }
    }
}
