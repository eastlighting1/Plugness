//! IR document loading and structural checks (Annex B section 1).
//! This does not certify resource specs, semantic checks, limits, or origins.
use crate::canonical::MAX_SAFE_INTEGER;
use plugness_types::{IR_VERSION, Name, ProjectPath, Sha256};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::{collections::BTreeSet, fmt};

pub const MAX_IR_BYTES: usize = plugness_types::parameters::defaults::IR_MAX_BYTES;
pub const MAX_RESOURCES: usize = plugness_types::parameters::defaults::IR_MAX_RESOURCES;
pub const KINDS: &[&str] = &[
    "Project",
    "Blueprint",
    "Policy",
    "Shield",
    "Brief",
    "Check",
    "Connector",
    "Egress",
    "Routes",
    "Budget",
    "Operations",
    "Knowledge",
    "Cache",
    "Watch",
    "Extension",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuralError {
    pub code: &'static str,
    pub path: String,
}

/// Detailed parser evidence contains only classifications and measurements,
/// never input excerpts, duplicate member names or serde error prose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseFailure {
    pub error: StructuralError,
    pub reason: ParseReason,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseReason {
    ByteLimit {
        actual: usize,
        limit: usize,
    },
    /// First observed depth above the limit, not the unscanned document maximum.
    DepthLimit {
        actual: usize,
        limit: usize,
        byte_offset: usize,
    },
    Json {
        kind: JsonFailureKind,
        line: usize,
        column: usize,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonFailureKind {
    Syntax,
    UnexpectedEnd,
    DuplicateMember,
    InvalidData,
    InputFailure,
}

#[derive(Debug, Clone)]
pub struct DefaultedResource {
    pub kind: String,
    pub name: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct NormalizedDocument {
    pub value: Value,
    /// Pending origin-sidecar entries, keyed by stable resource identity.
    pub defaults: Vec<DefaultedResource>,
}

/// Supply the direct-IR file's project-relative source without filesystem I/O.
/// Existing origin maps are preserved; only resources with no map get a root.
pub fn normalize_direct_ir(
    value: &Value,
    source: &ProjectPath,
) -> Result<NormalizedDocument, Vec<StructuralError>> {
    if value["frontend"]["name"] != "ir" {
        return Err(vec![error("PLG-3002", "frontend.name")]);
    }
    let mut input = value.clone();
    if let Some(resources) = input.get_mut("resources").and_then(Value::as_array_mut) {
        for resource in resources {
            if let Some(resource) = resource.as_object_mut() {
                if !resource.contains_key("origin") {
                    resource.insert(
                        "origin".into(),
                        serde_json::json!({"spec":{"layer":"project","source":source.as_str()}}),
                    );
                }
            }
        }
    }
    let mut errors = schema_errors(&input);
    if let Some(resources) = input["resources"].as_array() {
        for (index, resource) in resources.iter().enumerate() {
            let Some(kind) = resource["kind"].as_str() else {
                continue;
            };
            if let Some(schema) = crate::schema::resource_schema(kind) {
                if let Ok(leaves) = schema.leaf_paths(&resource["spec"]) {
                    for path in crate::origin::uncovered_paths(&leaves, &resource["origin"]) {
                        errors.push(error("PLG-3112", format!("resources[{index}].{path}")));
                    }
                }
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    normalize(&input)
}

/// Normalize resource specs and ordering after field validation. This does not
/// create a snapshot or imply semantic/origin validation has succeeded.
pub fn normalize(value: &Value) -> Result<NormalizedDocument, Vec<StructuralError>> {
    let errors = schema_errors(value);
    if !errors.is_empty() {
        return Err(errors);
    }
    let resources = value["resources"].as_array().expect("validated array");
    let project = resources
        .iter()
        .find(|r| r["kind"] == "Project")
        .expect("validated Project");
    let convert = |index: usize, errors: Vec<crate::schema::SchemaError>| {
        errors
            .into_iter()
            .map(|e| error(e.code, format!("resources[{index}].{}", e.key_path)))
            .collect::<Vec<_>>()
    };
    let run = |index: usize, resource: &Value, context: &Value| {
        crate::schema::normalize_spec(
            resource["kind"].as_str().unwrap(),
            resource["name"].as_str().unwrap(),
            &resource["spec"],
            context,
        )
        .map_err(|e| match e {
            crate::schema::NormalizeError::Invalid(errors) => convert(index, errors),
            crate::schema::NormalizeError::Unsupported(_) => {
                vec![error("PLG-3103", format!("resources[{index}].kind"))]
            }
        })
    };
    let project_index = resources
        .iter()
        .position(|r| r["kind"] == "Project")
        .unwrap();
    let project_spec = run(project_index, project, &Value::Null)?;
    let mut output = value.clone();
    let mut defaults = Vec::new();
    let mut errors = Vec::new();
    for (index, resource) in output["resources"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        let normalized = if index == project_index {
            Ok(project_spec.clone())
        } else {
            run(index, resource, &project_spec.value)
        };
        match normalized {
            Ok(normalized) => {
                if let Some(origins) = resource.get("origin").and_then(Value::as_object) {
                    let schema =
                        crate::schema::resource_schema(resource["kind"].as_str().unwrap()).unwrap();
                    let mut remapped = Map::new();
                    for (path, record) in origins {
                        match schema.normalize_origin_path(&resource["spec"], path) {
                            Ok(new_path) => {
                                if remapped.insert(new_path, record.clone()).is_some() {
                                    errors.push(error(
                                        "PLG-3112",
                                        format!("resources[{index}].origin"),
                                    ));
                                }
                            }
                            Err(_) => {
                                errors.push(error("PLG-3112", format!("resources[{index}].origin")))
                            }
                        }
                    }
                    resource["origin"] = Value::Object(remapped);
                }
                if !normalized.default_paths.is_empty() {
                    let origin = resource
                        .as_object_mut()
                        .unwrap()
                        .entry("origin")
                        .or_insert_with(|| serde_json::json!({}))
                        .as_object_mut()
                        .expect("validated origin object");
                    for path in &normalized.default_paths {
                        origin.insert(
                            path.clone(),
                            serde_json::json!({"layer":"default","source":"plugness:default"}),
                        );
                    }
                }
                defaults.push(DefaultedResource {
                    kind: resource["kind"].as_str().unwrap().into(),
                    name: resource["name"].as_str().unwrap().into(),
                    paths: normalized.default_paths,
                });
                resource["spec"] = normalized.value;
            }
            Err(issues) => errors.extend(issues),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    output["resources"].as_array_mut().unwrap().sort_by(|a, b| {
        a["kind"]
            .as_str()
            .unwrap()
            .encode_utf16()
            .cmp(b["kind"].as_str().unwrap().encode_utf16())
            .then_with(|| {
                a["name"]
                    .as_str()
                    .unwrap()
                    .encode_utf16()
                    .cmp(b["name"].as_str().unwrap().encode_utf16())
            })
    });
    defaults.sort_by(|a, b| (&a.kind, &a.name).cmp(&(&b.kind, &b.name)));
    Ok(NormalizedDocument {
        value: output,
        defaults,
    })
}

/// Structural and resource-field validation. Reference resolution, capabilities,
/// origin completeness and semantic checks are separate required stages.
pub fn schema_errors(value: &Value) -> Vec<StructuralError> {
    let mut errors = structural_errors(value);
    if let Some(resources) = value.get("resources").and_then(Value::as_array) {
        for (index, resource) in resources.iter().enumerate() {
            if let Some(origins) = resource.get("origin").and_then(Value::as_object) {
                let frontend = value["frontend"]["name"].as_str().unwrap_or("ir");
                for (key, record) in origins {
                    let path = format!(
                        "resources[{index}].origin[{}]",
                        serde_json::to_string(key).expect("string")
                    );
                    let valid_path = crate::key_path::parse(key).is_ok_and(|segments| matches!(segments.first(), Some(crate::key_path::Segment::Key(root)) if root == "spec"));
                    if !valid_path {
                        errors.push(error("PLG-3112", &path));
                    }
                    for member in crate::origin::invalid_members(record, frontend) {
                        errors.push(error(
                            "PLG-3112",
                            if member.is_empty() {
                                path.clone()
                            } else {
                                format!("{path}.{member}")
                            },
                        ));
                    }
                }
            }
            let (Some(kind), Some(name), Some(spec)) = (
                resource.get("kind").and_then(Value::as_str),
                resource.get("name").and_then(Value::as_str),
                resource.get("spec"),
            ) else {
                continue;
            };
            if let Ok(field_errors) = crate::schema::validate_spec(kind, name, spec) {
                for field_error in field_errors {
                    let issue = error(
                        field_error.code,
                        format!("resources[{index}].{}", field_error.key_path),
                    );
                    if !errors.contains(&issue) {
                        errors.push(issue);
                    }
                }
            }
            // Unknown kinds already have a structural PLG-3103 diagnostic.
            if let Some(schema) = crate::schema::resource_schema(kind) {
                if let Ok(leaves) = schema.leaf_paths(spec) {
                    for path in crate::origin::nonexistent_paths(&leaves, &resource["origin"]) {
                        errors.push(error(
                            "PLG-3112",
                            format!(
                                "resources[{index}].origin[{}]",
                                serde_json::to_string(&path).expect("string")
                            ),
                        ));
                    }
                }
            }
            if value["frontend"]["name"] != "ir" {
                if let Some(schema) = crate::schema::resource_schema(kind) {
                    if let Ok(leaves) = schema.leaf_paths(spec) {
                        for path in crate::origin::uncovered_paths(&leaves, &resource["origin"]) {
                            errors.push(error("PLG-3112", format!("resources[{index}].{path}")));
                        }
                    }
                }
            }
        }
    }
    errors
}
fn error(code: &'static str, path: impl Into<String>) -> StructuralError {
    StructuralError {
        code,
        path: path.into(),
    }
}

// The standard Value deserializer overwrites duplicate object keys. Reject them
// before a duplicate can erase a policy, limit, or other authority-bearing value.
struct UniqueValue(Value);
const DUPLICATE_MEMBER_ERROR: &str = "duplicate JSON member";
impl<'de> Deserialize<'de> for UniqueValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct UniqueVisitor;
        impl<'de> Visitor<'de> for UniqueVisitor {
            type Value = UniqueValue;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("JSON without duplicate object keys")
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Null))
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(UniqueValue(v.into()))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(UniqueValue(v.into()))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(UniqueValue(v.into()))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                serde_json::Number::from_f64(v)
                    .map(|n| UniqueValue(Value::Number(n)))
                    .ok_or_else(|| E::custom("nonfinite JSON number"))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(UniqueValue(v.into()))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(UniqueValue(v.into()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(UniqueValue(value)) = seq.next_element()? {
                    values.push(value);
                }
                Ok(UniqueValue(Value::Array(values)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut values = Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if values.contains_key(&key) {
                        return Err(de::Error::custom(DUPLICATE_MEMBER_ERROR));
                    }
                    let UniqueValue(value) = map.next_value()?;
                    values.insert(key, value);
                }
                Ok(UniqueValue(Value::Object(values)))
            }
        }
        deserializer.deserialize_any(UniqueVisitor)
    }
}

/// Parse untrusted bytes with hard byte/depth limits. Returned values are NOT
/// validated configurations and must not be used to authorize execution.
pub fn parse(bytes: &[u8]) -> Result<Value, StructuralError> {
    parse_detailed(bytes).map_err(|failure| failure.error)
}

/// Same limits and duplicate rejection as parse, retaining safe evidence for
/// diagnostics. The compatibility parse API deliberately drops only detail.
pub fn parse_detailed(bytes: &[u8]) -> Result<Value, ParseFailure> {
    if bytes.len() > MAX_IR_BYTES {
        return Err(ParseFailure {
            error: error("PLG-3003", "$"),
            reason: ParseReason::ByteLimit {
                actual: bytes.len(),
                limit: MAX_IR_BYTES,
            },
        });
    }
    // Scan container depth before allocating the tree. Braces in strings do not count.
    let (mut in_string, mut escaped, mut depth) = (false, false, 0_usize);
    for (byte_offset, &byte) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
        } else {
            match byte {
                b'"' => in_string = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > plugness_types::parameters::defaults::IR_MAX_DEPTH {
                        return Err(ParseFailure {
                            error: error("PLG-3003", "$"),
                            reason: ParseReason::DepthLimit {
                                actual: depth,
                                limit: plugness_types::parameters::defaults::IR_MAX_DEPTH,
                                byte_offset,
                            },
                        });
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => (),
            }
        }
    }
    // serde rejects unpaired UTF-16 escapes before a Value can reach the
    // canonical string validator. Preserve IR-24's PLG-8001 classification;
    // ordinary malformed JSON/hex escapes still belong to PLG-3002.
    if let Some(offset) = invalid_unicode_escape(bytes) {
        let line=bytes[..offset].iter().filter(|b|**b==b'\n').count()+1;
        let column=offset-bytes[..offset].iter().rposition(|b|*b==b'\n').map(|n|n+1).unwrap_or(0)+1;
        return Err(ParseFailure { error:error("PLG-8001","$"),reason:ParseReason::Json {kind:JsonFailureKind::InvalidData,line,column} });
    }
    parse_unique_json(bytes).map_err(|failure| {
        use serde_json::error::Category;
        let kind = match failure.classify() {
            Category::Data if failure.to_string().starts_with(DUPLICATE_MEMBER_ERROR) => {
                JsonFailureKind::DuplicateMember
            }
            Category::Data => JsonFailureKind::InvalidData,
            Category::Syntax => JsonFailureKind::Syntax,
            Category::Eof => JsonFailureKind::UnexpectedEnd,
            Category::Io => JsonFailureKind::InputFailure,
        };
        ParseFailure {
            error: error("PLG-3002", "$"),
            reason: ParseReason::Json {
                kind,
                line: failure.line(),
                column: failure.column(),
            },
        }
    })
}

fn invalid_unicode_escape(bytes: &[u8]) -> Option<usize> {
    fn unit(bytes: &[u8], at: usize) -> Option<u16> {
        let text=bytes.get(at..at.checked_add(4)?)?;
        text.iter().try_fold(0u16,|n,b|Some(n*16+char::from(*b).to_digit(16)? as u16))
    }
    let (mut i,mut quoted)=(0,false);
    while i<bytes.len() {
        if bytes[i]==b'"' {quoted=!quoted;i+=1;continue;}
        if quoted&&bytes[i]==b'\\' {
            if bytes.get(i+1)==Some(&b'u') {
                if let Some(first)=unit(bytes,i+2) {
                    if (0xdc00..=0xdfff).contains(&first) {return Some(i);}
                    if (0xd800..=0xdbff).contains(&first) {
                        if bytes.get(i+6..i+8)!=Some(&b"\\u"[..]) || !unit(bytes,i+8).is_some_and(|n|(0xdc00..=0xdfff).contains(&n)) {return Some(i);}
                        i+=12;continue;
                    }
                    i+=6;continue;
                }
            }
            i+=2;continue;
        }
        i+=1;
    }
    None
}

/// Generic JSON decoding with duplicate-member rejection at every depth.
/// Callers must bound bytes before calling; serde's default recursion limit
/// remains enabled. This is not IR validation (use parse for IR limits).
pub fn parse_unique_json(bytes: &[u8]) -> Result<Value, serde_json::Error> {
    serde_json::from_slice::<UniqueValue>(bytes).map(|value| value.0)
}

/// Collect document/envelope errors; per-kind spec and origin checks follow in
/// the schema stage. Empty output here does not mean the IR is valid.
pub fn structural_errors(value: &Value) -> Vec<StructuralError> {
    let mut errors = Vec::new();
    inspect_values(value, "$", 0, &mut errors);
    let Some(doc) = value.as_object() else {
        errors.push(error("PLG-3002", "$"));
        return errors;
    };
    exact_keys(
        doc,
        &["irVersion", "frontend", "inputs", "resources"],
        &[],
        "$",
        "PLG-3002",
        &mut errors,
    );
    if doc.get("irVersion").and_then(Value::as_str) != Some(IR_VERSION) {
        errors.push(error("PLG-3001", "irVersion"));
    }
    let mut direct_ir = false;
    if let Some(frontend) = doc.get("frontend").and_then(Value::as_object) {
        exact_keys(
            frontend,
            &["name", "version", "binarySha256"],
            &[],
            "frontend",
            "PLG-3101",
            &mut errors,
        );
        let name = frontend.get("name").and_then(Value::as_str).unwrap_or("");
        direct_ir = name == "ir";
        if name.len() > 32
            || !name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
            || name.parse::<Name>().is_err()
        {
            errors.push(error("PLG-3107", "frontend.name"));
        }
        if !frontend
            .get("version")
            .and_then(Value::as_str)
            .is_some_and(valid_version)
        {
            errors.push(error("PLG-3107", "frontend.version"));
        }
        if !valid_hash(frontend.get("binarySha256")) {
            errors.push(error("PLG-3107", "frontend.binarySha256"));
        }
    } else {
        errors.push(error("PLG-3106", "frontend"));
    }
    if let Some(inputs) = doc.get("inputs").and_then(Value::as_array) {
        if inputs.len() > plugness_types::parameters::defaults::IR_MAX_INPUTS {
            errors.push(error("PLG-3003", "inputs"));
        }
        if inputs.is_empty() && !direct_ir {
            errors.push(error("PLG-3107", "inputs"));
        }
        let mut seen = BTreeSet::new();
        let mut previous: Option<&str> = None;
        for (index, input) in inputs.iter().enumerate() {
            let path = format!("inputs[{index}]");
            let Some(input) = input.as_object() else {
                errors.push(error("PLG-3106", path));
                continue;
            };
            exact_keys(
                input,
                &["path", "sha256"],
                &[],
                &path,
                "PLG-3101",
                &mut errors,
            );
            if let Some(name) = input.get("path").and_then(Value::as_str) {
                if !valid_input_path(name) {
                    errors.push(error("PLG-3107", format!("{path}.path")));
                }
                if !seen.insert(name) {
                    errors.push(error("PLG-3110", format!("{path}.path")));
                }
                if previous.is_some_and(|prev| prev.encode_utf16().cmp(name.encode_utf16()).is_gt())
                {
                    errors.push(error("PLG-3107", format!("{path}.path")));
                }
                previous = Some(name);
            } else {
                errors.push(error("PLG-3106", format!("{path}.path")));
            }
            if !valid_hash(input.get("sha256")) {
                errors.push(error("PLG-3107", format!("{path}.sha256")));
            }
        }
    } else {
        errors.push(error("PLG-3106", "inputs"));
    }
    if let Some(resources) = doc.get("resources").and_then(Value::as_array) {
        if resources.len() > MAX_RESOURCES {
            errors.push(error("PLG-3003", "resources"));
        }
        let (mut projects, mut identities) = (0, BTreeSet::new());
        for (index, resource) in resources.iter().enumerate() {
            let path = format!("resources[{index}]");
            let Some(resource) = resource.as_object() else {
                errors.push(error("PLG-3106", path));
                continue;
            };
            exact_keys(
                resource,
                &["kind", "name", "spec"],
                &["origin"],
                &path,
                "PLG-3101",
                &mut errors,
            );
            let kind = resource.get("kind").and_then(Value::as_str).unwrap_or("");
            let name = resource.get("name").and_then(Value::as_str).unwrap_or("");
            if kind == "Project" {
                projects += 1;
            }
            if !KINDS.contains(&kind) {
                errors.push(error("PLG-3103", format!("{path}.kind")));
            }
            if name.parse::<Name>().is_err() {
                errors.push(error("PLG-3108", format!("{path}.name")));
            }
            if !identities.insert((kind, name)) {
                errors.push(error("PLG-3109", path.clone()));
            }
            if !resource.get("spec").is_some_and(Value::is_object) {
                errors.push(error("PLG-3106", format!("{path}.spec")));
            }
            if resource
                .get("origin")
                .is_some_and(|origin| !origin.is_object())
            {
                errors.push(error("PLG-3106", format!("{path}.origin")));
            }
            if !direct_ir && !resource.contains_key("origin") {
                errors.push(error("PLG-3112", format!("{path}.spec")));
            }
        }
        if projects != 1 {
            errors.push(error("PLG-3113", "resources"));
        }
    } else {
        errors.push(error("PLG-3106", "resources"));
    }
    errors
}

fn exact_keys(
    object: &Map<String, Value>,
    required: &[&str],
    optional: &[&str],
    path: &str,
    code: &'static str,
    errors: &mut Vec<StructuralError>,
) {
    for key in required {
        if !object.contains_key(*key) {
            errors.push(error(code, format!("{path}.{key}")));
        }
    }
    for key in object.keys() {
        if !required.contains(&key.as_str()) && !optional.contains(&key.as_str()) {
            errors.push(error(code, format!("{path}.{key}")));
        }
    }
}
fn valid_hash(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|v| v.parse::<Sha256>().is_ok())
}
fn valid_input_path(value: &str) -> bool {
    if let Some(pack) = value.strip_prefix("plugness:pack/") {
        return pack.split_once('@').is_some_and(|(name, version)| {
            name.parse::<Name>().is_ok()
                && !version.is_empty()
                && version.bytes().all(|c| c.is_ascii_digit())
                && version.bytes().any(|c| c != b'0')
        });
    }
    value.parse::<ProjectPath>().is_ok()
}
fn valid_version(value: &str) -> bool {
    let split = value.find(['-', '+']).unwrap_or(value.len());
    let (version, suffix) = value.split_at(split);
    let parts: Vec<_> = version.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
        && (suffix.is_empty()
            || (suffix.len() > 1
                && suffix[1..]
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')))
}
fn inspect_values(value: &Value, path: &str, depth: usize, errors: &mut Vec<StructuralError>) {
    if depth >= plugness_types::parameters::defaults::IR_MAX_DEPTH
        && (value.is_object() || value.is_array())
    {
        errors.push(error("PLG-3003", path));
        return;
    }
    match value {
        Value::Null => errors.push(error("PLG-3005", path)),
        Value::Number(number) => {
            if !number
                .as_i64()
                .is_some_and(|n| (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&n))
            {
                errors.push(error("PLG-3004", path));
            }
        }
        Value::String(text) => {
            if text.contains('\0') {
                errors.push(error("PLG-8001", path));
            }
        }
        Value::Array(values) => {
            for (i, value) in values.iter().enumerate() {
                inspect_values(value, &format!("{path}[{i}]"), depth + 1, errors);
            }
        }
        Value::Object(values) => {
            for (key, value) in values {
                if key.contains('\0') {
                    errors.push(error("PLG-8001", path));
                }
                inspect_values(value, &format!("{path}.{key}"), depth + 1, errors);
            }
        }
        _ => (),
    }
}

#[cfg(test)]
mod parse_evidence_tests {
    use super::*;

    #[test]
    fn measured_limits_preserve_boundary_and_first_observed_depth() {
        let mut exact = vec![b' '; MAX_IR_BYTES];
        exact[0] = b'0';
        assert_eq!(parse_detailed(&exact).unwrap(), Value::from(0));
        exact.push(b' ');
        let failure = parse_detailed(&exact).unwrap_err();
        assert_eq!(
            failure.reason,
            ParseReason::ByteLimit {
                actual: MAX_IR_BYTES + 1,
                limit: MAX_IR_BYTES,
            }
        );
        assert_eq!(parse(&exact).unwrap_err(), failure.error);

        let limit = plugness_types::parameters::defaults::IR_MAX_DEPTH;
        let literal = serde_json::to_string(&format!("\\\"{}", "[".repeat(100))).unwrap();
        let exact = format!("{}{literal}{}", "[".repeat(limit), "]".repeat(limit));
        assert!(parse_detailed(exact.as_bytes()).is_ok());
        let over = format!("\n{}0{}", "[".repeat(limit + 2), "]".repeat(limit + 2));
        let failure = parse_detailed(over.as_bytes()).unwrap_err();
        assert_eq!(
            failure.reason,
            ParseReason::DepthLimit {
                actual: limit + 1,
                limit,
                byte_offset: limit + 1,
            }
        );
    }

    #[test]
    fn json_causes_keep_positions_without_copying_input() {
        for (bytes, expected) in [
            (b"{\n".as_slice(), JsonFailureKind::UnexpectedEnd),
            (
                b"{\n\"secret-payload\":?}".as_slice(),
                JsonFailureKind::Syntax,
            ),
            (
                b"{\n\"secret-payload\":1,\"secret-payload\":2}".as_slice(),
                JsonFailureKind::DuplicateMember,
            ),
        ] {
            let failure = parse_detailed(bytes).unwrap_err();
            let ParseReason::Json { kind, line, column } = failure.reason else {
                panic!("JSON cause expected");
            };
            assert_eq!(kind, expected);
            assert!(line > 0);
            if expected != JsonFailureKind::UnexpectedEnd {
                assert!(column > 0);
            }
            assert!(!format!("{failure:?}").contains("secret-payload"));
            assert_eq!(parse(bytes).unwrap_err(), failure.error);
        }
    }
}
