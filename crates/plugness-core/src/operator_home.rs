//! Explicit operator-home authorization and lifetime directory protection.
//! The trusted launcher supplies every native Workcell/exposed-project root.
use plugness_platform::PrivateDirectory;
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    ExposedLocation,
    InvalidLocation,
    InvalidToken,
}
impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}
pub struct Home {
    directory: PrivateDirectory,
}
/// Publication ownership: OS releases the exclusive handle on process exit.
/// Fields are private, and the lease is released before ancestry guards drop.
pub(crate) struct ClaimedHome {
    _lease: plugness_platform::PrivateLock,
    home: Home,
}
impl ClaimedHome {
    pub(crate) fn endpoint_name(&self) -> Result<String, Error> {
        self.home.endpoint_name()
    }
    pub(crate) fn publish_token(&self, token: &[u8; 64]) -> Result<(), Error> {
        self.home.publish_token(token)
    }
}
/// Client-owned credential buffer. Deliberately no Debug, Display or Serialize.
/// Reading this value does not authorize any operation until IPC authenticates it.
pub struct ClientToken(zeroize::Zeroizing<[u8; 64]>);
impl ClientToken {
    /// Use only to construct the authenticated hello for the intended daemon.
    /// Never send the borrowed value to logs, argv, environment or Trail.
    pub fn with_value<T>(&self, use_token: impl FnOnce(&str) -> T) -> T {
        use_token(std::str::from_utf8(self.0.as_ref()).expect("validated ASCII token"))
    }
}

