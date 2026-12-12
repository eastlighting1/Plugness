//! Narrow, independently expected M0 engine properties; no runtime acceptance grant.
use plugness_ir::{canonical, schema, snapshot};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[test]
fn ir40_ir41_fingerprint_has_exact_fields_omission_and_independent_golden() {
    use plugness_ir::fingerprint::{Frontend, Host, Input, LaunchedBy, Os, Workcell};
    use plugness_types::Level;
    // SHA-256 independently computed with Node crypto from this literal JCS input.
    let simple = Input {
        host: Some(Host {
            name: "codex",
            binary_version: "1.2.3",
        }),
        live_revision_at_start: Some(7),
        plugness_version: Some("0.1.0"),
        ..Input::default()
    };
    assert_eq!(
        simple.hash().unwrap(),
        "sha256:c8539be41c348e7a750c2ff5c59f6b0fe177f3b7206b04fd6523980d7d756dbe"
    );
    assert_eq!(
        simple.projection().unwrap(),
        json!({"host":{"name":"codex","binary_version":"1.2.3"},"live_revision_at_start":7,"plugness_version":"0.1.0"})
    );
    assert_eq!(Input::default().projection().unwrap(), json!({}));
    let hash: plugness_types::Sha256 = "a".repeat(64).parse().unwrap();
    let extensions = BTreeMap::from([("ext".into(), hash.clone())]);
    let connectors = BTreeMap::from([("conn".into(), hash.clone())]);
    let levels = BTreeMap::from([
        ("EGR".into(), Level::L1),
        ("FNC".into(), Level::L2),
        ("POL".into(), Level::L3),
        ("ISH".into(), Level::L0),
    ]);
    let mut full = Input {
        plugness_version: Some("p"),
        driver_version: Some("d"),
        host: Some(Host {
            name: "codex",
            binary_version: "h",
        }),
        blueprint_hash: Some("bp"),
        snapshot_id: Some("snap"),
        extension_code_hashes: Some(&extensions),
        connector_code_hashes: Some(&connectors),
        live_revision_at_start: Some(7),
        os: Some(Os {
            name: "windows",
            arch: "x64",
        }),
        schema_version: Some("schema"),
        resolver_version: Some("resolver"),
        price_table_version: Some("price"),
        scanner_version: Some("scanner"),
        workcell: Some(Workcell {
            mode: "worktree",
            base_commit: "commit",
        }),
        brief_hash: Some("brief"),
        knowledge_index_version: Some(8),
        launched_by: Some(LaunchedBy::Plugness),
        capability_manifest_version: Some("cap"),
        measured_levels: Some(&levels),
        frontend: Some(Frontend {
            name: "ir",
            version: "f",
            binary_sha256: &hash,
        }),
        golden_id: Some("golden"),
    };
    assert_eq!(
        full.projection().unwrap(),
        json!({
            "plugness_version":"p","driver_version":"d","host":{"name":"codex","binary_version":"h"},
            "blueprint_hash":"bp","snapshot_id":"snap","extension_code_hashes":{"ext":"a".repeat(64)},"connector_code_hashes":{"conn":"a".repeat(64)},
            "live_revision_at_start":7,"os":{"name":"windows","arch":"x64"},"schema_version":"schema","resolver_version":"resolver","price_table_version":"price","scanner_version":"scanner",
            "workcell":{"mode":"worktree","base_commit":"commit"},"brief_hash":"brief","knowledge_index_version":8,"launched_by":"plugness",
            "capability_manifest_version":"cap","measured_levels":{"EGR":"L1","FNC":"L2","POL":"L3","ISH":"L0"},"frontend":{"name":"ir","version":"f","binary_sha256":"a".repeat(64)},"golden_id":"golden"
        })
    );
    assert_eq!(full.projection().unwrap().as_object().unwrap().len(), 21);
    let baseline = full.hash().unwrap();
    // Each declared observation must both disappear on None and affect the hash
    // when changed. This catches fields silently omitted from the serializer.
    macro_rules! field_case {
        ($field:ident, $changed:expr) => {{
            let old = full.$field.take();
            let omitted = full.projection().unwrap();
            assert_eq!(omitted.as_object().unwrap().len(), 20, stringify!($field));
            assert!(omitted.get(stringify!($field)).is_none());
            assert_ne!(full.hash().unwrap(), baseline, stringify!($field));
            full.$field = Some($changed);
            assert_ne!(full.hash().unwrap(), baseline, stringify!($field));
            full.$field = old;
            assert_eq!(full.hash().unwrap(), baseline);
        }};
    }
    let changed_hashes = BTreeMap::from([("changed".into(), "b".repeat(64).parse().unwrap())]);
    let changed_levels = BTreeMap::from([("EGR".into(), Level::L3)]);
    field_case!(plugness_version, "changed");
    field_case!(driver_version, "changed");
    field_case!(
        host,
        Host {
            name: "claude",
            binary_version: "new"
        }
    );
    field_case!(blueprint_hash, "changed");
    field_case!(snapshot_id, "changed");
    field_case!(extension_code_hashes, &changed_hashes);
    field_case!(connector_code_hashes, &changed_hashes);
    field_case!(live_revision_at_start, 9);
    field_case!(
        os,
        Os {
            name: "linux",
            arch: "arm64"
        }
    );
    field_case!(schema_version, "changed");
    field_case!(resolver_version, "changed");
    field_case!(price_table_version, "changed");
    field_case!(scanner_version, "changed");
    field_case!(
        workcell,
        Workcell {
            mode: "copy",
            base_commit: "new"
        }
    );
    field_case!(brief_hash, "changed");
    field_case!(knowledge_index_version, 9);
    field_case!(launched_by, LaunchedBy::Host);
    field_case!(capability_manifest_version, "changed");
    field_case!(measured_levels, &changed_levels);
    field_case!(
        frontend,
        Frontend {
            name: "yaml",
            version: "new",
            binary_sha256: &hash
        }
    );
    field_case!(golden_id, "changed");
    let empty = BTreeMap::new();
    assert_ne!(
        Input {
            connector_code_hashes: Some(&empty),
            ..Input::default()
        }
        .hash()
        .unwrap(),
        Input::default().hash().unwrap()
    );
    assert!(
        Input {
            live_revision_at_start: Some(canonical::MAX_SAFE_INTEGER + 1),
            ..Input::default()
        }
        .hash()
        .is_err()
    );
    assert!(
        Input {
            scanner_version: Some("bad\0version"),
            ..Input::default()
        }
        .hash()
        .is_err()
    );
    let invalid = BTreeMap::from([("Invalid Name".into(), hash)]);
    assert!(
        Input {
            extension_code_hashes: Some(&invalid),
            ..Input::default()
        }
        .hash()
        .is_err()
    );
    assert_eq!(
        Input {
            launched_by: Some(LaunchedBy::Host),
            ..Input::default()
        }
        .projection()
        .unwrap(),
        json!({"launched_by":"host"})
    );
}

