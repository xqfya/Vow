//! Runs every program under tests/ and examples/.
//! pass: output must equal the .out file, with no leak or invalid free.
//! fail: must be rejected with the message on its first line.
//! panic: must compile, then stop with the message on its first line.
//! Set VOW_EXE to test another build of the compiler.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn files(dir: &str) -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "vow")).collect();
    v.sort();
    assert!(!v.is_empty());
    v
}

fn vow(args: &[&str], input: &str) -> Output {
    let mut c = Command::new(std::env::var("VOW_EXE").unwrap_or(env!("CARGO_BIN_EXE_vow").into())).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = c.stdin.take().unwrap().write_all(input.as_bytes());
    c.wait_with_output().unwrap()
}

/// Runs the cases on a few threads. Four tests run at once, so three each
/// keeps the total near the core count of an ordinary machine.
fn each(dir: &str, f: impl Fn(&str, &PathBuf) -> Result<(), String> + Sync) {
    let all = files(dir);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let bad = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                while let Some(p) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    if let Err(e) = f(p.to_str().unwrap(), p) {
                        bad.lock().unwrap().push(format!("{}: {e}", p.display()));
                    }
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

fn passes(dir: &str) {
    each(dir, |s, p| {
        let o = vow(&["--track-memory", "run", s], "typed\r\nlast");
        let out = String::from_utf8_lossy(&o.stdout).to_string();
        if !o.status.success() {
            return Err(format!("{out}\n{}", String::from_utf8_lossy(&o.stderr)));
        }
        let gold = p.with_extension("out");
        if std::env::var_os("VOW_BLESS").is_some() {
            std::fs::write(&gold, &out).unwrap();
        }
        let want = std::fs::read_to_string(&gold).map_err(|e| e.to_string())?.replace("\r\n", "\n");
        if out == want { Ok(()) } else { Err(format!("expected:\n{want}\ngot:\n{out}")) }
    });
}

#[test]
fn pass() {
    passes("tests/pass");
    let _ = std::fs::remove_file("vow_test.tmp");
}

#[test]
fn examples() {
    passes("examples");
}

fn stops(dir: &str, args: &[&str], tag: &str, code: i32) {
    each(dir, |s, p| {
        let src = std::fs::read_to_string(p).unwrap();
        let want = src.lines().next().unwrap().strip_prefix(tag).unwrap().trim().to_string();
        let o = vow(&[args, &[s]].concat(), "");
        let e = String::from_utf8_lossy(&o.stderr).to_string();
        if o.status.code() == Some(code) && e.contains(&want) { Ok(()) } else { Err(format!("wanted `{want}`, got {:?}:\n{e}", o.status.code())) }
    });
}

#[test]
fn fail() {
    stops("tests/fail", &["check"], "// error:", 1);
}

#[test]
fn panic() {
    stops("tests/panic", &["run"], "// panic:", 101);
}
