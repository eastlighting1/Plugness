use plugness_core::apply_lock;
use std::{
    io::{self, BufRead, Write},
    path::Path,
};

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 3 || !["hold", "probe"].iter().any(|action| args[2] == *action) {
        std::process::exit(2);
    }
    let _guard = match apply_lock::acquire(Path::new(&args[1])) {
        Ok(guard) => guard,
        Err(apply_lock::Error::Busy) => std::process::exit(10),
        Err(error) => {
            eprintln!("{error:?}");
            std::process::exit(1);
        }
    };
    if args[2] == "hold" {
        println!("ready");
        io::stdout().flush().unwrap();
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line).unwrap();
    }
}
