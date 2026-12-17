//! Owner-private, ephemeral Codex account home. Credentials are copied from an
//! explicit source; neither that source nor the user's normal config is changed.
//! The owning driver must reap its child before dropping/cleaning this home.
use plugness_platform::{DirectoryBinding, PrivateDirectory};
use serde_json::{Value, json};
use std::{fs, io::{Read, Write}, path::{Path, PathBuf}};
use zeroize::{Zeroize, Zeroizing};

const MAX_AUTH_BYTES: usize = 1024 * 1024;
const MAX_CATALOG_BYTES: usize = 32 * 1024 * 1024;

// serde_json allocates strings separately from the original zeroizing bytes.
// Scrub those allocations too; no Debug/Display implementation exposes them.
struct SecretJson(Value);
impl Drop for SecretJson {
    fn drop(&mut self) {
        fn scrub(value: &mut Value) {
            match value {
                Value::String(text) => text.zeroize(),
                Value::Array(values) => values.iter_mut().for_each(scrub),
                Value::Object(values) => values.values_mut().for_each(scrub),
                _ => (),
            }
        }
        scrub(&mut self.0);
    }
}

/// ChatGPT account credentials for the original Codex service. API-key auth is
/// deliberately not redirected to a ChatGPT endpoint by this implementation.
pub struct Credentials {
    raw: Zeroizing<Vec<u8>>,
    authorization: Zeroizing<String>,
    account_id: Zeroizing<String>,
}
impl Credentials {
    pub fn load(auth_path: &Path) -> Result<Self, &'static str> {
        let raw = read_source(auth_path, MAX_AUTH_BYTES)?;
        Self::from_bytes(raw)
    }
    fn from_bytes(raw: Zeroizing<Vec<u8>>) -> Result<Self, &'static str> {
        let value = SecretJson(plugness_ir::document::parse_unique_json(&raw)
            .map_err(|_| "codex_auth_json_invalid")?);
        if value.0["auth_mode"] != "chatgpt" { return Err("codex_auth_mode_unsupported"); }
        let access = value.0["tokens"]["access_token"].as_str()
            .filter(|s| valid_header(s, 64 * 1024)).ok_or("codex_auth_access_missing")?;
        let account = value.0["tokens"]["account_id"].as_str()
            .filter(|s| valid_header(s, 512)).ok_or("codex_auth_account_missing")?;
        let authorization = Zeroizing::new(format!("Bearer {access}"));
        let account_id = Zeroizing::new(account.to_owned());
        drop(value);
        Ok(Self { raw, authorization, account_id })
    }
    pub fn authorization(&self) -> &str { &self.authorization }
    pub fn account_id(&self) -> &str { &self.account_id }
}
fn valid_header(text: &str, limit: usize) -> bool {
    !text.is_empty() && text.len() <= limit && text.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

pub struct Config<'a> {
    pub model: &'a str,
    /// Bare loopback origin, e.g. http://127.0.0.1:12345 (no path/query).
    pub gateway_base: &'a str,
    /// Where Codex itself sees this directory, if it runs in a container.
    pub inside: Option<&'a Path>,
    /// Optional installed Core for session-identity-bound MCP discovery.
    pub core_executable: Option<&'a Path>,
}

/// The catalog entry of a model overrides the feature settings. It can wrap
/// every tool in one script executor, replace `apply_patch` by a built-in of
/// the same name, or add tools and agents that Plugness did not start. Each
/// call could then no longer be decided, so these entries are not passed on.
/// What the model itself accepts stays as the service describes it.
fn governed(model: &mut Value) {
    let Some(model) = model.as_object_mut() else { return };
    for key in ["tool_mode", "multi_agent_version", "multi_agent_reasoning_effort", "apply_patch_tool_type"] {
        model.remove(key);
    }
    for key in ["supports_search_tool", "supports_reasoning_effort_updates", "node_repl_auto_review_required"] {
        if model.contains_key(key) { model.insert(key.into(), json!(false)); }
    }
    if model.contains_key("experimental_supported_tools") {
        model.insert("experimental_supported_tools".into(), json!([]));
    }
}

