#![cfg(target_os = "linux")]
use plugness_platform::{DirectoryBinding, PrivateDirectory};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
struct Temp(PathBuf);
#[allow(unsafe_code)]
fn record_lock(file: &fs::File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: zero is valid for flock's integral fields; fcntl receives its live pointer.
    let mut lock: libc::flock = unsafe { std::mem::zeroed() };
    lock.l_type = libc::F_WRLCK as _;
    lock.l_whence = libc::SEEK_SET as _;
    lock.l_len = 1;
    // SAFETY: the descriptor and mutable flock structure are valid for this call.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &lock) } == -1 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[test]
#[ignore]
fn sqlite_record_lock_child() {
    let path = std::env::var_os("PLUGNESS_SQLITE_LOCK_PROBE").unwrap();
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    assert!(matches!(
        record_lock(&file).unwrap_err().raw_os_error(),
        Some(libc::EAGAIN | libc::EACCES)
    ));
}
#[test]
fn sqlite_permissions_preserve_posix_locks_and_reject_links() {
    let t = Temp::new();
    let path = t.0.join("db");
    fs::write(&path, b"db").unwrap();
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    record_lock(&file).unwrap();
    plugness_platform::restrict_owned_sqlite_file(&path).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "sqlite_record_lock_child"])
        .env("PLUGNESS_SQLITE_LOCK_PROBE", &path)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "permission validation released SQLite's POSIX lock"
    );
    symlink(&path, t.0.join("symlink")).unwrap();
    assert!(plugness_platform::restrict_owned_sqlite_file(&t.0.join("symlink")).is_err());
    fs::hard_link(&path, t.0.join("hardlink")).unwrap();
    assert!(plugness_platform::restrict_owned_sqlite_file(&path).is_err());
}
impl Temp {
    fn new() -> Self {
        static ID: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "plugness-native-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        assert_eq!(
            self.0.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn private_files_locks_and_atomic_replacement() {
    let t = Temp::new();
    let p = PrivateDirectory::create(&t.0.join("private")).unwrap();
    assert_eq!(
        fs::metadata(p.path()).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let mut f = p.create_file("data").unwrap();
    f.write_all(b"first").unwrap();
    drop(f);
    assert!(p.create_file("data").is_err());
    fs::set_permissions(p.path().join("data"), fs::Permissions::from_mode(0o400)).unwrap();
    assert!(p.open_file("data").is_ok());
    p.replace_file("data", b"second").unwrap();
    let mut text = String::new();
    p.open_file("data")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "second");
    let mut lock = p.lock_file("lock").unwrap();
    // fork/dup retain the same open-file description; CLOEXEC does not
    // release that reference until the concurrent child reaches exec.
    let inherited = lock.try_clone().unwrap();
    lock.write_all(b"persistent").unwrap();
    assert_eq!(
        p.lock_file("lock").unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    drop(lock);
    let mut text = String::new();
    p.lock_file("lock")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "persistent");
    drop(inherited);
    fs::set_permissions(p.path().join("data"), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(p.open_file("data").is_err());
}
#[test]
fn links_fifo_and_stale_ancestry_are_refused() {
    let t = Temp::new();
    fs::create_dir(t.0.join("source")).unwrap();
    let d = DirectoryBinding::open(&t.0.join("source")).unwrap();
    fs::write(d.path().join("plain"), b"x").unwrap();
    fs::hard_link(d.path().join("plain"), d.path().join("hard")).unwrap();
    assert!(d.open_source_file("plain").is_err());
    symlink("plain", d.path().join("link")).unwrap();
    assert!(d.open_source_file("link").is_err());
    symlink("source", t.0.join("alias")).unwrap();
    assert!(DirectoryBinding::open(&t.0.join("alias")).is_err());
    let fifo = std::process::Command::new("mkfifo")
        .arg(d.path().join("fifo"))
        .status()
        .unwrap();
    assert!(fifo.success());
    assert!(d.open_source_file("fifo").is_err());
    assert!(d.create_workcell_file("../escape").is_err());
    fs::rename(t.0.join("source"), t.0.join("moved")).unwrap();
    fs::create_dir(t.0.join("source")).unwrap();
    assert!(d.create_workcell_file("new").is_err());
    assert!(!t.0.join("moved/new").exists());
}
#[test]
fn workcell_modes_and_case_sensitive_containment() {
    let t = Temp::new();
    let d = DirectoryBinding::open(&t.0).unwrap();
    let c = d.create_workcell_child("child").unwrap();
    let f = c.create_workcell_file("one").unwrap();
    assert_eq!(f.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert!(d.open_workcell_child("child").is_ok());
    fs::set_permissions(c.path(), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(d.open_workcell_child("child").is_err());
    assert!(plugness_platform::path_within(c.path(), d.path()).unwrap());
    assert!(!plugness_platform::path_within(&t.0.join("childish"), c.path()).unwrap());
    assert!(
        !plugness_platform::path_within(
            std::path::Path::new("/TMP/x"),
            std::path::Path::new("/tmp")
        )
        .unwrap()
    );
}

#[test]
fn publication_moves_without_replacing_or_creating_second_link() {
    let t = Temp::new();
    let source = t.0.join("stage");
    let target = t.0.join("published");
    plugness_platform::create_private_file(&source)
        .unwrap()
        .write_all(b"first")
        .unwrap();
    plugness_platform::publish_owned_file(&source, &target).unwrap();
    assert!(!source.exists());
    plugness_platform::verify_private_file(&fs::File::open(&target).unwrap()).unwrap();
    plugness_platform::create_private_file(&source)
        .unwrap()
        .write_all(b"second")
        .unwrap();
    assert!(plugness_platform::publish_owned_file(&source, &target).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"first");
    assert_eq!(fs::read(&source).unwrap(), b"second");
}

#[test]
fn ordinary_source_child_keeps_ancestry_without_requiring_private_mode() {
    let t = Temp::new();
    let root = DirectoryBinding::open(&t.0).unwrap();
    fs::create_dir(t.0.join("ordinary")).unwrap();
    fs::set_permissions(t.0.join("ordinary"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(t.0.join("ordinary/file"), b"content").unwrap();
    assert!(root.open_workcell_child("ordinary").is_err());
    let child = root.open_source_directory("ordinary").unwrap();
    assert!(child.open_source_file("file").is_ok());
    symlink("ordinary", t.0.join("alias")).unwrap();
    assert!(root.open_source_directory("alias").is_err());
    assert!(root.open_source_directory("../ordinary").is_err());
    fs::rename(t.0.join("ordinary"), t.0.join("renamed")).unwrap();
    fs::create_dir(t.0.join("ordinary")).unwrap();
    assert!(child.open_source_file("file").is_err());
}
