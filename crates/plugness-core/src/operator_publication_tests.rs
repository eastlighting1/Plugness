//! Native protected-file publication, without a running daemon or IPC listener.
use crate::{
    operator_auth::{Authority, Connection, Error},
    operator_home::{Error as HomeError, Home},
};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    project: PathBuf,
    home: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-publication-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let project = root.join("project");
        fs::create_dir(&project).unwrap();
        let home = root.join("home");
        Self {
            root,
            project,
            home,
        }
    }
    fn create(&self) -> Home {
        Home::create(&self.home, &self.project, &[]).unwrap()
    }
    fn open(&self) -> Home {
        Home::open(&self.home, &self.project, &[]).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn competing_publisher_cannot_replace_live_token_and_drop_releases_lease() {
    let fixture = Fixture::new();
    let authority = Authority::publish(fixture.create()).unwrap();
    let client = fixture.open();
    let old = client.read_token().unwrap();
    let connection = Connection::new();
    let session = old
        .with_value(|token| authority.authenticate(&connection, token))
        .unwrap();
    assert!(matches!(
        Authority::publish(fixture.open()),
        Err(Error::PublicationFailed)
    ));
    let unchanged = client.read_token().unwrap();
    assert!(old.with_value(|a| unchanged.with_value(|b| a == b)));
    assert_eq!(
        authority.with_operator(&connection, &session, || 41),
        Ok(41)
    );
    drop(authority);
    assert!(fixture.home.join("daemon.lock").is_file());
    let replacement = Authority::publish(fixture.open()).unwrap();
    assert!(
        old.with_value(|token| replacement.authenticate(&Connection::new(), token))
            .is_err()
    );
    let fresh = client.read_token().unwrap();
    assert!(
        fresh
            .with_value(|token| replacement.authenticate(&Connection::new(), token))
            .is_ok()
    );
}

#[test]
fn failed_publication_releases_lease_without_overwriting_unsafe_target() {
    let fixture = Fixture::new();
    let home = fixture.create();
    fs::write(
        fixture.home.join("operator.token"),
        b"preserve unsafe target",
    )
    .unwrap();
    assert!(matches!(
        Authority::publish(home),
        Err(Error::PublicationFailed)
    ));
    assert_eq!(
        fs::read(fixture.home.join("operator.token")).unwrap(),
        b"preserve unsafe target"
    );
    fs::remove_file(fixture.home.join("operator.token")).unwrap();
    let authority = Authority::publish(fixture.open()).unwrap();
    assert!(
        fixture
            .open()
            .read_token()
            .unwrap()
            .with_value(|token| authority.authenticate(&Connection::new(), token))
            .is_ok()
    );
}

#[test]
fn publication_rotation_and_restart_issue_fresh_tokens_and_revoke_old_sessions() {
    let fixture = Fixture::new();
    let authority = Authority::publish(fixture.create()).unwrap();
    let mut names: Vec<_> = fs::read_dir(&fixture.home)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            std::ffi::OsString::from("daemon.lock"),
            std::ffi::OsString::from("operator.token")
        ]
    );
    let client_home = fixture.open();
    let old = client_home.read_token().unwrap();
    let connection = Connection::new();
    let session = old
        .with_value(|token| authority.authenticate(&connection, token))
        .unwrap();
    assert_eq!(
        authority.with_operator(&connection, &session, || 42),
        Ok(42)
    );
    authority.rotate().unwrap();
    assert!(
        authority
            .with_operator(&connection, &session, || panic!("revoked"))
            .is_err()
    );
    assert!(
        old.with_value(|token| authority.authenticate(&Connection::new(), token))
            .is_err()
    );
    let rotated = client_home.read_token().unwrap();
    assert!(old.with_value(|a| rotated.with_value(|b| a != b)));
    let fresh = Connection::new();
    let issued = rotated
        .with_value(|token| authority.authenticate(&fresh, token))
        .unwrap();
    assert_eq!(authority.with_operator(&fresh, &issued, || 7), Ok(7));
    drop(authority);
    let restarted = Authority::publish(fixture.open()).unwrap();
    let current = client_home.read_token().unwrap();
    assert!(rotated.with_value(|a| current.with_value(|b| a != b)));
    assert!(
        restarted
            .with_operator(&fresh, &issued, || panic!("previous authority"))
            .is_err()
    );
    assert!(
        rotated
            .with_value(|token| restarted.authenticate(&Connection::new(), token))
            .is_err()
    );
    let connection = Connection::new();
    let session = current
        .with_value(|token| restarted.authenticate(&connection, token))
        .unwrap();
    assert_eq!(restarted.with_operator(&connection, &session, || 9), Ok(9));
}

#[test]
fn locked_publication_failure_preserves_disk_token_and_memory_generation() {
    let fixture = Fixture::new();
    let authority = Authority::publish(fixture.create()).unwrap();
    let client = fixture.open();
    let old = client.read_token().unwrap();
    let connection = Connection::new();
    let session = old
        .with_value(|token| authority.authenticate(&connection, token))
        .unwrap();
    let locked = client.open_token_file().unwrap();
    assert_eq!(authority.rotate(), Err(Error::PublicationFailed));
    assert_eq!(
        authority.with_operator(&connection, &session, || 17),
        Ok(17)
    );
    drop(locked);
    let preserved = client.read_token().unwrap();
    assert!(old.with_value(|a| preserved.with_value(|b| a == b)));
    let mut entries: Vec<_> = fs::read_dir(&fixture.home)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    entries.sort();
    assert_eq!(
        entries,
        vec![
            std::ffi::OsString::from("daemon.lock"),
            std::ffi::OsString::from("operator.token")
        ]
    );
    authority.rotate().unwrap();
    assert!(
        authority
            .with_operator(&connection, &session, || panic!("revoked"))
            .is_err()
    );
    let new = client.read_token().unwrap();
    assert!(old.with_value(|a| new.with_value(|b| a != b)));
}

#[test]
fn token_reads_reject_malformed_bytes_and_never_trim_or_normalize() {
    let fixture = Fixture::new();
    let home = fixture.create();
    for bytes in [
        vec![],
        vec![b'a'; 63],
        vec![b'a'; 65],
        [vec![b'a'; 64], vec![b'\n']].concat(),
        vec![b'A'; 64],
        vec![b'g'; 64],
        vec![0xff; 64],
    ] {
        let mut file = home.create_token_file().unwrap();
        file.write_all(&bytes).unwrap();
        file.sync_all().unwrap();
        drop(file);
        assert!(matches!(home.read_token(), Err(HomeError::InvalidToken)));
        // Only the known file created by this iteration is removed.
        fs::remove_file(fixture.home.join("operator.token")).unwrap();
    }
    let mut file = home.create_token_file().unwrap();
    file.write_all(&[b'a'; 64]).unwrap();
    drop(file);
    assert!(home.read_token().is_ok());
}
