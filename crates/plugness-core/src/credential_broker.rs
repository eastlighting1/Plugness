//! Per-call credentials. Values are never formatted and are zeroed on drop.
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
};
use zeroize::Zeroizing;
pub trait SecretStore: Send {
    fn get(&mut self, name: &str) -> Result<Zeroizing<String>, &'static str>;
    fn list(&self) -> Result<Vec<String>, &'static str>;
}
pub struct EnvStore {
    names: BTreeSet<String>,
}
impl EnvStore {
    pub fn new(names: impl IntoIterator<Item = String>) -> Result<Self, &'static str> {
        let names: BTreeSet<_> = names.into_iter().collect();
        if names
            .iter()
            .any(|n| n.parse::<plugness_types::Name>().is_err())
        {
            return Err("invalid_secret_name");
        }
        Ok(Self { names })
    }
}
impl SecretStore for EnvStore {
    fn get(&mut self, name: &str) -> Result<Zeroizing<String>, &'static str> {
        if !self.names.contains(name) {
            return Err("secret_unavailable");
        }
        let value = std::env::var(name.to_ascii_uppercase().replace('-', "_"))
            .map_err(|_| "secret_unavailable")?;
        if value.is_empty() || value.len() > 65536 {
            return Err("secret_unavailable");
        }
        Ok(Zeroizing::new(value))
    }
    fn list(&self) -> Result<Vec<String>, &'static str> {
        Ok(self.names.iter().cloned().collect())
    }
}
pub struct FileStore {
    directory: plugness_platform::PrivateDirectory,
    names: BTreeSet<String>,
}
impl FileStore {
    pub fn open(
        directory: &Path,
        forbidden: &[&Path],
        names: impl IntoIterator<Item = String>,
    ) -> Result<Self, &'static str> {
        let path = directory.canonicalize().map_err(|_| "secret_unavailable")?;
        for root in forbidden {
            let root = root.canonicalize().map_err(|_| "unsafe_secret_path")?;
            if path.starts_with(root) {
                return Err("unsafe_secret_path");
            }
        }
        let names = EnvStore::new(names)?.names;
        let path = crate::agent_auth::native_path(&path);
        Ok(Self {
            directory: plugness_platform::PrivateDirectory::open(path)
                .map_err(|_| "unsafe_secret_path")?,
            names,
        })
    }
}
impl SecretStore for FileStore {
    fn get(&mut self, name: &str) -> Result<Zeroizing<String>, &'static str> {
        if !self.names.contains(name) {
            return Err("secret_unavailable");
        }
        let file = self
            .directory
            .open_file(name)
            .map_err(|_| "secret_unavailable")?;
        plugness_platform::verify_private_file(&file).map_err(|_| "secret_unavailable")?;
        let mut value = Zeroizing::new(String::new());
        file.take(65537)
            .read_to_string(&mut value)
            .map_err(|_| "secret_unavailable")?;
        if value.is_empty() || value.len() > 65536 {
            return Err("secret_unavailable");
        }
        Ok(value)
    }
    fn list(&self) -> Result<Vec<String>, &'static str> {
        Ok(self.names.iter().cloned().collect())
    }
}
pub struct Broker {
    backend: Box<dyn SecretStore>,
    mapping: BTreeMap<String, Vec<String>>,
}
pub struct Credentials {
    values: BTreeMap<String, Zeroizing<String>>,
}
impl Broker {
    pub fn inventory(&mut self) -> Result<Credentials, &'static str> {
        let names: BTreeSet<_> = self.mapping.values().flatten().cloned().collect();
        let mut values = BTreeMap::new();
        for name in names {
            values.insert(
                name.clone(),
                self.backend.get(&name).map_err(|_| "secret_unavailable")?,
            );
        }
        Ok(Credentials { values })
    }
    pub fn new(backend: Box<dyn SecretStore>, mapping: &Value) -> Result<Self, &'static str> {
        let mut grants = BTreeMap::new();
        for (connector, refs) in mapping.as_object().ok_or("invalid_secret_mapping")? {
            if connector.parse::<plugness_types::Name>().is_err() {
                return Err("invalid_secret_mapping");
            }
            let mut names = Vec::new();
            for reference in refs.as_array().ok_or("invalid_secret_mapping")? {
                let name = reference
                    .as_str()
                    .and_then(|s| s.strip_prefix("secret://"))
                    .ok_or("invalid_secret_mapping")?;
                if name.parse::<plugness_types::Name>().is_err() || names.iter().any(|n| n == name)
                {
                    return Err("invalid_secret_mapping");
                }
                names.push(name.to_owned());
            }
            grants.insert(connector.clone(), names);
        }
        Ok(Self {
            backend,
            mapping: grants,
        })
    }
    pub fn resolve(
        &mut self,
        connector: &str,
        mut audit: impl FnMut(&str) -> Result<(), &'static str>,
    ) -> Result<Credentials, &'static str> {
        let names = self.mapping.get(connector).ok_or("secret_not_mapped")?;
        let mut values = BTreeMap::new();
        for name in names {
            values.insert(
                name.clone(),
                self.backend.get(name).map_err(|_| "secret_unavailable")?,
            );
        }
        for name in names {
            audit(name)?;
        }
        Ok(Credentials { values })
    }
}
impl Credentials {
    pub fn with_secrets<T>(&self, read: impl FnOnce(&[plugness_ir::trail_mask::Secret]) -> T) -> T {
        let mut secrets: Vec<_> = self
            .values
            .iter()
            .map(|(name, value)| plugness_ir::trail_mask::Secret {
                name: name.clone(),
                value: value.to_string(),
            })
            .collect();
        let result = read(&secrets);
        for secret in &mut secrets {
            zeroize::Zeroize::zeroize(&mut secret.value);
        }
        result
    }
    pub fn empty() -> Self {
        Self {
            values: BTreeMap::new(),
        }
    }
    pub fn with_value<T>(
        &self,
        name: &str,
        read: impl FnOnce(&str) -> T,
    ) -> Result<T, &'static str> {
        let name = name.strip_prefix("secret://").unwrap_or(name);
        self.values
            .get(name)
            .map(|v| read(v))
            .ok_or("secret_not_mapped")
    }
    pub fn mask(&self, value: &Value) -> Result<Value, &'static str> {
        let mut secrets: Vec<_> = self
            .values
            .iter()
            .map(|(name, value)| plugness_ir::trail_mask::Secret {
                name: name.clone(),
                value: value.to_string(),
            })
            .collect();
        let result = plugness_ir::trail_mask::mask(value, &secrets);
        for secret in &mut secrets {
            zeroize::Zeroize::zeroize(&mut secret.value);
        }
        result
    }
}

