//! Observe explicitly extracted filesystem paths before pure Policy evaluation.
use crate::policy_paths::normalize;
use plugness_ir::{policy_condition::Paths, policy_set::PolicySet};
use std::path::{Path, PathBuf};

pub struct Roots<'a> {
    pub project: &'a Path,
    pub cwd: &'a Path,
    pub workcell: &'a Path,
    pub shared: Option<&'a Path>,
    /// The part of the shared area that this Agent may change.
    pub own: Option<&'a Path>,
}
/// Unresolvable targets/roots stay None, which the pure evaluator treats as
/// unknown. This observation is not a lock, execution permit or race-proof seal.
pub fn observe(set: &PolicySet, roots: &Roots<'_>, targets: Option<&[PathBuf]>) -> Paths {
    let workcell = normalize(roots.workcell, roots.project).ok();
    let within_roots = set
        .within_roots()
        .into_iter()
        .map(|key| {
            let normalized = match key.as_str() {
                "workcell" => workcell.clone(),
                "shared" => roots
                    .shared
                    .and_then(|path| normalize(path, roots.project).ok()),
                relative if relative.starts_with("./") => {
                    normalize(Path::new(relative), roots.project).ok()
                }
                _ => None,
            };
            (key, normalized)
        })
        .collect();
    Paths {
        targets: targets
            .unwrap_or(&[])
            .iter()
            .map(|path| normalize(path, roots.cwd).ok())
            .collect(),
        workcell,
        within_roots,
        case_insensitive: cfg!(windows),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-path-context-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(path.join("workcell/allowed")).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn set(condition: Value) -> PolicySet {
        PolicySet::compile(&json!({}),&json!({"policy":["paths"]}),&[json!({"kind":"Policy","name":"paths","spec":{"rules":[{"id":"selected","tool":"Write","match":condition,"decide":"allow"}]}})]).unwrap()
    }
    #[test]
    fn actual_paths_resolve_all_targets_and_project_relative_roots_before_selection() {
        let root = Root::new();
        let cwd = root.0.join("workcell");
        let roots = Roots {
            project: &root.0,
            cwd: &cwd,
            workcell: &cwd,
            shared: None,
            own: None,
        };
        let policy = set(
            json!({"all":[{"path":{"within":"workcell"}},{"path":{"within":"./workcell/allowed"}},{"path":{"glob":["allowed/**"]}}]}),
        );
        assert_eq!(policy.within_roots().len(), 2);
        let targets = [PathBuf::from("allowed/new.txt")];
        let paths = observe(&policy, &roots, Some(&targets));
        assert!(
            policy
                .select_with_paths("Write", &Value::Null, None, None, Some(&paths))
                .unwrap()
                .matched
                .is_some()
        );
        let targets = [
            PathBuf::from("allowed/new.txt"),
            PathBuf::from("../outside.txt"),
        ];
        let paths = observe(&policy, &roots, Some(&targets));
        assert!(
            policy
                .select_with_paths("Write", &Value::Null, None, None, Some(&paths))
                .unwrap()
                .matched
                .is_none()
        );
        assert!(!cwd.join("allowed/new.txt").exists());
    }
    #[test]
    fn uncased_korean_directory_names_work_with_native_observations() {
        let root = Root::new();
        let cwd = root.0.join("workcell");
        fs::create_dir(cwd.join("자료")).unwrap();
        let roots = Roots {
            project: &root.0,
            cwd: &cwd,
            workcell: &cwd,
            shared: None,
            own: None,
        };
        let policy =
            set(json!({"all":[{"path":{"within":"workcell"}},{"path":{"glob":["자료/**"]}}]}));
        let paths = observe(&policy, &roots, Some(&[PathBuf::from("자료/new.txt")]));
        assert!(
            policy
                .select_with_paths("Write", &Value::Null, None, None, Some(&paths))
                .unwrap()
                .matched
                .is_some()
        );
    }
    #[test]
    fn unresolved_or_absent_extracted_paths_never_match_even_under_not() {
        let root = Root::new();
        let cwd = root.0.join("workcell");
        let roots = Roots {
            project: &root.0,
            cwd: &cwd,
            workcell: &cwd,
            shared: None,
            own: None,
        };
        let policy = set(json!({"not":{"path":{"within":"shared"}}}));
        let targets = [PathBuf::from("allowed/new.txt")];
        for extracted in [None, Some(targets.as_slice())] {
            let paths = observe(&policy, &roots, extracted);
            assert!(
                policy
                    .select_with_paths("Write", &Value::Null, None, None, Some(&paths))
                    .unwrap()
                    .matched
                    .is_none()
            );
        }
        let policy = set(json!({"not":{"path":{"within":"workcell"}}}));
        let paths = observe(
            &policy,
            &roots,
            Some(&[PathBuf::from("missing/../outside")]),
        );
        assert!(paths.targets[0].is_none());
        assert!(
            policy
                .select_with_paths("Write", &Value::Null, None, None, Some(&paths))
                .unwrap()
                .matched
                .is_none()
        );
    }
}
