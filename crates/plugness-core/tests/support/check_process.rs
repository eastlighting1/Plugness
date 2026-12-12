//! Trusted executable fixture; never a production sandbox.
use std::{
    io::{self, Write},
    thread,
    time::Duration,
};
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.first().map(String::as_str) {
        Some("echo") => {
            print!("{}", serde_json::to_string(&args[1..]).unwrap());
            eprint!("stderr");
        }
        Some("exit") => std::process::exit(args[1].parse().unwrap()),
        Some("sleep") => thread::sleep(Duration::from_secs(30)),
        Some("sleep600") => thread::sleep(Duration::from_secs(600)),
        Some("overflow") => {
            let _ = io::stdout().write_all(&vec![b'x'; 65537]);
        }
        Some("env") => {
            print!(
                "{}",
                std::env::var("PLUGNESS_TEST_SECRET").unwrap_or_else(|_| "absent".into())
            );
        }
        _ => std::process::exit(2),
    }
}
