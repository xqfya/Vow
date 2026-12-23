mod ast;
mod borrow;
mod check;
mod codegen;
mod lexer;
mod parser;

use lexer::{Diag, Span, StrTok, Tok, Token};
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

const USAGE: &str = "\
Vow 0.4.0 (stage 0 compiler, in Rust)

  vow run <file.vow> [args]     build and run
  vow build <file.vow> [-o out] build an executable
  vow check <file.vow>          report errors only
  vow emit-c <file.vow>         print the generated C

options (before the file):
  --debug          faster builds, slower programs
  --track-memory   report leaks and invalid frees when the program ends
  --window         no console window, for programs that open their own
  --encrypt        build a program that asks for a password before it runs

Vow needs GCC or Clang. Set VOW_CC to choose one.";

/// Library files the compiler itself builds from, for `--encrypt`.
const OWN: &str = "<vow>/";
const OWN_FILES: &[(&str, &str)] = &[
    ("crypto.vow", include_str!("../lib/crypto.vow")),
    ("ffi.vow", include_str!("../lib/ffi.vow")),
    ("files.vow", include_str!("../lib/files.vow")),
    ("json.vow", include_str!("../lib/json.vow")),
    ("locked.vow", include_str!("../lib/locked.vow")),
    ("secret.vow", include_str!("../lib/secret.vow")),
    ("sha1.vow", include_str!("../lib/sha1.vow")),
    ("system.vow", include_str!("../lib/system.vow")),
    ("unicode.vow", include_str!("../lib/unicode.vow")),
    ("vault64.vow", include_str!("../lib/vault64.vow")),
    ("window.vow", include_str!("../lib/window.vow")),
    ("zip.vow", include_str!("../lib/zip.vow")),
    ("nfc.txt", include_str!("../lib/nfc.txt")),
];

fn read_source(path: &str) -> Option<Vec<u8>> {
    match path.strip_prefix(OWN) {
        Some(name) => OWN_FILES.iter().find(|f| f.0 == name).map(|f| f.1.into()),
        None => std::fs::read(path).ok(),
    }
}

struct Source {
    path: String,
    text: String,
}

fn line_col(text: &str, pos: usize) -> (usize, usize) {
    let before = &text.as_bytes()[..pos.min(text.len())];
    let line = before.iter().filter(|b| **b == b'\n').count() + 1;
    let start = before.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    (line, String::from_utf8_lossy(&before[start..]).chars().count() + 1)
}

fn report(srcs: &[Source], d: &Diag) {
    let s = &srcs[d.span.file];
    let (line, col) = line_col(&s.text, d.span.start);
    let text = s.text.lines().nth(line - 1).unwrap_or("");
    let width = d.span.end.saturating_sub(d.span.start).clamp(1, (text.chars().count() + 1).saturating_sub(col - 1).max(1));
    let pad = " ".repeat(line.to_string().len());
    let indent: String = text.chars().take(col - 1).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
    eprintln!("error: {}", d.msg);
    eprintln!("{pad}--> {}:{line}:{col}", s.path);
    eprintln!("{pad} |\n{line} | {text}\n{pad} | {indent}{}", "^".repeat(width));
    if let Some(h) = &d.help {
        eprintln!("{pad} = help: {h}");
    }
    eprintln!();
}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("error: {msg}");
    exit(1)
}

/// `path` relative to the folder of the file `from`, always with `/`.
fn beside(from: &str, path: &str) -> String {
    let dir = &from[..from.rfind(['/', '\\']).map_or(0, |i| i + 1)];
    let full = format!("{dir}{path}");
    let mut out: Vec<&str> = Vec::new();
    for part in full.split(['/', '\\']) {
        match part {
            "." => {}
            ".." if out.last().is_some_and(|l| *l != ".." && !l.is_empty()) => {
                out.pop();
            }
            p => out.push(p),
        }
    }
    out.join("/")
}