#[test]
fn ir56_brief_hash_commits_template_name_spec_and_resolved_values() {
    use plugness_ir::fingerprint::brief_hash;
    let spec = json!({"optional":[],"references":[],"required":["base_commit","done_criteria","goal","task_id"],"template":"{{goal}}","types":{"base_commit":"string","done_criteria":"list","goal":"string","task_id":"string"}});
    let values = json!({"base_commit":"1".repeat(40),"done_criteria":["tests pass"],"goal":"review","task_id":"t1"});
    let name = "brief".parse().unwrap();
    let hash = brief_hash(
        &name,
        spec.as_object().unwrap(),
        values.as_object().unwrap(),
    )
    .unwrap();
    // Independent Node crypto SHA-256 over two hand-written canonical literals.
    assert_eq!(
        hash,
        "sha256:3abfd901dbdd08d253f048a0c7b1b160afeaaa3cceac13e0ada3191092432c12"
    );
    for field in ["base_commit", "goal", "task_id"] {
        let mut changed = values.clone();
        changed[field] = json!(if field == "base_commit" {
            "2222222222222222222222222222222222222222"
        } else {
            "changed"
        });
        assert_ne!(
            brief_hash(
                &name,
                spec.as_object().unwrap(),
                changed.as_object().unwrap()
            )
            .unwrap(),
            hash
        );
    }
    let mut changed = spec.clone();
    changed["template"] = json!("Goal: {{goal}}");
    assert_ne!(
        brief_hash(
            &name,
            changed.as_object().unwrap(),
            values.as_object().unwrap()
        )
        .unwrap(),
        hash
    );
    assert_ne!(
        brief_hash(
            &"other".parse().unwrap(),
            spec.as_object().unwrap(),
            values.as_object().unwrap()
        )
        .unwrap(),
        hash
    );
    assert_eq!(
        brief_hash(
            &name,
            spec.as_object().unwrap(),
            values.as_object().unwrap()
        )
        .unwrap(),
        hash
    );

    for bad in [
        json!(1.5),
        json!(9007199254740992_i64),
        json!("bad\0value"),
        json!({"bad\0key":"value"}),
    ] {
        let mut invalid_values = values.clone();
        invalid_values["goal"] = bad.clone();
        assert!(
            brief_hash(
                &name,
                spec.as_object().unwrap(),
                invalid_values.as_object().unwrap()
            )
            .is_err()
        );
        let mut invalid_template = spec.clone();
        invalid_template["template"] = bad;
        assert!(
            brief_hash(
                &name,
                invalid_template.as_object().unwrap(),
                values.as_object().unwrap()
            )
            .is_err()
        );
    }
    let mut deep = json!("leaf");
    for _ in 0..33 {
        deep = json!([deep]);
    }
    let mut invalid_values = values;
    invalid_values["goal"] = deep;
    assert!(
        brief_hash(
            &name,
            spec.as_object().unwrap(),
            invalid_values.as_object().unwrap()
        )
        .is_err()
    );
}

