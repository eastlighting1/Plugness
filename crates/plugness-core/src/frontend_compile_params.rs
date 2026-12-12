//! Closed IF-FEP-19 compile options. Frontends own override value parsing,
//! target resolution, forbidden target checks and five-layer merge semantics.
use serde_json::{Map, Value, json};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selector {
    domain: Option<String>,
    blueprint: Option<String>,
}
impl Selector {
    pub fn domain(&self) -> Option<&str> {
        self.domain.as_deref()
    }
    pub fn blueprint(&self) -> Option<&str> {
        self.blueprint.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetArgument {
    original: String,
    key: String,
    value: String,
}
impl SetArgument {
    pub fn original(&self) -> &str {
        &self.original
    }
    pub fn key(&self) -> &str {
        &self.key
    }
    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn parse(source: &str) -> Result<Self, &'static str> {
        // An equals sign inside an IR-17 selector is part of that key. The
        // first equals outside selectors separates the uninterpreted value.
        let mut in_selector = false;
        let mut quoted = false;
        let mut escaped = false;
        let mut separator = None;
        for (index, ch) in source.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if in_selector && ch == '"' {
                quoted = !quoted;
                continue;
            }
            if quoted {
                continue;
            }
            match ch {
                '[' => in_selector = true,
                ']' if in_selector => in_selector = false,
                ']' => return Err("invalid set key path"),
                '=' if !in_selector => {
                    separator = Some(index);
                    break;
                }
                _ => (),
            }
        }
        let separator = separator.ok_or("set argument requires key=value")?;
        let key = &source[..separator];
        let value = &source[separator + 1..];
        let key_path = match key.split_once(':') {
            Some((target, path))
                if target
                    .find('/')
                    .is_some_and(|slash| slash < target.find('.').unwrap_or(target.len()))
                    && !target.chars().any(|ch| matches!(ch, '[' | ']' | '\\')) =>
            {
                let (kind, name) = target
                    .split_once('/')
                    .ok_or("invalid set resource prefix")?;
                if !plugness_ir::document::KINDS.contains(&kind)
                    || name.parse::<plugness_types::Name>().is_err()
                {
                    return Err("invalid set resource prefix");
                }
                path
            }
            _ => key,
        };
        plugness_ir::key_path::parse(key_path).map_err(|_| "invalid set key path")?;
        Ok(Self {
            original: source.into(),
            key: key.into(),
            value: value.into(),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    selector: Selector,
    set: Vec<SetArgument>,
}

fn closed<'a>(value: &'a Value, allowed: &[&str]) -> Result<&'a Map<String, Value>, &'static str> {
    let object = value
        .as_object()
        .ok_or("compile option must be an object")?;
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err("unknown compile option field");
    }
    Ok(object)
}
fn selected(value: Option<&Value>) -> Result<Option<String>, &'static str> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        _ => Err("selector must be a string or null"),
    }
}

impl Options {
    pub fn selector(&self) -> &Selector {
        &self.selector
    }
    pub fn set(&self) -> &[SetArgument] {
        &self.set
    }

    pub fn parse(value: &Value) -> Result<Self, &'static str> {
        let object = closed(value, &["selector", "args"])?;
        let selector = match object.get("selector") {
            None => Selector::default(),
            Some(value) => {
                let object = closed(value, &["domain", "blueprint"])?;
                Selector {
                    domain: selected(object.get("domain"))?,
                    blueprint: selected(object.get("blueprint"))?,
                }
            }
        };
        let mut set = Vec::new();
        if let Some(value) = object.get("args") {
            let object = closed(value, &["set"])?;
            if let Some(value) = object.get("set") {
                for argument in value.as_array().ok_or("args.set must be an array")? {
                    set.push(SetArgument::parse(
                        argument.as_str().ok_or("set argument must be a string")?,
                    )?);
                }
            }
        }
        Ok(Self { selector, set })
    }

    /// Root is supplied by the core after canonicalization. This function
    /// validates transport shape without resolving paths or reading files.
    pub fn params(&self, root: &Path) -> Result<Value, &'static str> {
        if !root.is_absolute() {
            return Err("compile root must be absolute");
        }
        let root = root.to_str().ok_or("compile root must be UTF-8")?;
        Ok(
            json!({"root":root,"selector":{"domain":self.selector.domain,"blueprint":self.selector.blueprint},"args":{"set":self.set.iter().map(SetArgument::original).collect::<Vec<_>>()}}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> &'static Path {
        Path::new(if cfg!(windows) {
            "C:\\work\\한글"
        } else {
            "/work/한글"
        })
    }
    #[test]
    fn compile_defaults_and_core_owned_root_are_explicit() {
        for value in [
            json!({}),
            json!({"selector":{},"args":{}}),
            json!({"selector":{"domain":null,"blueprint":null},"args":{"set":[]}}),
        ] {
            let parsed = Options::parse(&value).unwrap();
            assert_eq!(parsed, Options::default());
            assert_eq!(
                parsed.params(root()).unwrap(),
                json!({"root":root().to_str().unwrap(),"selector":{"domain":null,"blueprint":null},"args":{"set":[]}})
            );
        }
        assert!(Options::parse(&json!({"root":"/attacker"})).is_err());
        assert!(Options::default().params(Path::new("relative")).is_err());
    }
    #[test]
    fn compile_rejects_unknown_fields_and_wrong_nested_types() {
        for value in [
            Value::Null,
            json!([]),
            json!({"selector":null}),
            json!({"selector":[]}),
            json!({"selector":{"domain":1}}),
            json!({"selector":{"blueprint":false}}),
            json!({"selector":{"unexpected":null}}),
            json!({"args":null}),
            json!({"args":{"other":[]}}),
            json!({"args":{"set":null}}),
            json!({"args":{"set":"x=y"}}),
            json!({"args":{"set":[1]}}),
        ] {
            assert!(Options::parse(&value).is_err(), "{value}");
        }
    }
    #[test]
    fn overrides_preserve_order_duplicates_values_and_unicode() {
        let arguments = [
            "spec.class=deep",
            "spec.class=fast",
            "spec.instructions=값=更多=abc",
            "spec.description=",
            "Blueprint/coder:spec.tools.$append=[Read]",
            "spec.options[\"a=b c\"]=unparsed: {x}",
            "spec.options.한글=🚀",
            "spec.options[a[b]=value",
            "spec.options.a/b:c=value",
        ];
        let parsed = Options::parse(
            &json!({"selector":{"domain":"구역","blueprint":"worker"},"args":{"set":arguments}}),
        )
        .unwrap();
        assert_eq!(parsed.selector().domain(), Some("구역"));
        assert_eq!(parsed.selector().blueprint(), Some("worker"));
        assert_eq!(parsed.set()[2].value(), "값=更多=abc");
        assert_eq!(parsed.set()[5].key(), "spec.options[\"a=b c\"]");
        assert_eq!(
            parsed.params(root()).unwrap()["args"]["set"],
            json!(arguments)
        );
        for argument in [
            "",
            "missing-value-separator",
            "=x",
            "spec..class=x",
            "spec.foo[=x",
            "spec.foo]=x",
            "Bogus/name:spec.class=x",
            "Blueprint/../escape:spec.class=x",
            "Blueprint/bad.name:spec.class=x",
        ] {
            assert!(SetArgument::parse(argument).is_err(), "{argument}");
        }
    }
}
