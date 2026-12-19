#![cfg(windows)]
//! An ordinary child must not keep the pipes of a contained child open.
use plugness_platform::{ContainedChild, SpawnAlone};
use std::{
    io::Read,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

const STARTERS: usize = 4;
const STARTS: usize = 30;

/// The ordinary children outlive every measurement, so a pipe end that one of
/// them received shows as a late end of the output.
#[derive(Default)]
struct Ordinary(Mutex<Vec<Child>>);
impl Drop for Ordinary {
    fn drop(&mut self) {
        for child in self.0.get_mut().unwrap() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[test]
fn pipes_of_a_contained_child_end_with_it_while_ordinary_children_start() {
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    let environment = [("SystemRoot".into(), std::env::var_os("SystemRoot").unwrap())];
    let ordinary = Ordinary::default();
    let finished = AtomicUsize::new(0);
    let late = std::thread::scope(|scope| {
        for _ in 0..STARTERS {
            scope.spawn(|| {
                for _ in 0..STARTS {
                    let child = Command::new(system.join("PING.EXE"))
                        .args(["-n", "60", "127.0.0.1"])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn_alone();
                    if let Ok(child) = child {
                        ordinary.0.lock().unwrap().push(child);
                    }
                }
                finished.fetch_add(1, Ordering::AcqRel);
            });
        }
        let mut late = 0;
        while finished.load(Ordering::Acquire) < STARTERS {
            let mut child =
                ContainedChild::spawn(&system.join("whoami.exe"), &system, &environment).unwrap();
            let mut stdout = child.stdout.take().unwrap();
            let reader = std::thread::spawn(move || stdout.read_to_end(&mut Vec::new()));
            while child.try_wait().unwrap().is_none() {
                std::thread::sleep(Duration::from_millis(2));
            }
            let ended = Instant::now();
            while !reader.is_finished() && ended.elapsed() < Duration::from_secs(1) {
                std::thread::sleep(Duration::from_millis(2));
            }
            late += usize::from(!reader.is_finished());
        }
        late
    });
    assert_eq!(ordinary.0.lock().unwrap().len(), STARTERS * STARTS);
    assert_eq!(late, 0, "pipes stayed open after their child ended");
}