/// Replaces `embed("path")` with that file's contents, as a string literal.
fn embed(toks: Vec<Token>, path: &str) -> Result<Vec<Token>, Diag> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if let [Token { tok: Tok::Ident(w), span, nl }, Token { tok: Tok::P("("), .. }, Token { tok: Tok::Str(s), .. }, Token { tok: Tok::P(")"), span: end, .. }, ..] = &toks[i..] {
            if let ("embed", [StrTok::Lit(p)]) = (w.as_str(), s.as_slice()) {
                let p = beside(path, &String::from_utf8_lossy(p));
                let span = span.to(*end);
                stay_inside(path, &p, span)?;
                let Some(data) = read_source(&p) else { return lexer::err(span, format!("cannot find {p}")) };
                out.push(Token { tok: Tok::Str(vec![StrTok::Lit(data)]), span, nl: *nl });
                i += 4;
                continue;
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    Ok(out)
}

/// A package may only read its own files, whoever builds it.
fn stay_inside(from: &str, file: &str, span: Span) -> Result<(), Diag> {
    let parts: Vec<&str> = from.split('/').collect();
    let Some(i) = (1..parts.len().saturating_sub(1)).rev().find(|i| parts[i - 1] == "packages") else { return Ok(()) };
    let home = parts[..=i].join("/") + "/";
    if file.starts_with(&home) {
        return Ok(());
    }
    lexer::err(span, "a package cannot use files outside its own folder")
}

/// Finds what `import "name"` in the file `from` means:
///   std:json        a part of the standard library
///   pkg:shapes      packages/shapes/shapes.vow, here or in a folder above
///   pkg:shapes/x    another file of that package
fn find_import(from: &str, name: &str, span: Span) -> Result<String, Diag> {
    let file = if name.ends_with(".vow") { name.to_string() } else { format!("{name}.vow") };
    if let Some(n) = name.strip_prefix("std:") {
        let f = &file[4..];
        if OWN_FILES.iter().any(|o| o.0 == f) {
            return Ok(format!("{OWN}{f}"));
        }
        return lexer::err_help(span, format!("the standard library has no `{n}`"), "it has: crypto, ffi, files, json, secret, sha1, system, unicode, vault64, window, zip");
    }
    if let Some(n) = name.strip_prefix("pkg:") {
        let rest = if name.contains('/') { file[4..].to_string() } else { format!("{n}/{}", &file[4..]) };
        for up in 0..40 {
            let f = beside(from, &format!("{}packages/{rest}", "../".repeat(up)));
            if Path::new(&f).is_file() {
                return Ok(f);
            }
        }
        return lexer::err_help(span, format!("cannot find the package file `{rest}`"), "add the package first: vow add <address>");
    }
    let f = beside(from, name);
    stay_inside(from, &f, span)?;
    if !f.starts_with(OWN) && !Path::new(&f).is_file() {
        return lexer::err(span, format!("cannot find {f}"));
    }
    Ok(f)
}

/// Loads a file and everything it imports, each file once.
fn load(path: &str, srcs: &mut Vec<Source>, items: &mut Vec<ast::Item>) -> Result<(), Diag> {
    if srcs.iter().any(|s| s.path == path) {
        return Ok(());
    }
    let text = read_source(path).and_then(|b| String::from_utf8(b).ok()).unwrap_or_else(|| fail(format!("cannot read {path}")));
    let text = text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text);
    let file = srcs.len();
    srcs.push(Source { path: path.into(), text: text.clone() });
    let toks = embed(lexer::lex(&text, file, 0, text.len())?, path)?;
    for it in parser::parse(&text, toks)? {
        if let ast::Item::Import(p, span) = &it {
            let p = find_import(path, p, *span)?;
            load(&p, srcs, items)?;
        }
        items.push(it);
    }
    Ok(())
}