pub fn from_snapshot(
    project: &Value,
    blueprint: &Value,
    workcell: &Path,
    shared: Option<&Path>,
) -> Result<Broker, &'static str> {
    let mapping = &blueprint["secrets"];
    let names: Vec<String> = mapping
        .as_object()
        .ok_or("invalid_secret_mapping")?
        .values()
        .flat_map(|v| v.as_array().into_iter().flatten())
        .map(|v| {
            v.as_str()
                .and_then(|s| s.strip_prefix("secret://"))
                .map(str::to_owned)
                .ok_or("invalid_secret_mapping")
        })
        .collect::<Result<_, _>>()?;
    if project["backends"]["secret"].get("extension").is_some() {
        return Err("secret_backend_unavailable");
    }
    let options = &project["backends"]["secret"]["options"];
    let backend: Box<dyn SecretStore> = match options["type"].as_str().unwrap_or("env") {
        "env" => Box::new(EnvStore::new(names)?),
        "file" => {
            let directory = options["directory"]
                .as_str()
                .ok_or("secret_directory_required")?;
            let mut denied = vec![workcell];
            if let Some(shared) = shared {
                denied.push(shared);
            }
            Box::new(FileStore::open(Path::new(directory), &denied, names)?)
        }
        _ => return Err("secret_backend_unavailable"),
    };
    Broker::new(backend, mapping)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    struct Rotating(u32);
    impl SecretStore for Rotating {
        fn get(&mut self, _: &str) -> Result<Zeroizing<String>, &'static str> {
            self.0 += 1;
            Ok(Zeroizing::new(format!("SENTINEL-{:016x}", self.0)))
        }
        fn list(&self) -> Result<Vec<String>, &'static str> {
            Ok(vec!["token".into()])
        }
    }
    #[test]
    fn mapped_rotation_audit_and_mask() {
        let mut b = Broker::new(Box::new(Rotating(0)), &json!({"api":["secret://token"]})).unwrap();
        assert!(b.resolve("other", |_| Ok(())).is_err());
        assert!(b.resolve("api", |_| Err("audit_failed")).is_err());
        let a = b.resolve("api", |_| Ok(())).unwrap();
        let next = b.resolve("api", |_| Ok(())).unwrap();
        assert_ne!(
            a.with_value("token", str::to_owned).unwrap(),
            next.with_value("token", str::to_owned).unwrap()
        );
        assert_eq!(
            a.mask(&json!(a.with_value("token", str::to_owned).unwrap()))
                .unwrap(),
            json!("[REDACTED:secret://token]")
        );
        assert!(a.with_value("other", str::to_owned).is_err());
    }
    #[test]
    fn vt_flt_46_secret_failure_has_no_fallback_or_echo() {
        struct Failed;
        impl SecretStore for Failed {
            fn get(&mut self, _: &str) -> Result<Zeroizing<String>, &'static str> {
                Err("SENTINEL-1234567890abcdef")
            }
            fn list(&self) -> Result<Vec<String>, &'static str> {
                Ok(vec!["token".into()])
            }
        }
        let mut broker = Broker::new(Box::new(Failed), &json!({"api":["secret://token"]})).unwrap();
        let mut delivered = 0;
        let error = broker
            .resolve("api", |_| {
                delivered += 1;
                Ok(())
            })
            .err()
            .unwrap();
        assert_eq!(error, "secret_unavailable");
        assert_eq!(delivered, 0);
        assert!(!error.contains("SENTINEL"));
    }
}
