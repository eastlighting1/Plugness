use std::{ffi::CString, fs, io::Write, os::unix::ffi::OsStrExt, path::Path};
#[link(name = "c")]
unsafe extern "C" {
    fn renameat2(oldfd: i32, old: *const i8, newfd: i32, new: *const i8, flags: u32) -> i32;
}
fn probe(root: &Path) {
    fs::create_dir(root).unwrap();
    let source = root.join("source");
    let target = root.join("target");
    let mut file = fs::File::create(&source).unwrap();
    file.write_all(b"probe").unwrap();
    println!("{} file_sync={:?}", root.display(), file.sync_all());
    drop(file);
    let src = CString::new(source.as_os_str().as_bytes()).unwrap();
    let dst = CString::new(target.as_os_str().as_bytes()).unwrap();
    // SAFETY: both paths are NUL-terminated owned strings; only this probe's
    // freshly created ordinary source and absent target are passed to libc.
    let result = unsafe { renameat2(-100, src.as_ptr(), -100, dst.as_ptr(), 1) };
    println!("{} rename_noreplace={} errno={:?}", root.display(), result,
        if result == 0 { None } else { Some(std::io::Error::last_os_error()) });
    println!("{} directory_sync={:?}", root.display(), fs::File::open(root).unwrap().sync_all());
    if source.exists() { fs::remove_file(source).unwrap(); }
    if target.exists() { fs::remove_file(target).unwrap(); }
    fs::remove_dir(root).unwrap();
}
fn main() {
    for path in std::env::args().skip(1) { probe(Path::new(&path)); }
}