fn compile(path: &str, need_main: bool) -> String {
    let prelude = include_str!("../lib/prelude.vow");
    let mut srcs = vec![Source { path: "<prelude>".into(), text: prelude.into() }];
    let stop = |srcs: &[Source], errs: &[Diag]| -> ! {
        errs.iter().for_each(|d| report(srcs, d));
        eprintln!("{} error(s)", errs.len());
        exit(1)
    };
    let mut items = lexer::lex(prelude, 0, 0, prelude.len()).and_then(|t| parser::parse(prelude, t)).unwrap_or_else(|d| stop(&srcs, &[d]));
    if let Err(d) = load(&beside("", path), &mut srcs, &mut items) {
        stop(&srcs, &[d]);
    }
    let mut c = check::Checker::default();
    let mut errs = c.declare(items);
    if !errs.is_empty() {
        stop(&srcs, &errs);
    }
    let main = c.roots(|f| f > 0).unwrap_or_else(|d| stop(&srcs, &[d]));
    // Generic functions are checked as written, for any type they allow.
    c.general = true;
    let mut broken = Vec::new();
    for d in c.generic_fns() {
        let targs = d.generics.iter().map(|g| check::Ty::Param(g.clone())).collect();
        if let Err(e) = c.check_decl(d.clone(), targs, 0).and_then(|f| borrow::check(&mut c, &f)) {
            broken.push(d.id);
            errs.push(e);
        }
    }
    c.general = false;
    let mut fns = Vec::new();
    let mut bad = 0;
    // Checking a function may request more generic instances.
    while fns.len() + bad < c.insts.len() {
        let i = fns.len() + bad;
        if broken.contains(&c.insts[i].0.id) {
            bad += 1;
            continue;
        }
        let r = c.check_fn(i).and_then(|f| borrow::check(&mut c, &f).map(|_| f));
        match r {
            Ok(f) => fns.push(f),
            Err(mut d) => {
                bad += 1;
                // Errors inside library generics are the caller's to fix.
                let (decl, targs, from) = &c.insts[i];
                if d.span.file == 0 && from.file != 0 {
                    let t: Vec<_> = targs.iter().map(|t| t.to_string()).collect();
                    d = Diag { span: *from, msg: format!("`{}` cannot be used with {}: {}", decl.name, t.join(", "), d.msg), help: None };
                }
                errs.push(d);
            }
        }
    }
    if !errs.is_empty() {
        errs.sort_by_key(|d| (d.span.file, d.span.start));
        errs.dedup_by(|a, b| a.span == b.span && a.msg == b.msg);
        stop(&srcs, &errs);
    }
    match main {
        None if need_main => fail(format!("{} has no `main` function\n  = help: add `vow main() uses Console {{ ... }}`", beside("", path))),
        Some(m) => {
            let f = &fns[m];
            let ok = f.ret == check::Ty::Unit || matches!(&f.ret, check::Ty::Adt(n, a) if n == "Result" && a[0] == check::Ty::Unit && a[1] == check::Ty::Str);
            if !ok {
                let d = lexer::err_help::<()>(f.decl.span, "`main` has an unsupported return type", "return nothing, or `Result<Unit, String>`");
                stop(&srcs, &[d.unwrap_err()]);
            }
        }
        _ => {}
    }
    let loc = |s: Span| {
        let f = &srcs[s.file];
        let (l, c) = line_col(&f.text, s.start);
        format!("{}:{l}:{c}", f.path)
    };
    codegen::generate(&mut c, &fns, main, &loc)
}

fn find_cc() -> PathBuf {
    if let Some(c) = std::env::var_os("VOW_CC") {
        return c.into();
    }
    let exe = std::env::consts::EXE_SUFFIX;
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if cfg!(windows) {
        dirs.extend([r"C:\msys64\ucrt64\bin", r"C:\msys64\mingw64\bin"].map(PathBuf::from));
    }
    for n in ["gcc", "clang", "cc"] {
        for d in &dirs {
            let p = d.join(format!("{n}{exe}"));
            if p.is_file() {
                return p;
            }
        }
    }
    fail("no C compiler found\n  = help: install GCC or Clang, or set VOW_CC to its path")
}

/// The libraries named by `extern "name" vow`.
fn links(c: &str) -> impl Iterator<Item = &str> {
    c.lines().filter_map(|l| l.strip_prefix("/* vow-link: ")?.strip_suffix(" */"))
}

fn build(c: &str, out: &Path, debug: bool, track: bool, window: bool) {
    let tmp = out.with_extension(format!("{}.vow.c", std::process::id()));
    std::fs::write(&tmp, c).unwrap_or_else(|e| fail(format!("cannot write {}: {e}", tmp.display())));
    let cc = find_cc();
    let mut cmd = Command::new(&cc);
    cmd.args(["-std=gnu11", "-w", "-pthread", "-fno-math-errno", "-ffp-contract=off", if debug { "-O0" } else { "-O2" }]);
    if track {
        cmd.arg("-DVOW_TRACK");
    }
    if cfg!(windows) {
        cmd.args(["-static", "-Wl,--stack,67108864"]);
    }
    // C pointers may look at the same memory as different types.
    if c.contains("\n#define VOW_RAW\n") {
        cmd.arg("-fno-strict-aliasing");
    }
    cmd.arg(&tmp).arg("-o").arg(out).arg("-lm");
    for l in links(c) {
        // A path names a file; anything else is a library to look for.
        if l.contains(['/', '.']) {
            cmd.arg(l);
        } else if cfg!(windows) {
            cmd.arg("-Wl,-Bdynamic").arg(format!("-l{l}")).arg("-Wl,-Bstatic");
        } else {
            cmd.arg(format!("-l{l}"));
        }
    }
    if !cfg!(windows) && c.contains("native_open") {
        cmd.arg("-ldl");
    }
    if cfg!(windows) && window {
        cmd.arg("-mwindows");
    }
    if cfg!(windows) && c.contains("#define VOW_SYSTEM") {
        cmd.args(["-lwinhttp", "-lgdiplus", "-lgdi32", "-luser32", "-lshell32", "-lcrypt32", "-lole32"]);
    }
    // MinGW's compiler needs its own folder on PATH to find its DLLs.
    if let Some(d) = cc.parent().filter(|d| d.is_absolute()) {
        let mut p = vec![d.to_path_buf()];
        p.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
        cmd.env("PATH", std::env::join_paths(p).unwrap());
    }
    let r = cmd.output();
    let _ = std::fs::remove_file(&tmp);
    match r {
        Err(e) => fail(format!("cannot run {}: {e}", cc.display())),
        Ok(o) if !o.status.success() => fail(format!("the C compiler rejected Vow's output; this is a bug in Vow\n{}", String::from_utf8_lossy(&o.stderr))),
        _ => {}
    }
}

