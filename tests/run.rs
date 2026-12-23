//! Runs every program under tests/ and examples/.
//! pass: output must equal the .out file, with no leak or invalid free.
//! fail: must be rejected with the message on its first line.
//! panic: must compile, then stop with the message on its first line.
//! util/locked.vow: must only run with its password when built with --encrypt.
//! Set VOW_EXE to test another build of the compiler, and VOW_FLAGS to give it
//! more options, such as `--llvm`.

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
    let flags = std::env::var("VOW_FLAGS").unwrap_or_default();
    let mut c = Command::new(std::env::var("VOW_EXE").unwrap_or(env!("CARGO_BIN_EXE_vow").into())).args(flags.split_whitespace()).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = c.stdin.take().unwrap().write_all(input.as_bytes());
    c.wait_with_output().unwrap()
}

/// Runs the cases on a few threads. Several tests run at once, so three each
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

/// Programs of earlier versions, which have to keep working: docs/stability.md.
#[test]
fn stable() {
    passes("tests/stable/0.4");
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

#[test]
fn encrypted() {
    let dir = std::env::temp_dir().join(format!("vow-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("temp")).unwrap();
    let exe = dir.join(format!("locked{}", std::env::consts::EXE_SUFFIX));
    let start = |program: &std::path::Path, password: &str, args: &[&str]| {
        let mut c = Command::new(program);
        c.args(args).env("VAULT64_PASSWORD", password).env("TEMP", dir.join("temp")).env("TMPDIR", dir.join("temp"));
        let mut c = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _ = c.stdin.take().unwrap().write_all(b"typed");
        let o = c.wait_with_output().unwrap();
        (o.status.code(), String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string())
    };
    let vow = PathBuf::from(std::env::var("VOW_EXE").unwrap_or(env!("CARGO_BIN_EXE_vow").into()));
    let path = exe.to_str().unwrap();
    let built = start(&vow, "pässword", &["--track-memory", "--encrypt", "build", "tests/pass/util/locked.vow", "-o", path]);
    assert_eq!(built.0, Some(0), "{built:?}");

    // The right password: arguments, input, output and exit code all pass through.
    let (code, out, err) = start(&exe, "pässword", &["a b", "q\"é*"]);
    assert_eq!((code, out.as_str()), (Some(7), "a b|q\"é*|typed|\n"), "{err}");

    // The program cannot be read, changed, or run without the password.
    let bytes = std::fs::read(&exe).unwrap();
    assert!(!bytes.windows(21).any(|w| w == b"only-with-a-password!"));
    let (code, out, err) = start(&exe, "wrong", &[]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.contains("Wrong password"), "{err}");
    let mut edited = bytes.clone();
    let at = bytes.len() - 5000;
    edited[at] ^= 1;
    let other = dir.join(format!("edited{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(&exe, &other).unwrap();
    std::fs::write(&other, edited).unwrap();
    let (code, out, err) = start(&other, "pässword", &[]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.contains("changed"), "{err}");

    // Without a terminal or a password there is nothing to ask.
    let (code, _, err) = start(&exe, "", &[]);
    assert!(code == Some(1) && err.contains("VAULT64_PASSWORD"), "{err}");

    let (code, _, err) = start(&vow, "", &["--encrypt", "run", "tests/pass/util/locked.vow"]);
    assert!(code == Some(1) && err.contains("only works with `build`"), "{err}");

    // Nothing is left behind, neither the running copy nor the building steps.
    assert_eq!(std::fs::read_dir(dir.join("temp")).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Loads a real library; see util/native.c.
#[test]
fn libraries() {
    let dir = std::env::temp_dir().join(format!("vow-native-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dll = dir.join(if cfg!(windows) { "native é.dll" } else { "native é.so" });
    let plain = dir.join("native.tmp");
    let cc = std::env::var("VOW_CC").unwrap_or("gcc".into());
    assert!(Command::new(cc).args(["-shared", "-O1", "-fPIC", "tests/pass/util/native.c", "-o"]).arg(&plain).status().unwrap().success());
    std::fs::rename(&plain, &dll).unwrap();
    let o = vow(&["--track-memory", "run", "tests/pass/util/native.vow", dll.to_str().unwrap(), "tests/run.rs"], "");
    let (out, err) = (String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string());
    assert!(o.status.success(), "{out}\n{err}");
    let want = std::fs::read_to_string("tests/pass/util/native.out").unwrap().replace("\r\n", "\n");
    if cfg!(windows) {
        assert_eq!(out, want);
        let o = vow(&["--track-memory", "run", "tests/pass/util/windows.vow"], "");
        assert_eq!(String::from_utf8_lossy(&o.stdout), "true 8 true\ntrue\nfalse\n", "{}", String::from_utf8_lossy(&o.stderr));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
