//! Synthetic lock contender. Contains no daemon or credential operations.
use std::{
    io::{self, Write},
    path::PathBuf,
};

fn main() {
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().expect("fixture directory"));
    let mode = args.next().expect("fixture mode");
    assert!(args.next().is_none());
    let directory =
        plugness_platform::PrivateDirectory::open(&path).expect("fixture private directory");
    match directory.lock_file("daemon.lock") {
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
            println!("blocked");
        }
        Err(_) => std::process::exit(3),
        Ok(_lock) => {
            println!("acquired");
            io::stdout().flush().unwrap();
            if mode == "hold" {
                // Parent explicitly kills/reaps this synthetic process.
                loop {
                    std::thread::park();
                }
            }
        }
    }
}