/// Builds a program that holds `c`'s program encrypted; see lib/locked.vow.
fn build_locked(c: &str, out: &Path, debug: bool, track: bool, window: bool) {
    let part = |n: &str| out.with_extension(format!("{}.{n}{}", std::process::id(), std::env::consts::EXE_SUFFIX));
    let (plain, lock) = (part("plain"), part("lock"));
    build(c, &plain, debug, track, window);
    build(&compile(&format!("{OWN}locked.vow"), true), &lock, false, track, false);
    let r = Command::new(&lock).arg(&plain).arg(out).status();
    let _ = std::fs::remove_file(&plain);
    let _ = std::fs::remove_file(&lock);
    if !r.is_ok_and(|s| s.success()) {
        fail("the program was not encrypted");
    }
}

fn main() {
    // Deeply nested programs recurse deeply, so use a roomy stack.
    let t = std::thread::Builder::new().stack_size(256 << 20).spawn(cli).unwrap();
    if t.join().is_err() {
        exit(70);
    }
}

fn cli() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().cloned();
    let mut flag = |n: &str| {
        let end = args.iter().position(|a| a.ends_with(".vow")).unwrap_or(args.len());
        let i = args[..end].iter().position(|a| a == n);
        i.map(|i| args.remove(i)).is_some()
    };
    if matches!(first.as_deref(), Some("lsp" | "new" | "add" | "remove" | "install" | "update" | "debug")) {
        fail("that command is in the self-hosted compiler\n  = help: build that one first: vow build compiler/main.vow -o vow.exe");
    }
    if flag("--llvm") || flag("emit-llvm") {
        fail("the LLVM backend is in the self-hosted compiler\n  = help: build that one first: vow build compiler/main.vow -o vow.exe");
    }
    let (debug, track, window, encrypt) = (flag("--debug"), flag("--track-memory"), flag("--window"), flag("--encrypt"));
    let (Some(cmd), Some(file)) = (args.first(), args.get(1)) else {
        println!("{USAGE}");
        exit(if args.is_empty() { 0 } else { 2 });
    };
    let file = file.as_str();
    if encrypt && cmd != "build" {
        fail("`--encrypt` only works with `build`");
    }
    match cmd.as_str() {
        "check" => {
            compile(file, false);
            println!("ok");
        }
        "emit-c" => println!("{}", compile(file, true)),
        "build" => {
            let out = match args.get(2).map(String::as_str) {
                Some("-o") => PathBuf::from(args.get(3).unwrap_or_else(|| fail("`-o` needs a path"))),
                Some(a) => fail(format!("unexpected argument `{a}`")),
                None => Path::new(file).with_extension(std::env::consts::EXE_EXTENSION),
            };
            let make = if encrypt { build_locked } else { build };
            make(&compile(file, true), &out, debug, track, window);
            println!("built {}{}", out.display(), if encrypt { " (encrypted)" } else { "" });
        }
        "run" => {
            let c = compile(file, true);
            let out = std::env::temp_dir().join(format!("vow-{}{}", std::process::id(), std::env::consts::EXE_SUFFIX));
            build(&c, &out, debug, track, window);
            let r = Command::new(&out).args(&args[2..]).status();
            let _ = std::fs::remove_file(&out);
            match r {
                Ok(s) => exit(s.code().unwrap_or(1)),
                Err(e) => fail(format!("cannot run the program: {e}")),
            }
        }
        _ => {
            eprintln!("{USAGE}");
            exit(2);
        }
    }
}