fn input() -> Value {
    json!({"irVersion":"plugness.dev/ir/v1alpha1",
    "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},
    "inputs":[{"path":"project.json","sha256":"b".repeat(64)}],
    "resources":[
        {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
        {"kind":"Cache","name":"cache","spec":{"task_types":["review","analysis"],"ttl":"60s"}}
    ]})
}

#[test]
fn ir39_blueprint_hash_exact_closure_selected_class_requires_and_exclusions() {
    let mut document = input();
    document["resources"].as_array_mut().unwrap().extend([
        json!({"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[],"shield":[],"policy":["p"]}}),
        json!({"kind":"Policy","name":"p","spec":{"rules":[],"extensions":["guard"]}}),
        json!({"kind":"Extension","name":"guard","spec":{"type":"rule","run":["guard"],"timeout":"1s","protocol":1}}),
    ]);
    let hash = |value: &Value| {
        snapshot::candidate(value)
            .unwrap()
            .indexed()
            .unwrap()
            .0
            .blueprint_hash("worker")
            .unwrap()
    };
    let candidate = snapshot::candidate(&document).unwrap();
    let (index, _) = candidate.indexed().unwrap();
    let project = index.resource("Project", "demo").unwrap();
    // Explicit expected closure: transitive Extension and Policy, sorted by
    // kind/name. Unreferenced Cache and Project resource are not in closure.
    let expected = json!({
        "blueprint":index.resource("Blueprint","worker").unwrap(),
        "closure":[index.resource("Extension","guard").unwrap(),index.resource("Policy","p").unwrap()],
        "project":{"class":project["spec"]["classes"]["standard"],"limits":project["spec"]["limits"],"requires":project["spec"]["requires"]}
    });
    let original = hash(&document);
    assert_eq!(
        original,
        format!("sha256:{}", canonical::hash(&expected).unwrap())
    );
    for (path, replacement) in [
        ("/resources/0/spec/classes/standard/model", json!("changed")),
        ("/resources/4/spec/run", json!(["other-guard"])),
    ] {
        let mut changed = document.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        assert_ne!(hash(&changed), original, "{path}");
    }
    let mut changed = document.clone();
    changed["resources"][0]["spec"]["requires"] = json!({"egress":"L2"});
    assert_ne!(hash(&changed), original);
    changed = document.clone();
    changed["resources"][1]["spec"]["ttl"] = json!("2h");
    assert_eq!(hash(&changed), original);
    changed["resources"][0]["spec"]["classes"]["unrelated"] =
        json!({"model":"another","max_turns":1});
    assert_eq!(hash(&changed), original);
    changed["resources"].as_array_mut().unwrap().reverse();
    assert_eq!(hash(&changed), original);
}

#[test]
fn ir32_ir35_snapshot_identity_separates_transport_from_every_changed_spec() {
    let original = input();
    let baseline = snapshot::candidate(&original).unwrap();
    let mut equivalent = original.clone();
    equivalent["frontend"]["version"] = json!("9.8.7");
    equivalent["frontend"]["binarySha256"] = json!("c".repeat(64));
    equivalent["inputs"] = json!([]);
    equivalent["resources"][0]["origin"] =
        json!({"spec":{"layer":"project","source":"elsewhere.json"}});
    equivalent["resources"][1]["spec"]["task_types"] = json!(["analysis", "review"]);
    equivalent["resources"][1]["spec"]["ttl"] = json!("1m");
    equivalent["resources"].as_array_mut().unwrap().reverse();
    assert_eq!(snapshot::candidate(&equivalent).unwrap().id, baseline.id);
    for (path, replacement) in [
        ("/resources/0/spec/classes/standard/model", json!("other")),
        ("/resources/0/spec/classes/standard/max_turns", json!(21)),
        ("/resources/1/spec/ttl", json!("2m")),
        ("/resources/1/spec/task_types", json!(["review"])),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        let candidate = snapshot::candidate(&changed).unwrap();
        assert_ne!(
            candidate.id, baseline.id,
            "uncommitted spec mutation {path}"
        );
        assert!(snapshot::verify_bytes(&candidate.bytes, &baseline.id[7..]).is_err());
    }
    let stored = snapshot::verify_bytes(&baseline.bytes, &baseline.id[7..]).unwrap();
    assert_eq!(stored.as_object().unwrap().len(), 2);
    assert_eq!(
        canonical::hash(&stored["resources"]).unwrap(),
        baseline.id[7..]
    );
    // Canonically valid JSON with the same data is still invalid stored bytes.
    assert!(
        snapshot::verify_bytes(
            &serde_json::to_vec_pretty(&stored).unwrap(),
            &baseline.id[7..]
        )
        .is_err()
    );
}

#[test]
fn ir21_sidecar_stamp_safe_integer_edges_and_tampering_are_checked() {
    let mut document = input();
    for resource in document["resources"].as_array_mut().unwrap() {
        resource["origin"] = json!({"spec":{"layer":"project","source":"project.json"}});
    }
    let candidate = snapshot::candidate(&document).unwrap();
    assert!(matches!(
        snapshot::sidecar(&candidate, &BTreeMap::new()),
        Err(snapshot::SidecarError::MissingStamp(_))
    ));
    for mtime_ms in [-canonical::MAX_SAFE_INTEGER, 0, canonical::MAX_SAFE_INTEGER] {
        let stamps = BTreeMap::from([(
            "project.json".into(),
            snapshot::FileStamp {
                size: canonical::MAX_SAFE_INTEGER as u64,
                mtime_ms,
            },
        )]);
        let bytes = snapshot::sidecar(&candidate, &stamps).unwrap();
        assert!(
            snapshot::restore_with_sidecar(&candidate.bytes, &bytes, &candidate.id[7..]).is_ok()
        );
        let sidecar: Value = serde_json::from_slice(&bytes).unwrap();
        for (field, value) in [("size", json!(-1)), ("mtimeMs", json!("0"))] {
            let mut corrupt = sidecar.clone();
            corrupt["inputs"][0][field] = value;
            assert!(
                snapshot::restore_with_sidecar(
                    &candidate.bytes,
                    &canonical::to_vec(&corrupt).unwrap(),
                    &candidate.id[7..]
                )
                .is_err()
            );
        }
    }
    for stamp in [
        snapshot::FileStamp {
            size: canonical::MAX_SAFE_INTEGER as u64 + 1,
            mtime_ms: 0,
        },
        snapshot::FileStamp {
            size: 0,
            mtime_ms: canonical::MAX_SAFE_INTEGER + 1,
        },
        snapshot::FileStamp {
            size: 0,
            mtime_ms: -canonical::MAX_SAFE_INTEGER - 1,
        },
    ] {
        assert!(matches!(
            snapshot::sidecar(
                &candidate,
                &BTreeMap::from([("project.json".into(), stamp)])
            ),
            Err(snapshot::SidecarError::InvalidStamp(_))
        ));
    }
}

#[test]
fn rs_param_defaults_preserve_explicit_overrides_and_do_not_invent_example_limits() {
    let project =
        json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}});
    // Independent Annex B catalog values, not generated constants as an oracle.
    for (kind, seed, pointer, expected, replacement) in [
        (
            "Project",
            json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}),
            "/hooks/timeout",
            json!("2s"),
            json!("3s"),
        ),
        (
            "Project",
            json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}),
            "/approvals/timeout",
            json!("15m"),
            json!("20m"),
        ),
        (
            "Blueprint",
            json!({"instructions":"Keep\r\n text ","tools":[]}),
            "/links/max_depth",
            json!(2),
            json!(3),
        ),
        (
            "Shield",
            json!({}),
            "/input/max_bytes",
            json!(1048576),
            json!(2048),
        ),
        (
            "Cache",
            json!({"task_types":["review"]}),
            "/max_entries",
            json!(10000),
            json!(11),
        ),
        (
            "Cache",
            json!({"task_types":["review"]}),
            "/ttl",
            json!("1h"),
            json!("2h"),
        ),
        (
            "Egress",
            json!({"allow":[]}),
            "/max_request_bytes",
            json!(1048576),
            json!(17),
        ),
        (
            "Egress",
            json!({"allow":[]}),
            "/max_response_bytes",
            json!(10485760),
            json!(19),
        ),
        (
            "Operations",
            json!({}),
            "/dispatch/max_concurrent",
            json!(4),
            json!(7),
        ),
        (
            "Operations",
            json!({}),
            "/scale/retries/jitter_permille",
            json!(100),
            json!(101),
        ),
    ] {
        let normalized = schema::normalize_spec(kind, "test", &seed, &project)
            .unwrap()
            .value;
        assert_eq!(
            normalized.pointer(pointer),
            Some(&expected),
            "{kind}{pointer}"
        );
        let mut explicit = normalized;
        *explicit.pointer_mut(pointer).unwrap() = replacement.clone();
        let renormalized = schema::normalize_spec(kind, "test", &explicit, &project)
            .unwrap()
            .value;
        assert_eq!(
            renormalized.pointer(pointer),
            Some(&replacement),
            "overrode explicit {kind}{pointer}"
        );
        assert_eq!(
            renormalized, explicit,
            "normalization not idempotent for {kind}"
        );
    }
    let budget = schema::normalize_spec("Budget", "test", &json!({"limits":{"task_usd":"4"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"2"}}}}), &json!({})).unwrap().value;
    assert_eq!(
        budget["limits"],
        json!({"task_usd":"4"}),
        "RS-PARAM-79 examples must not become defaults"
    );
    assert_eq!(budget["waiting_timeout"], json!("1h"));
}
