//! Reproducible fallback runner. A watchdog independently bounds one input.
use plugness_fuzz_checks::{TARGETS, check};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
fn files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        for e in entries {
            let p = e.unwrap().path();
            if p.is_file() {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}
fn record(root: &Path, target: &str, bytes: &[u8]) -> PathBuf {
    let hash = format!("{:x}", Sha256::digest(bytes));
    let dir = root.join("regressions").join(target);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{}.bin", &hash[..12]));
    fs::write(&path, bytes).unwrap();
    path
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let target = args.get(1).expect("target | all | redos");
    if target == "redos" {
        redos();
        return;
    }
    if target == "shell-lines" {
        use std::io::{self, BufRead};
        let shell = args.get(2).unwrap();
        for line in io::stdin().lock().lines() {
            let text: String = serde_json::from_str(&line.unwrap()).unwrap();
            let parsed = match shell.as_str() {
                "posix" => plugness_ir::shell_command::parse(&text),
                "powershell" => plugness_ir::shell_command::parse_powershell(&text),
                _ => panic!("shell"),
            };
            println!("{}", serde_json::to_string(&parsed.ok()).unwrap());
        }
        return;
    }
    if target == "one" {
        let t = args.get(2).unwrap();
        check(t, &fs::read(args.get(3).unwrap()).unwrap());
        return;
    }
    let seconds: u64 = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(0);
    let targets: Vec<&str> = if target == "all" {
        TARGETS.to_vec()
    } else {
        assert!(TARGETS.contains(&target.as_str()));
        vec![target]
    };
    let began = Instant::now();
    let active = Arc::new(AtomicU64::new(0));
    let state = Arc::new(Mutex::new((String::new(), Vec::<u8>::new())));
    let (watch, crash, where_root) = (active.clone(), state.clone(), root.clone());
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(50));
            let started = watch.load(Ordering::SeqCst);
            let deadline = {
                let guard = crash.lock().unwrap();
                if guard.0 == "fuzz_turtle" || guard.0.starts_with("fuzz_onto_") {
                    5000
                } else {
                    10000
                }
            };
            if started != 0 && began.elapsed().as_millis() as u64 + 1 >= started + deadline {
                let guard = crash.lock().unwrap();
                let (target, bytes) = &*guard;
                let p = record(&where_root, target, bytes);
                eprintln!("input watchdog: {}", p.display());
                std::process::exit(124);
            }
        }
    });
    for target in targets {
        let mut corpus = files(&root.join("corpus").join(target));
        corpus.extend(files(&root.join("regressions").join(target)));
        assert!(!corpus.is_empty(), "empty corpus {target}");
        let seeds: Vec<_> = corpus.iter().map(|p| fs::read(p).unwrap()).collect();
        let mut count = 0u64;
        let run = |bytes: &[u8]| {
            *state.lock().unwrap() = (target.into(), bytes.to_vec());
            active.store(began.elapsed().as_millis() as u64 + 1, Ordering::SeqCst);
            let result = std::panic::catch_unwind(|| check(target, bytes));
            active.store(0, Ordering::SeqCst);
            if result.is_err() {
                let p = record(&root, target, bytes);
                eprintln!("invariant failed: {}", p.display());
                std::process::exit(1);
            }
        };
        for bytes in &seeds {
            run(bytes);
            count += 1;
        }
        let mutation_start = Instant::now();
        let mut rng = 0x6d365f66757a7a_u64;
        let next = |r: &mut u64| {
            *r ^= *r << 13;
            *r ^= *r >> 7;
            *r ^= *r << 17;
            *r
        };
        while mutation_start.elapsed() < Duration::from_secs(seconds) {
            let mut bytes = seeds[next(&mut rng) as usize % seeds.len()].clone();
            for _ in 0..1 + next(&mut rng) % 8 {
                match next(&mut rng) % 4 {
                    0 if !bytes.is_empty() => {
                        let i = next(&mut rng) as usize % bytes.len();
                        bytes[i] = next(&mut rng) as u8;
                    }
                    1 if !bytes.is_empty() => {
                        let i = next(&mut rng) as usize % bytes.len();
                        bytes.truncate(i);
                    }
                    2 if bytes.len() < 4_194_306 => {
                        let i = next(&mut rng) as usize % (bytes.len() + 1);
                        bytes.insert(i, next(&mut rng) as u8);
                    }
                    _ => bytes.reverse(),
                }
            }
            run(&bytes);
            count += 1;
        }
        println!(
            "{}",
            serde_json::json!({"target":target,"corpus":seeds.len(),"inputs":count,"mutation_seconds":seconds,"passed":true})
        );
    }
}
fn redos() {
    let text = format!("{}!", "a".repeat(1_048_576));
    let mut patterns = Vec::new();
    for n in 1..=10 {
        for p in [
            format!("(a{{1,{n}}})+$"),
            format!("(a|aa){{{n},}}$"),
            format!("(a+)+b{{{n}}}"),
            format!("(a*)*b{{{n}}}"),
            format!("(a|a?a){{{n},}}$"),
        ] {
            patterns.push(p);
        }
    }
    assert_eq!(patterns.len(), 50);
    for p in &patterns {
        assert!(plugness_ir::pattern::valid_regex(p));
        let r = regex::Regex::new(p).unwrap();
        let start = Instant::now();
        let _ = r.is_match(&text);
        assert!(start.elapsed() < Duration::from_secs(2), "regex ReDoS {p}");
    }
    for n in 1..=50 {
        let p = format!("{}b", "*a".repeat(n));
        let start = Instant::now();
        assert!(!plugness_ir::policy_condition::glob_match(&p, &text));
        assert!(start.elapsed() < Duration::from_secs(2), "glob ReDoS {n}");
    }
    println!(
        "{}",
        serde_json::json!({"regex_patterns":50,"glob_patterns":50,"adversarial_bytes":text.len(),"passed":true})
    );
}