fn canonical_directory(path: &Path) -> Result<PathBuf, Error> {
    let path = fs::canonicalize(path)?;
    if !fs::metadata(&path)?.is_dir() {
        return Err(Error::InvalidLocation);
    }
    Ok(path)
}
#[cfg(windows)]
fn endpoint_for_name(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(text.to_lowercase().as_bytes());
    let suffix = digest[..8].iter().fold(String::new(), |mut text, byte| {
        use std::fmt::Write;
        write!(&mut text, "{byte:02x}").expect("String write");
        text
    });
    format!("\\\\.\\pipe\\plugness-{suffix}")
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    #[test]
    fn endpoint_uses_lowercase_absolute_home_sha256_prefix() {
        assert_eq!(
            endpoint_for_name(r"C:\Users\Example\.plugness"),
            r"\\.\pipe\plugness-30cae7c55e7debc2"
        );
        assert_eq!(
            endpoint_for_name(r"C:\Users\Example\.plugness"),
            endpoint_for_name(r"c:\users\example\.PLUGNESS")
        );
    }
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-operator-home-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn dir(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir(&path).unwrap();
            path
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn exposed_project_and_workcell_locations_fail_before_creation() {
        let fixture = Fixture::new();
        let project = fixture.dir("Project");
        let cell = fixture.dir("workcell");
        for path in [project.join("home"), cell.join("home")] {
            assert!(matches!(
                Home::create(&path, &project, std::slice::from_ref(&cell)),
                Err(Error::ExposedLocation)
            ));
            assert!(!path.exists());
        }
        let candidate = fixture.0.join("private");
        assert!(Home::create(&candidate, &project, &[fixture.0.join("missing")]).is_err());
        assert!(!candidate.exists());
        assert!(matches!(
            Home::create(Path::new("relative"), &project, &[]),
            Err(Error::InvalidLocation)
        ));
    }
    #[test]
    fn outside_home_pins_ancestry_and_reads_only_verified_token_file() {
        let fixture = Fixture::new();
        let project = fixture.dir("project");
        let parent = fixture.dir("outside");
        let path = parent.join("home");
        let home = Home::create(&path, &project, &[]).unwrap();
        let mut file = home.create_token_file().unwrap();
        file.write_all(b"synthetic-test").unwrap();
        file.sync_all().unwrap();
        drop(file);
        assert!(home.create_token_file().is_err());
        assert!(fs::rename(&parent, fixture.0.join("moved")).is_err());
        drop(home);
        let home = Home::open(&path, &project, &[]).unwrap();
        let mut bytes = Vec::new();
        home.open_token_file()
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, b"synthetic-test");
        assert!(matches!(
            Home::open(&path, &project, std::slice::from_ref(&parent)),
            Err(Error::ExposedLocation)
        ));
        drop(home);
        fs::rename(&parent, fixture.0.join("moved")).unwrap();
    }
    #[test]
    fn unicode_case_and_component_boundaries_are_respected() {
        let fixture = Fixture::new();
        let project = fixture.dir("Ärea");
        let case_alias = fixture.0.join("äREA").join("private");
        assert!(matches!(
            Home::create(&case_alias, &project, &[]),
            Err(Error::ExposedLocation)
        ));
        assert!(!case_alias.exists());
        let sibling = fixture.0.join("Äreas");
        let home = Home::create(&sibling, &project, &[]).unwrap();
        drop(home);
    }
}
fn check_location(home: &Path, project: &Path, workcells: &[PathBuf]) -> Result<(), Error> {
    for exposed in std::iter::once(project).chain(workcells.iter().map(PathBuf::as_path)) {
        let exposed = canonical_directory(exposed)?;
        if plugness_platform::path_within(home, &exposed)? {
            return Err(Error::ExposedLocation);
        }
    }
    Ok(())
}
impl Home {
    /// Fixed core-private directory, not an arbitrary exception for exposed roots.
    /// Workcell creation excludes .plugness/state and the Fence forbids Agent access.
    pub fn project_default(project: &Path) -> Result<Self, Error> {
        let path = crate::private_state::directory(project, ".plugness/state/run")?;
        Ok(Self {
            directory: PrivateDirectory::open(crate::agent_auth::native_path(&path))?,
        })
    }
    /// IF-IPC-02 Windows endpoint derived from the canonical local home.
    pub fn endpoint_name(&self) -> Result<String, Error> {
        let path = canonical_directory(self.directory.path())?;
        let text = path.to_str().ok_or(Error::InvalidLocation)?;
        // Home only supports local-drive paths; remove canonicalize's Win32
        // verbatim prefix before deriving the documented absolute-home name.
        let text = text.strip_prefix("\\\\?\\").unwrap_or(text);
        #[cfg(windows)]
        {
            Ok(endpoint_for_name(text))
        }
        #[cfg(not(windows))]
        {
            Ok(Path::new(text)
                .join("plugness.sock")
                .to_string_lossy()
                .into_owned())
        }
    }
    pub(crate) fn claim(self) -> Result<ClaimedHome, Error> {
        let lease = self.directory.lock_file("daemon.lock")?;
        Ok(ClaimedHome {
            _lease: lease,
            home: self,
        })
    }
    /// Creates only the final directory; all parent directories must exist.
    /// No implicit default or fallback location is selected.
    pub fn create(path: &Path, project: &Path, workcells: &[PathBuf]) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::InvalidLocation);
        }
        let name = path.file_name().ok_or(Error::InvalidLocation)?;
        let parent = canonical_directory(path.parent().ok_or(Error::InvalidLocation)?)?;
        let candidate = parent.join(name);
        check_location(&candidate, project, workcells)?;
        // Preserve the original path for the native no-reparse walk.
        let directory = PrivateDirectory::create(path)?;
        check_location(&canonical_directory(directory.path())?, project, workcells)?;
        Ok(Self { directory })
    }
    pub fn open(path: &Path, project: &Path, workcells: &[PathBuf]) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::InvalidLocation);
        }
        // Native open walks the original path and refuses reparse components;
        // canonicalization alone must not erase evidence of an unsafe alias.
        let directory = PrivateDirectory::open(path)?;
        check_location(&canonical_directory(directory.path())?, project, workcells)?;
        Ok(Self { directory })
    }
    pub fn create_token_file(&self) -> Result<File, Error> {
        Ok(self.directory.create_file("operator.token")?)
    }
    pub fn open_token_file(&self) -> Result<File, Error> {
        Ok(self.directory.open_file("operator.token")?)
    }
    fn publish_token(&self, token: &[u8; 64]) -> Result<(), Error> {
        if !token
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
        {
            return Err(Error::InvalidToken);
        }
        Ok(self.directory.replace_file("operator.token", token)?)
    }
    /// Reads at most 65 bytes from the same verified file handle. Newlines,
    /// uppercase hex, truncation and trailing bytes are all invalid.
    pub fn read_token(&self) -> Result<ClientToken, Error> {
        use std::io::Read;
        let file = self.open_token_file()?;
        let mut bytes = zeroize::Zeroizing::new(Vec::with_capacity(65));
        file.take(65).read_to_end(&mut bytes)?;
        if bytes.len() != 64
            || !bytes
                .iter()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
        {
            return Err(Error::InvalidToken);
        }
        let mut token = zeroize::Zeroizing::new([0u8; 64]);
        token.copy_from_slice(&bytes);
        Ok(ClientToken(token))
    }
}
