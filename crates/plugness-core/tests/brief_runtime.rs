use plugness_core::brief_runtime::{persist, resolve};
use serde_json::{Value, json};
use std::fs;
fn ir() -> Value {
    json!({"resources":[{"kind":"Brief","name":"template","spec":{"template":"Goal: {{goal}}\n{{#each done_criteria}}- {{this}}\n{{/each}}"}},{"kind":"Brief","name":"task","spec":{"from":"template","values":{"task_id":"task-1","goal":"Ship","done_criteria":["Tests pass"],"base_commit":"HEAD"}}}]})
}
#[test]
fn runtime_brief_values_and_reference_validation() {
    let valid = ir();
    let out = resolve(&valid, "task", None).unwrap();
    assert_eq!(out.text, "Goal: Ship\n- Tests pass\n");
    assert!(out.template_hash.starts_with("sha256:"));
    assert_eq!(out.template_hash.len(), 71);
    assert!(out.fingerprint_brief_hash.starts_with("sha256:"));
    assert_eq!(out.fingerprint_brief_hash.len(), 71);
    for (field, value, code) in [
        ("goal", json!(""), "PLG-3107"),
        ("done_criteria", json!([]), "PLG-3107"),
        ("base_commit", json!("branch"), "PLG-3107"),
        ("task_id", json!("../escape"), "PLG-3107"),
        ("goal", json!(1), "PLG-3106"),
        ("extra", json!("x"), "PLG-3104"),
    ] {
        let mut doc = valid.clone();
        doc["resources"][1]["spec"]["values"][field] = value;
        assert_eq!(resolve(&doc, "task", None).err().unwrap().code, code);
    }
    let mut missing = valid.clone();
    missing["resources"][1]["spec"]["values"]
        .as_object_mut()
        .unwrap()
        .remove("goal");
    assert_eq!(
        resolve(&missing, "task", None).err().unwrap().code,
        "PLG-3105"
    );
    assert_eq!(
        resolve(&valid, "template", None).err().unwrap().code,
        "PLG-3114"
    );
}
#[test]
fn runtime_brief_external_yaml_and_immutable_material() {
    let root = std::env::temp_dir().join(format!("plugness-brief-runtime-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("runtime.yaml");
    fs::write(&input,"apiVersion: plugness/v1alpha1\nkind: Brief\nmetadata: {name: runtime}\nspec:\n  from: template\n  values: {task_id: task-1, goal: External, done_criteria: [Passed], base_commit: none}\n").unwrap();
    let rendered = resolve(&ir(), "ignored", Some(&input)).unwrap();
    assert!(rendered.text.contains("External"));
    let hash = persist(&root, "session-1", &rendered).unwrap();
    assert_eq!(hash.len(), 64);
    assert_eq!(persist(&root, "session-1", &rendered).unwrap(), hash);
    let directory = root.join(".plugness/state/sessions/session-1");
    assert_eq!(
        fs::read_to_string(directory.join("brief.md")).unwrap(),
        rendered.text
    );
    for name in ["brief.md", "brief.values.json"] {
        let path = directory.join(name);
        assert!(fs::metadata(&path).unwrap().permissions().readonly());
        #[cfg(windows)]
        {
            let mut permissions = fs::metadata(&path).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)] // Windows-only owned fixture cleanup.
            permissions.set_readonly(false);
            fs::set_permissions(path, permissions).unwrap();
        }
    }
    assert!(persist(&root, "../escape", &rendered).is_err());
    fs::remove_dir_all(root).unwrap();
}
