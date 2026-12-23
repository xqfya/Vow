"""Proves the Vow-written compiler equals the Rust one, and rebuilds itself.

stage1 is compiler/main.vow built by the Rust compiler. Then, side by side:
  - stage1 must print exactly what the Rust compiler prints (C code, errors and
    exit codes) for every program in the repository, the compiler included
  - the whole test suite must pass when stage1 does the compiling
  - the compiler must compile itself with no leak or invalid free
  - the same must hold when it compiles through LLVM, if that is installed
  - stage2, the compiler built by stage1, must emit the same C for the compiler
    as stage1 does, so building again could never change anything
stage2 is built without optimisation: it is faster, and covers both settings.

usage: python tests/selfhost.py [-o path]    -o keeps stage1, ready to use
"""
import glob, os, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
exe = ".exe" if os.name == "nt" else ""
stage0 = os.path.abspath("target/release/vow" + exe)
main = "compiler/main.vow"

def run(*cmd):
    r = subprocess.run(cmd, capture_output=True, timeout=60)
    return r.returncode, r.stdout.replace(b"\r\n", b"\n"), r.stderr.replace(b"\r\n", b"\n")

def must(*cmd):
    t = time.perf_counter()
    code, out, err = run(*cmd)
    if code: sys.exit(f"{' '.join(cmd)}\nexit {code}\n{(out + err).decode(errors='replace')[:3000]}")
    return out, time.perf_counter() - t

files = [f.replace("\\", "/") for d in ("tests/pass", "tests/fail", "tests/panic", "examples", "bench", "tools") for f in sorted(glob.glob(d + "/*.vow"))] + ["tests/pass/util/native.vow", "tests/pass/util/windows.vow", "tests/libs.vow", "lib/locked.vow", main]

def compare(f, stage1):
    a, b = run(stage0, "emit-c", f), run(stage1, "emit-c", f)
    for what, x, y in zip(("exit code", "output", "errors"), a, b):
        if x == y: continue
        if isinstance(x, int): return f"{f}: {what} {x} != {y}\n{b[2].decode(errors='replace')[:600]}"
        xs, ys = x.decode(errors="replace").split("\n"), y.decode(errors="replace").split("\n")
        i = next((i for i, (p, q) in enumerate(zip(xs, ys)) if p != q), min(len(xs), len(ys)))
        return f"{f}: {what} line {i + 1}\n  rust: {xs[i][:300] if i < len(xs) else '<end>'}\n  vow:  {ys[i][:300] if i < len(ys) else '<end>'}"

def same_output(stage1):
    with ThreadPoolExecutor(3) as p:
        bad = [r for r in p.map(lambda f: compare(f, stage1), files) if r]
    if bad: return f"{len(bad)} of {len(files)} differ\n" + "\n".join(bad[:12]), None
    return None, f"identical C and errors for all {len(files)} programs"

def suite(stage1, flags=""):
    r = subprocess.run(["cargo", "test", "--release"], capture_output=True, text=True, env={**os.environ, "VOW_EXE": stage1, "VOW_FLAGS": flags})
    return (r.stdout[-3000:], None) if r.returncode else (None, f"test suite passes with the Vow compiler {flags}".strip())

def through_llvm(stage1, native):
    """The compiler, compiled by LLVM without a leak, must write the same IR."""
    code, _, err = run(stage1, "--llvm", "--debug", "--track-memory", "build", main, "-o", native)
    if b"were not found" in err: return None, "LLVM is not installed, so its backend was NOT tested"
    if code: return err.decode(errors="replace")[:2000], None
    a, b = run(stage1, "emit-llvm", main), run(native, "emit-llvm", main)
    if a != b: return f"the LLVM-built compiler differs: {b[2].decode(errors='replace')[:600]}", None
    bad, good = suite(stage1, "--llvm")
    return bad, good and f"LLVM: rebuilds the compiler with the same {len(a[1]):,} bytes of IR, and the {good}"

def fixed_point(stage1, stage2):
    must(stage1, "--debug", "build", main, "-o", stage2)
    a, b = must(stage1, "emit-c", main)[0], must(stage2, "emit-c", main)[0]
    return ("stage2 output differs", None) if a != b else (None, f"fixed point: stage2 emits the same {len(a):,} bytes as stage1")

def memory(tracked):
    code, _, err = run(tracked, "emit-c", main)
    return (err.decode(errors="replace")[:1000], None) if code else (None, "no leaks or invalid frees while compiling itself")

with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(4) as pool:
    begin = time.perf_counter()
    stage1, stage2, tracked = (os.path.join(tmp, n + exe) for n in ("stage1", "stage2", "tracked"))
    tr = pool.submit(must, stage0, "--debug", "--track-memory", "build", main, "-o", tracked)
    _, t = must(stage0, "build", main, "-o", stage1)
    print(f"stage1 built by the Rust compiler ({t:.1f}s)", flush=True)
    tr.result()
    jobs = [pool.submit(same_output, stage1), pool.submit(suite, stage1), pool.submit(fixed_point, stage1, stage2), pool.submit(memory, tracked)]
    failed = False
    for j in jobs:
        bad, good = j.result()
        print(f"FAILED: {bad}" if bad else good, flush=True)
        failed |= bool(bad)
    # Not alongside the first suite: both write the same scratch files.
    bad, good = through_llvm(stage1, os.path.join(tmp, "native" + exe))
    print(f"FAILED: {bad}" if bad else good, flush=True)
    failed |= bool(bad)
    if failed: sys.exit(1)
    if "-o" in sys.argv: shutil.copy(stage1, sys.argv[sys.argv.index("-o") + 1])
    print(f"all good ({time.perf_counter() - begin:.0f}s)")