pub struct ManagedHome {
    parent: DirectoryBinding,
    private: Option<PrivateDirectory>,
    path: PathBuf,
    name: String,
    cleaned: bool,
}
impl ManagedHome {
    /// `parent` must be an explicit existing ordinary directory outside the
    /// Workcell. The caller is responsible for that policy/placement decision.
    /// One credential snapshot is shared with the gateway and copied here;
    /// source refresh races cannot produce two different initial credentials.
    pub fn create(parent: &Path, credentials: &Credentials, catalog_path: &Path,
        config: Config<'_>) -> Result<Self, &'static str> {
        let parent = DirectoryBinding::open(parent).map_err(|_| "codex_home_parent_invalid")?;
        let catalog = read_source(catalog_path, MAX_CATALOG_BYTES)?;
        let catalog: Value = plugness_ir::document::parse_unique_json(&catalog)
            .map_err(|_| "codex_model_catalog_invalid")?;
        let mut models = catalog.get("models").and_then(Value::as_array).cloned()
            .filter(|models| !models.is_empty()).ok_or("codex_model_catalog_invalid")?;
        models.iter_mut().for_each(governed);
        // The desktop cache can lag a rollout or contain a different surface's
        // listing. Do not invent an entry or reject a configured model solely
        // for cache absence. Actual thread ACK + outgoing model/effort/tool
        // observation qualify the requested model; upstream acceptance is
        // still required by the real managed run.
        // Validate caller input before allocating the private directory.
        let origin = gateway_origin(config.gateway_base)?;
        if config.model.is_empty() || config.model.len() > 256 || config.model.chars().any(char::is_control) {
            return Err("codex_home_model_invalid");
        }
        let core = config.core_executable.map(|path| -> Result<String, &'static str> {
            let path = path.canonicalize().map_err(|_| "codex_home_core_invalid")?;
            if !path.is_absolute() || !path.is_file() { return Err("codex_home_core_invalid"); }
            path.to_str().filter(|s| !s.chars().any(char::is_control))
                .map(str::to_owned).ok_or("codex_home_core_invalid")
        }).transpose()?;
        let mut created = None;
        for _ in 0..16 {
            let mut random = [0_u8; 16];
            getrandom::fill(&mut random).map_err(|_| "codex_home_random_failed")?;
            let suffix: String = random.iter().map(|b| format!("{b:02x}")).collect();
            let name = format!(".codex-home-{suffix}");
            // DirectoryBinding exposes a verbatim Windows path, whereas the
            // narrow PrivateDirectory API deliberately accepts local-drive
            // lexical paths and adds its own verbatim prefix internally.
            let path = private_directory_path(parent.path())?.join(&name);
            match PrivateDirectory::create(&path) {
                Ok(private) => { created = Some((private, path, name)); break; }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err("codex_home_create_failed"),
            }
        }
        let (private, path, name) = created.ok_or("codex_home_create_failed")?;
        let home = Self { parent, private: Some(private), path, name, cleaned: false };
        home.write("auth.json", &credentials.raw)?;
        home.write("models.json", &serde_json::to_vec(&json!({"models":models}))
            .map_err(|_| "codex_model_catalog_invalid")?)?;
        let content = configuration(config.inside.unwrap_or(&home.path), config.model, &origin, core.as_deref())?;
        home.write("config.toml", content.as_bytes())?;
        Ok(home)
    }
    fn write(&self, name: &str, bytes: &[u8]) -> Result<(), &'static str> {
        let mut file = self.private.as_ref().ok_or("codex_home_closed")?
            .create_file(name).map_err(|_| "codex_home_write_failed")?;
        file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|_| "codex_home_write_failed")?;
        plugness_platform::verify_private_file(&file).map_err(|_| "codex_home_private_file_invalid")
    }
    pub fn path(&self) -> &Path { &self.path }
    /// This home holds nothing to keep. Should its owner be killed, the next
    /// start removes it.
    pub(crate) fn disposable(&self) -> Result<(), &'static str> {
        const FAILED: &str = "codex_home_owner";
        let seen = plugness_platform::process_identity::capture(std::process::id()).map_err(|_| FAILED)?.ok_or(FAILED)?;
        self.write(OWNER, json!({"pid":seen.pid,"birth":seen.birth}).to_string().as_bytes())
    }
    pub fn cleanup(mut self) -> Result<(), &'static str> { self.remove() }
    fn remove(&mut self) -> Result<(), &'static str> {
        if self.cleaned { return Ok(()); }
        if !self.name.starts_with(".codex-home-") || self.path != private_directory_path(self.parent.path())?.join(&self.name) {
            return Err("codex_home_cleanup_boundary");
        }
        // Verify the exact root before releasing its handle for Windows delete.
        // remove_dir_all does not traverse symlinks/reparse children.
        let meta = fs::symlink_metadata(&self.path).map_err(|_| "codex_home_cleanup_identity")?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err("codex_home_cleanup_identity");
        }
        let verified = PrivateDirectory::open(&self.path).map_err(|_| "codex_home_cleanup_identity")?;
        if verified.path() != self.private.as_ref().ok_or("codex_home_closed")?.path() {
            return Err("codex_home_cleanup_identity");
        }
        drop(verified);
        self.private.take();
        if fs::remove_dir_all(&self.path).is_err() {
            // Preserve a retryable verified binding when a still-running child
            // temporarily prevents deletion. The owning driver must reap first.
            self.private = PrivateDirectory::open(&self.path).ok();
            return Err("codex_home_cleanup_failed");
        }
        self.cleaned = true;
        Ok(())
    }
}
impl Drop for ManagedHome {
    fn drop(&mut self) { let _ = self.remove(); }
}

