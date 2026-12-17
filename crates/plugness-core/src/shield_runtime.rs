//! Runtime Shield consumers: inspection is not delivery until its audit commits.
use plugness_ir::{
    canonical,
    input_shield::{ClassifierResult, Shield, Source, Verdict},
    trail_mask::Secret,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
pub struct InputResult {
    pub delivery: String,
    pub blocked: bool,
    pub flagged: bool,
}
pub fn inspect_input(
    shields: &[Shield],
    bytes: &[u8],
    source: Source<'_>,
    reference: &str,
    mime: &str,
    classifiers: &BTreeMap<String, ClassifierResult>,
    mut audit: impl FnMut(Value) -> Result<(), &'static str>,
) -> Result<InputResult, &'static str> {
    let mut result = InputResult {
        delivery: String::new(),
        blocked: false,
        flagged: false,
    };
    // Even an explicitly empty Shield list must preserve the untrusted boundary.
    let fallback;
    let shields = if shields.is_empty() {
        let spec =
            plugness_ir::schema::normalize_spec("Shield", "boundary", &json!({}), &Value::Null)
                .map_err(|_| "shield_configuration")?
                .value;
        fallback = vec![Shield::compile("boundary", &spec).map_err(|_| "shield_configuration")?];
        &fallback
    } else {
        shields
    };
    for shield in shields {
        let assessment = shield
            .evaluate(
                bytes,
                source,
                reference,
                mime,
                classifiers.get(shield.name()).copied(),
            )
            .map_err(|_| "shield_input")?;
        let verdict = match assessment.verdict() {
            Verdict::Pass => "pass",
            Verdict::Flag => "flag",
            Verdict::Block => "block",
        };
        let source = match source {
            Source::User => "user".into(),
            Source::Tool(n) => format!("tool:{n}"),
            Source::Connector { connector, tool } => format!("connector:{connector}.{tool}"),
            Source::Retrieval(n) => format!("retrieval:{n}"),
            Source::Agent(n) => format!("agent:{n}"),
        };
        audit(
            json!({"direction":"input","source":source,"shield":shield.name(),"result":verdict,"reason":assessment.reason(),"rule_id":assessment.rule_ids(),"score":assessment.classifier_score(),"sha256":assessment.sha256().as_str(),"bytes":assessment.byte_count()}),
        )?;
        if assessment.verdict() == Verdict::Block {
            result.blocked = true;
            result.delivery = assessment.delivery().unwrap_or("").into();
            return Ok(result);
        }
        if assessment.verdict() == Verdict::Flag || result.delivery.is_empty() {
            result.delivery = assessment.delivery().unwrap_or("").into();
        }
        result.flagged |= assessment.verdict() == Verdict::Flag;
    }
    Ok(result)
}
#[derive(Clone, Debug)]
pub struct Finding {
    pub rule: String,
    pub location: String,
    pub secret_name: Option<String>,
}
impl Finding {
    pub fn value(&self) -> Value {
        json!({"rule":self.rule,"location":self.location,"secret_name":self.secret_name})
    }
}
pub fn scan(
    bytes: &[u8],
    location: &str,
    secrets: &[Secret],
    patterns: &Value,
) -> Result<Vec<Finding>, &'static str> {
    let mut found = Vec::new();
    for secret in secrets.iter().filter(|s| s.value.len() >= 8) {
        for form in plugness_ir::trail_mask::secret_forms(&secret.value) {
            if bytes.windows(form.len()).any(|w| w == form.as_bytes()) {
                found.push(Finding {
                    rule: "secret".into(),
                    location: location.into(),
                    secret_name: Some(secret.name.clone()),
                });
                break;
            }
        }
    }
    let text = String::from_utf8_lossy(bytes);
    for (id, pattern) in [
        (
            "pii/v1/email",
            r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}",
        ),
        (
            "pii/v1/phone",
            r"\b(?:\+?[0-9]{1,3}[- .])?[0-9]{2,3}[- .][0-9]{3,4}[- .][0-9]{4}\b",
        ),
        ("pii/v1/card", r"\b(?:[0-9][ -]?){13,19}\b"),
        ("pii/v1/kr_rrn", r"\b[0-9]{6}-[1-8][0-9]{6}\b"),
    ] {
        let regex = regex::Regex::new(pattern).map_err(|_| "scanner_error")?;
        for m in regex.find_iter(&text) {
            let digits: Vec<u32> = m.as_str().chars().filter_map(|c| c.to_digit(10)).collect();
            if id.ends_with("/card") && !luhn(&digits) {
                continue;
            }
            if id.ends_with("/kr_rrn") && !rrn(&digits) {
                continue;
            }
            found.push(Finding {
                rule: id.into(),
                location: format!("{location}:{}", m.start()),
                secret_name: None,
            });
        }
    }
    for pattern in patterns.as_array().ok_or("scanner_configuration")? {
        let regex = regex::Regex::new(pattern["regex"].as_str().ok_or("scanner_configuration")?)
            .map_err(|_| "scanner_configuration")?;
        if let Some(m) = regex.find(&text) {
            found.push(Finding {
                rule: pattern["id"]
                    .as_str()
                    .ok_or("scanner_configuration")?
                    .into(),
                location: format!("{location}:{}", m.start()),
                secret_name: None,
            });
        }
    }
    Ok(found)
}
fn luhn(d: &[u32]) -> bool {
    (13..=19).contains(&d.len())
        && d.iter().any(|d| *d != 0)
        && d.iter()
            .rev()
            .enumerate()
            .map(|(i, n)| {
                let n = if i % 2 == 1 { n * 2 } else { *n };
                if n > 9 { n - 9 } else { n }
            })
            .sum::<u32>()
            % 10
            == 0
}
fn rrn(d: &[u32]) -> bool {
    d.len() == 13
        && (1..=12).contains(&(d[2] * 10 + d[3]))
        && (1..=31).contains(&(d[4] * 10 + d[5]))
        && (11
            - d[..12]
                .iter()
                .zip([2, 3, 4, 5, 6, 7, 8, 9, 2, 3, 4, 5])
                .map(|(d, w)| d * w)
                .sum::<u32>()
                % 11)
            % 10
            == d[12]
}
pub fn path_allowed(path: &str, patterns: &Value) -> bool {
    if path.parse::<plugness_types::ProjectPath>().is_err() {
        return false;
    }
    patterns.as_array().is_some_and(|patterns| {
        patterns.iter().any(|p| {
            p.as_str().is_some_and(|p| {
                if cfg!(windows) {
                    plugness_ir::policy_condition::glob_match(
                        &p.to_lowercase(),
                        &path.to_lowercase(),
                    )
                } else {
                    plugness_ir::policy_condition::glob_match(p, path)
                }
            })
        })
    })
}
pub fn inspect_output(
    specs: &[Value],
    output: &Value,
    files: &[crate::session_delivery::File],
    secrets: &[Secret],
) -> Result<Vec<Finding>, &'static str> {
    let mut findings = Vec::new();
    if specs.is_empty() {
        findings.extend(
            scan(
                &serde_json::to_vec(output).map_err(|_| "invalid_output")?,
                "response",
                secrets,
                &json!([]),
            )?
            .into_iter()
            .filter(|f| f.secret_name.is_some()),
        );
        for file in files {
            findings.extend(
                scan_file(file, secrets, &json!([]))?
                    .into_iter()
                    .filter(|f| f.secret_name.is_some()),
            );
        }
    }
    for spec in specs {
        if spec["output"]["external"] == true {
            return Err("external_scanner_unavailable");
        }
        let patterns = &spec["output"]["pii"]["patterns"];
        findings.extend(scan(
            &serde_json::to_vec(output).map_err(|_| "invalid_output")?,
            "response",
            secrets,
            patterns,
        )?);
        for file in files {
            findings.extend(scan_file(file, secrets, patterns)?);
            if file.name == "workcell.diff" {
                for path in diff_paths(&file.bytes)? {
                    if !path_allowed(&path, &spec["output"]["allowed_paths"]) {
                        findings.push(Finding {
                            rule: "path_not_allowed".into(),
                            location: path,
                            secret_name: None,
                        });
                    }
                }
            } else if !path_allowed(&file.name, &spec["output"]["allowed_paths"]) {
                findings.push(Finding {
                    rule: "path_not_allowed".into(),
                    location: file.name.clone(),
                    secret_name: None,
                });
            }
        }
    }
    Ok(findings)
}
struct DecodedDiff { paths:Vec<String>, payloads:Vec<(String,Vec<u8>)> }
fn scan_file(file:&crate::session_delivery::File,secrets:&[Secret],patterns:&Value)->Result<Vec<Finding>,&'static str> {
    if file.name!="workcell.diff" {return scan(&file.bytes,&file.name,secrets,patterns);}
    let diff=decode_diff(&file.bytes)?;
    let mut findings=Vec::new();
    for path in &diff.paths {findings.extend(scan(path.as_bytes(),path,secrets,patterns)?);}
    for (location,bytes) in diff.payloads {findings.extend(scan(&bytes,&location,secrets,patterns)?);}
    Ok(findings)
}
/// The texts of one delivered file for an external scanner. A Workcell diff is
/// stored in an encoded form that a scanner cannot read, so it gets the content.
pub(crate) fn external_texts(file:&crate::session_delivery::File)->Result<Vec<(String,String)>,&'static str> {
    let text=|bytes:&[u8]|String::from_utf8_lossy(bytes).into_owned();
    if file.name!="workcell.diff" {return Ok(vec![(file.name.clone(),text(&file.bytes))]);}
    let diff=decode_diff(&file.bytes)?;
    let mut out=diff.payloads.into_iter().filter(|(location,_)|!location.ends_with(":before")).map(|(location,bytes)|(location,text(&bytes))).collect::<Vec<_>>();
    if !diff.paths.is_empty(){out.push(("workcell.diff:paths".into(),diff.paths.join("\n")));}
    Ok(out)
}
fn exact(value:&Value,keys:&[&str])->bool {
    value.as_object().is_some_and(|o|o.len()==keys.len() && keys.iter().all(|key|o.contains_key(*key)))
}
fn decode_hex(text:&str,left:&mut usize)->Result<Vec<u8>,&'static str> {
    if text.len()%2!=0 || text.len()/2>*left {return Err("invalid_diff");}
    let digit=|v:u8|match v {b'0'..=b'9'=>Ok(v-b'0'),b'a'..=b'f'=>Ok(v-b'a'+10),_=>Err("invalid_diff")};
    let mut bytes=Vec::with_capacity(text.len()/2);
    for pair in text.as_bytes().chunks_exact(2){bytes.push(digit(pair[0])?*16+digit(pair[1])?);}
    *left-=bytes.len();Ok(bytes)
}
fn diff_path(path:&str)->Result<(),&'static str> {
    if path=="." || path.parse::<plugness_types::ProjectPath>().is_err() || path.chars().any(char::is_control)
        || path.split('/').count()>65 || path.eq_ignore_ascii_case(".git") || path.to_ascii_lowercase().starts_with(".git/")
        || path.eq_ignore_ascii_case(".plugness/state") || path.to_ascii_lowercase().starts_with(".plugness/state/") {return Err("invalid_diff");}
    Ok(())
}
fn diff_side(value:&Value,path:&str,side:&str,left:&mut usize,out:&mut DecodedDiff)->Result<(),&'static str> {
    if value.is_null(){return Ok(());}
    match value["kind"].as_str() {
        Some("directory") if exact(value,&["kind"])=>Ok(()),
        Some("file") if exact(value,&["kind","size","sha256","contentHex"])=>{
            let bytes=decode_hex(value["contentHex"].as_str().ok_or("invalid_diff")?,left)?;
            if value["size"].as_u64()!=Some(bytes.len() as u64) || value["sha256"]!=canonical::sha256_hex(&bytes){return Err("invalid_diff");}
            out.payloads.push((format!("{path}:{side}"),bytes));Ok(())
        },
        _=>Err("invalid_diff"),
    }
}
fn decode_diff(bytes:&[u8])->Result<DecodedDiff,&'static str> {
    if bytes.len()>crate::workcell_diff::DIFF_MAX_BYTES{return Err("invalid_diff");}
    if !bytes.iter().copied().find(|b|!b.is_ascii_whitespace()).is_some_and(|b|b==b'{') {
        let paths=unified_diff_paths(bytes)?;
        for path in &paths {diff_path(path)?;}
        if bytes.windows(b"GIT binary patch".len()).any(|v|v==b"GIT binary patch") {return Err("unsupported_binary_diff");}
        return Ok(DecodedDiff{paths,payloads:vec![("workcell.diff:patch".into(),bytes.to_vec())]});
    }
    let value=plugness_ir::document::parse_unique_json(bytes).map_err(|_|"invalid_diff")?;
    if value["format"]!="plugness-workcell-diff-v1" {return Err("invalid_diff");}
    let mut out=DecodedDiff{paths:Vec::new(),payloads:Vec::new()};
    let mut left=crate::workcell_diff::DIFF_MAX_BYTES;
    let mut seen=std::collections::BTreeSet::new();
    match value["mode"].as_str() {
        Some("copy") if exact(&value,&["format","mode","changes"])=>{
            let rows=value["changes"].as_array().filter(|r|r.len()<=100_000).ok_or("invalid_diff")?;
            for row in rows {
                if !exact(row,&["path","before","after"]) || row["before"]==row["after"] {return Err("invalid_diff");}
                let path=row["path"].as_str().ok_or("invalid_diff")?;diff_path(path)?;
                let key=if cfg!(windows){path.to_lowercase()}else{path.to_owned()};
                if !seen.insert(key){return Err("invalid_diff");}
                out.paths.push(path.into());
                diff_side(&row["before"],path,"before",&mut left,&mut out)?;
                diff_side(&row["after"],path,"after",&mut left,&mut out)?;
            }
        },
        Some("worktree") if exact(&value,&["format","mode","base_commit","head_commit","gitBinaryPatchHex","untracked"])=>{
            for key in ["base_commit","head_commit"] {
                let id=value[key].as_str().ok_or("invalid_diff")?;
                if !matches!(id.len(),40|64) || !id.bytes().all(|b|b.is_ascii_digit() || (b'a'..=b'f').contains(&b)){return Err("invalid_diff");}
            }
            let patch=decode_hex(value["gitBinaryPatchHex"].as_str().ok_or("invalid_diff")?,&mut left)?;
            if patch.windows(b"GIT binary patch".len()).any(|v|v==b"GIT binary patch"){return Err("unsupported_binary_diff");}
            let paths=unified_diff_paths(&patch)?;
            for path in &paths {diff_path(path)?;}
            out.paths.extend(paths);out.payloads.push(("workcell.diff:patch".into(),patch));
            let rows=value["untracked"].as_array().filter(|r|r.len()<=100_000).ok_or("invalid_diff")?;
            for row in rows {
                if !exact(row,&["path","after"]) || row["after"]["kind"]!="file" {return Err("invalid_diff");}
                let path=row["path"].as_str().ok_or("invalid_diff")?;diff_path(path)?;
                let key=if cfg!(windows){path.to_lowercase()}else{path.to_owned()};
                if !seen.insert(key) || out.paths.iter().any(|p|if cfg!(windows){p.eq_ignore_ascii_case(path)}else{p==path}) {return Err("invalid_diff");}
                out.paths.push(path.into());diff_side(&row["after"],path,"after",&mut left,&mut out)?;
            }
        },
        _=>return Err("invalid_diff"),
    }
    Ok(out)
}
/// Fail closed on quoted/binary/unsupported patch syntax rather than lose paths.
fn diff_paths(bytes: &[u8]) -> Result<Vec<String>, &'static str> {
    Ok(decode_diff(bytes)?.paths)
}
fn unified_diff_paths(bytes: &[u8]) -> Result<Vec<String>, &'static str> {
    let text = std::str::from_utf8(bytes).map_err(|_| "invalid_diff")?;
    let mut paths = Vec::new();
    let mut symlink = false;
    for line in text.lines() {
        if line.starts_with("diff --git ") {
            symlink = false;
            let pair = line
                .trim_start_matches("diff --git ")
                .split_whitespace()
                .collect::<Vec<_>>();
            if pair.len() != 2 {
                return Err("invalid_diff");
            }
            for path in pair {
                paths.push(
                    path.strip_prefix("a/")
                        .or_else(|| path.strip_prefix("b/"))
                        .ok_or("invalid_diff")?
                        .into(),
                );
            }
        }
        if line.contains("mode 120000") {
            symlink = true;
        }
        for prefix in [
            "--- ",
            "+++ ",
            "rename from ",
            "rename to ",
            "copy from ",
            "copy to ",
        ] {
            if let Some(path) = line.strip_prefix(prefix) {
                if path != "/dev/null" {
                    if path.starts_with('"') || path.contains('\t') {
                        return Err("invalid_diff");
                    }
                    paths.push(
                        path.strip_prefix("a/")
                            .or_else(|| path.strip_prefix("b/"))
                            .unwrap_or(path)
                            .into(),
                    );
                }
            }
        }
        if symlink && line.starts_with('+') && !line.starts_with("+++") {
            paths.push(line[1..].into());
        }
    }
    if !bytes.is_empty() && paths.is_empty() {
        return Err("invalid_diff");
    }
    Ok(paths)
}
pub fn digests(files: &[crate::session_delivery::File]) -> Value {
    json!(
        files
            .iter()
            .map(|f| json!({"name":f.name,"sha256":canonical::sha256_hex(&f.bytes)}))
            .collect::<Vec<_>>()
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn spec()->Value {
        plugness_ir::schema::normalize_spec("Shield","diff",&json!({"output":{
            "allowed_paths":["src/**"],"pii":{"patterns":[{"id":"forbidden","regex":"BLOCKME"}]}}}),&Value::Null).unwrap().value
    }
    fn hex(bytes:&[u8])->String {bytes.iter().map(|v|format!("{v:02x}")).collect()}
    #[test]
    fn actual_copy_diff_scans_decoded_exports_and_enforces_paths() {
        let root=std::env::temp_dir().join(format!("plugness-shield-copy-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        struct Cleanup(std::path::PathBuf);impl Drop for Cleanup{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
        let _cleanup=Cleanup(root.clone());
        std::fs::write(root.join("src/value.py"),b"return 1\n").unwrap();
        let baseline=crate::workcell_diff::capture(&root,crate::workcell_diff::SNAPSHOT_MAX_BYTES).unwrap();
        std::fs::write(root.join("src/value.py"),b"return 2\n").unwrap();
        let bytes=crate::workcell_diff::copy(&root,&baseline,crate::workcell_diff::DIFF_MAX_BYTES).unwrap();
        let mut file=crate::session_delivery::File{name:"workcell.diff".into(),bytes};
        assert!(inspect_output(&[spec()],&json!({"summary":"fixed"}),std::slice::from_ref(&file),&[]).unwrap().is_empty());
        std::fs::write(root.join("src/value.py"),b"BLOCKME\n").unwrap();
        file.bytes=crate::workcell_diff::copy(&root,&baseline,crate::workcell_diff::DIFF_MAX_BYTES).unwrap();
        let findings=inspect_output(&[spec()],&json!({}),std::slice::from_ref(&file),&[]).unwrap();
        assert!(findings.iter().any(|f|f.rule=="forbidden" && f.location.starts_with("src/value.py:after")));
        std::fs::write(root.join("src/value.py"),b"return 2\n").unwrap();
        std::fs::write(root.join("outside.txt"),b"safe").unwrap();
        file.bytes=crate::workcell_diff::copy(&root,&baseline,crate::workcell_diff::DIFF_MAX_BYTES).unwrap();
        assert!(inspect_output(&[spec()],&json!({}),&[file],&[]).unwrap().iter().any(|f|f.rule=="path_not_allowed" && f.location=="outside.txt"));
    }
    #[test]
    fn copy_export_rejects_corruption_and_scans_removed_secrets() {
        let secret=Secret{name:"synthetic".into(),value:"test-secret-abcdefgh".into()};
        let side=json!({"kind":"file","size":secret.value.len(),"sha256":canonical::sha256_hex(secret.value.as_bytes()),"contentHex":hex(secret.value.as_bytes())});
        let value=json!({"format":"plugness-workcell-diff-v1","mode":"copy","changes":[{"path":"src/old","before":side,"after":null}]});
        let file=crate::session_delivery::File{name:"workcell.diff".into(),bytes:serde_json::to_vec(&value).unwrap()};
        assert!(inspect_output(&[],&json!({}),&[file],&[secret]).unwrap().iter().any(|f|f.rule=="secret" && f.location.contains("before")));
        for (pointer,replacement) in [("/changes/0/path",json!("../escape")),("/changes/0/before/size",json!(1)),
            ("/changes/0/before/sha256",json!("0".repeat(64))),("/changes/0/before/contentHex",json!("GG")),
            ("/changes/0/before/kind",json!("symlink"))] {
            let mut changed=value.clone();*changed.pointer_mut(pointer).unwrap()=replacement;
            assert!(decode_diff(&serde_json::to_vec(&changed).unwrap()).is_err());
        }
        let mut duplicate=value.clone();let row=duplicate["changes"][0].clone();duplicate["changes"].as_array_mut().unwrap().push(row);
        assert!(decode_diff(&serde_json::to_vec(&duplicate).unwrap()).is_err());
    }
    #[test]
    fn worktree_wrapper_decodes_patch_and_untracked_without_ignoring_binary_payloads() {
        let patch=b"diff --git a/src/a b/src/a\n--- a/src/a\n+++ b/src/a\n@@ -1 +1 @@\n-old\n+BLOCKME\n";
        let value=json!({"format":"plugness-workcell-diff-v1","mode":"worktree","base_commit":"a".repeat(40),"head_commit":"b".repeat(40),
            "gitBinaryPatchHex":hex(patch),"untracked":[{"path":"src/new","after":{"kind":"file","size":4,"sha256":canonical::sha256_hex(b"safe"),"contentHex":hex(b"safe")}}]});
        let file=crate::session_delivery::File{name:"workcell.diff".into(),bytes:serde_json::to_vec(&value).unwrap()};
        assert!(inspect_output(&[spec()],&json!({}),&[file],&[]).unwrap().iter().any(|f|f.rule=="forbidden"));
        let mut binary=value;binary["gitBinaryPatchHex"]=json!(hex(b"diff --git a/src/a b/src/a\nGIT binary patch\nliteral 1\nopaque\n"));
        assert!(matches!(decode_diff(&serde_json::to_vec(&binary).unwrap()),Err("unsupported_binary_diff")));
    }
    #[test]
    fn external_scanner_reads_the_new_content_of_a_diff_not_its_encoding() {
        let hex=|text:&str|text.bytes().map(|b|format!("{b:02x}")).collect::<String>();
        let side=|text:&str|json!({"kind":"file","size":text.len(),"sha256":canonical::sha256_hex(text.as_bytes()),"contentHex":hex(text)});
        let value=json!({"format":"plugness-workcell-diff-v1","mode":"copy","changes":[{"path":"src/a.txt","before":side("OLDWORD"),"after":side("LEAKWORD")}]});
        let file=crate::session_delivery::File{name:"workcell.diff".into(),bytes:serde_json::to_vec(&value).unwrap()};
        let texts=external_texts(&file).unwrap();
        assert_eq!(texts,vec![("src/a.txt:after".to_owned(),"LEAKWORD".to_owned()),("workcell.diff:paths".to_owned(),"src/a.txt".to_owned())]);
    }
    #[test]
    fn scanners_secret_encodings_and_luhn() {
        let secrets = [Secret {
            name: "token".into(),
            value: "SENTINEL-1234567890/a".into(),
        }];
        for form in plugness_ir::trail_mask::secret_forms(&secrets[0].value) {
            assert!(
                scan(form.as_bytes(), "file", &secrets, &json!([]))
                    .unwrap()
                    .iter()
                    .any(|f| f.rule == "secret")
            );
        }
        assert!(
            scan(b"4111 1111 1111 1111", "file", &[], &json!([]))
                .unwrap()
                .iter()
                .any(|f| f.rule.ends_with("card"))
        );
        assert!(
            !scan(b"4111 1111 1111 1112", "file", &[], &json!([]))
                .unwrap()
                .iter()
                .any(|f| f.rule.ends_with("card"))
        );
    }
    #[test]
    fn input_audit_failure_and_classifier_error_block() {
        let spec = plugness_ir::schema::normalize_spec(
            "Shield",
            "s",
            &json!({"input":{"classifier":{"flag_threshold":500,"block_threshold":900}}}),
            &Value::Null,
        )
        .unwrap()
        .value;
        let shields = [Shield::compile("s", &spec).unwrap()];
        let mut audits = vec![];
        let result = inspect_input(
            &shields,
            b"hello",
            Source::Tool("read"),
            "r",
            "text/plain",
            &BTreeMap::new(),
            |v| {
                audits.push(v);
                Ok(())
            },
        )
        .unwrap();
        assert!(result.blocked);
        assert!(!result.delivery.contains("hello"));
        assert_eq!(audits[0]["reason"], "classifier_error");
        assert!(
            inspect_input(
                &shields,
                b"hello",
                Source::Tool("read"),
                "r",
                "text/plain",
                &BTreeMap::new(),
                |_| Err("audit_failed")
            )
            .is_err()
        );
    }
    #[test]
    fn diff_paths_covers_both_rename_names_and_empty_allow() {
        let paths =
            diff_paths(b"diff --git a/src/a b/private/a\nrename from src/a\nrename to private/a\n")
                .unwrap();
        assert!(paths.iter().any(|p| !path_allowed(p, &json!(["src/**"]))));
        assert!(!path_allowed("src/a", &json!([])));
        assert!(!path_allowed("../secret", &json!(["**"])));
    }
    #[test]
    fn vt_flt_37_actual_classifier_timeout_blocks_and_persists_trail() {
        let root = std::env::temp_dir().join(format!(
            "plugness-shield-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let domain = "default".parse().unwrap();
        let mut store =
            crate::sqlite_store::Store::open(&root, &domain, Default::default()).unwrap();
        let spec = plugness_ir::schema::normalize_spec(
            "Shield",
            "s",
            &json!({"input":{"classifier":{"flag_threshold":500,"block_threshold":900}}}),
            &Value::Null,
        )
        .unwrap()
        .value;
        let shields = [Shield::compile("s", &spec).unwrap()];
        for timeout in [false, true] {
            let answer = crate::extension_runtime::callback(
                "classifier",
                json!({}),
                std::time::Duration::from_millis(10),
                move |_| {
                    if timeout {
                        std::thread::sleep(std::time::Duration::from_millis(30));
                        json!({"scores":{"injection":0}})
                    } else {
                        json!({"error":"failed"})
                    }
                },
            );
            assert!(answer.is_err());
            let mut classifiers = BTreeMap::new();
            classifiers.insert("s".into(), ClassifierResult::Error);
            let result = inspect_input(
                &shields,
                b"do not deliver",
                Source::Tool("read"),
                "r",
                "text/plain",
                &classifiers,
                |payload| {
                    store
                        .append_event_with_secrets(
                            &domain,
                            plugness_ir::trail_record::Event {
                                kind: "shield".into(),
                                time: 1,
                                session: None,
                                task: None,
                                attempt: None,
                                actor: "plugness".into(),
                                live_revision: 0,
                                payload,
                            },
                            &[],
                            crate::trail_store::PayloadStorage::Full,
                        )
                        .map_err(|_| "audit_failed")?;
                    Ok(())
                },
            )
            .unwrap();
            assert!(result.blocked);
            assert!(!result.delivery.contains("do not deliver"));
        }
        let count:i64=store.connection.query_row("SELECT count(*) FROM trail WHERE type='shield' AND json_extract(payload,'$.result')='block'",[],|r|r.get(0)).unwrap();
        assert_eq!(count, 2);
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }
}