const OWNER: &str = "plugness-owner.json";
/// Removes the disposable homes of processes that no longer exist.
pub(crate) fn sweep(parent: &Path) {
    for entry in fs::read_dir(parent).into_iter().flatten().flatten() {
        if !entry.file_name().to_str().is_some_and(|name| name.starts_with(".codex-home-")) { continue; }
        let Ok(path) = private_directory_path(&entry.path()) else { continue };
        let owner = fs::read(path.join(OWNER)).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        let Some((pid, birth)) = owner.as_ref().and_then(|o| Some((o["pid"].as_u64()? as u32, o["birth"].as_str()?))) else { continue };
        let gone = plugness_platform::process_identity::capture(pid).is_ok_and(|seen| seen.is_none_or(|seen| seen.birth != birth));
        if gone { let _ = remove_abandoned(&path); }
    }
}
/// A home whose owner was killed. Only an owner-private directory with this
/// module's own name, directly in the temporary directory, is ever removed.
pub(crate) fn remove_abandoned(path: &Path) -> Result<(), &'static str> {
    let name = path.file_name().and_then(|n| n.to_str())
        .filter(|n| n.starts_with(".codex-home-")).ok_or("codex_home_cleanup_boundary")?.to_owned();
    let temporary = std::env::temp_dir().canonicalize().map_err(|_| "codex_home_cleanup_boundary")?;
    let parent = DirectoryBinding::open(&temporary).map_err(|_| "codex_home_cleanup_boundary")?;
    let private = PrivateDirectory::open(path).map_err(|_| "codex_home_cleanup_identity")?;
    ManagedHome { parent, private: Some(private), path: path.to_owned(), name, cleaned: false }.cleanup()
}

#[cfg(windows)]
fn private_directory_path(path: &Path) -> Result<PathBuf, &'static str> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let plain = wide.strip_prefix(&[92, 92, 63, 92]).unwrap_or(&wide);
    // Only the already-bound local drive prefix is removed. Never translate
    // UNC/device paths into a different namespace.
    if plain.len() < 3 || plain[1] != 58 || plain[2] != 92
        || !matches!(plain[0], 65..=90 | 97..=122) {
        return Err("codex_home_parent_invalid");
    }
    Ok(PathBuf::from(std::ffi::OsString::from_wide(plain)))
}
#[cfg(not(windows))]
fn private_directory_path(path: &Path) -> Result<PathBuf, &'static str> { Ok(path.to_owned()) }

fn read_source(path: &Path, max_bytes: usize) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    if !path.is_absolute() { return Err("codex_source_path_invalid"); }
    let parent = DirectoryBinding::open(path.parent().ok_or("codex_source_path_invalid")?)
        .map_err(|_| "codex_source_parent_invalid")?;
    let name = path.file_name().and_then(|s| s.to_str()).ok_or("codex_source_path_invalid")?;
    let file = parent.open_source_file(name).map_err(|_| "codex_source_file_invalid")?;
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(max_bytes as u64 + 1).read_to_end(&mut bytes).map_err(|_| "codex_source_read_failed")?;
    if bytes.len() > max_bytes { bytes.zeroize(); return Err("codex_source_limit"); }
    Ok(bytes)
}
fn gateway_origin(value: &str) -> Result<String, &'static str> {
    let url = url::Url::parse(value).map_err(|_| "codex_home_gateway_invalid")?;
    if url.scheme() != "http" || !url.username().is_empty() || url.password().is_some()
        || url.path() != "/" || url.query().is_some() || url.fragment().is_some()
        || url.port().is_none_or(|p| p == 0)
        || url.host_str().and_then(|h| h.trim_matches(['[',']']).parse::<std::net::IpAddr>().ok()).is_none_or(|ip| !ip.is_loopback()) {
        return Err("codex_home_gateway_invalid");
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}
fn configuration(home: &Path, model: &str, origin: &str, core: Option<&str>) -> Result<String, &'static str> {
    let quote = |s: &str| serde_json::to_string(s).map_err(|_| "codex_home_config_invalid");
    let catalog = if home.starts_with("/state") { "/state/models.json".to_owned() } else {
        home.join("models.json").to_str().ok_or("codex_home_config_invalid")?.to_owned()
    };
    let mut config = format!("model = {}\nmodel_provider = \"openai\"\nmodel_catalog_json = {}\nopenai_base_url = {}\nchatgpt_base_url = {}\napproval_policy = \"never\"\nsandbox_mode = \"read-only\"\nweb_search = \"disabled\"\ncheck_for_update_on_startup = false\ncli_auth_credentials_store = \"file\"\n[analytics]\nenabled = false\n[feedback]\nenabled = false\n[features]\nenable_request_compression = false\n",
        quote(model)?, quote(&catalog)?, quote(&format!("{origin}/v1"))?, quote(&format!("{origin}/backend-api/"))?);
    for feature in ["shell_tool", "unified_exec", "goals", "multi_agent", "multi_agent_v2", "view_image", "image_generation", "apps", "plugins", "remote_plugin", "tool_suggest", "default_mode_request_user_input", "sleep_tool", "code_mode", "code_mode_only"] {
        config.push_str(&format!("{feature} = false\n"));
    }
    config.push_str("\n[agents]\nenabled = false\n");
    if let Some(core) = core {
        config.push_str(&format!("\n[mcp_servers.plugness]\ncommand = {}\nargs = [\"mcp\", \"--tools-only\"]\nenv_vars = [\"PLUGNESS_ROOT\", \"PLUGNESS_DOMAIN\", \"PLUGNESS_SESSION\"]\n", quote(core)?));
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn credentials() -> Credentials {
        Credentials::from_bytes(Zeroizing::new(br#"{"auth_mode":"chatgpt","tokens":{"access_token":"synthetic-token","account_id":"synthetic-account"}}"#.to_vec())).unwrap()
    }
    #[test]
    fn credentials_reject_nonaccount_mode_and_header_injection() {
        for bytes in [br#"{"auth_mode":"apikey","tokens":{"access_token":"x","account_id":"a"}}"#.as_slice(),
            br#"{"auth_mode":"chatgpt","tokens":{"access_token":"x\r\nInjected:x","account_id":"a"}}"#,
            br#"{"auth_mode":"chatgpt","tokens":{"access_token":"x","access_token":"y","account_id":"a"}}"#] {
            assert!(Credentials::from_bytes(Zeroizing::new(bytes.to_vec())).is_err());
        }
        assert_eq!(credentials().authorization(), "Bearer synthetic-token");
    }
    #[test]
    fn gateway_config_is_loopback_only_and_does_not_redefine_provider() {
        for url in ["https://127.0.0.1:1", "http://example.com:1234", "http://user@127.0.0.1:1234", "http://127.0.0.1:1234/x", "http://127.0.0.1:1234/?x=1"] {
            assert!(gateway_origin(url).is_err());
        }
        let config = configuration(Path::new("/private"), "m", "http://127.0.0.1:1234", None).unwrap();
        assert!(config.contains("model_provider = \"openai\""));
        assert!(!config.contains("model_providers.openai"));
        assert!(!config.contains("synthetic-token"));
    }
    #[test]
    fn private_home_copies_snapshot_and_removes_only_its_own_directory() {
        let root = std::env::temp_dir().join(format!("plugness-native-home-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
        let _cleanup = Cleanup(root.clone());
        let catalog = root.join("catalog.json");
        fs::write(&catalog, br#"{"models":[{"slug":"test-model"}]}"#).unwrap();
        fs::write(root.join("keep.txt"), b"keep").unwrap();
        let home = ManagedHome::create(&root, &credentials(), &catalog,
            Config { model:"test-model", gateway_base:"http://127.0.0.1:1234", inside:None, core_executable:None }).unwrap();
        let path = home.path().to_owned();
        assert!(path.join("auth.json").is_file());
        assert!(PrivateDirectory::open(&path).unwrap().open_file("auth.json").is_ok());
        home.cleanup().unwrap();
        assert!(!path.exists());
        assert_eq!(fs::read(root.join("keep.txt")).unwrap(), b"keep");
        assert!(catalog.is_file());
    }
}
