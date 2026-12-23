"""Times each benchmark in Vow, C and Rust. Builds in parallel, measures one at a time."""
import os, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

here = os.path.dirname(os.path.abspath(__file__))
vow = os.path.join(here, "..", "target", "release", "vow")
cc = os.environ.get("VOW_CC") or shutil.which("gcc") or "gcc"
names = ["nbody", "sieve", "matmul", "trees"]
runs = int(sys.argv[1]) if len(sys.argv) > 1 else 5

with tempfile.TemporaryDirectory() as tmp:
    def out(n, l): return os.path.join(tmp, f"{n}_{l}.exe")
    def src(n, l): return os.path.join(here, f"{n}.{l}")
    jobs = []
    for n in names:
        jobs.append([vow, "build", src(n, "vow"), "-o", out(n, "vow")])
        jobs.append([cc, "-O2", src(n, "c"), "-o", out(n, "c"), "-lm"])
        jobs.append(["rustc", "-Copt-level=3", src(n, "rs"), "-o", out(n, "rs")])
        jobs.append(["rustc", "-Copt-level=3", "-Coverflow-checks=on", src(n, "rs"), "-o", out(n, "rs_checked")])
    with ThreadPoolExecutor(4) as p:
        for r in p.map(lambda j: subprocess.run(j, capture_output=True, text=True), jobs):
            if r.returncode: sys.exit(r.stderr)
    langs = ["vow", "c", "rs", "rs_checked"]
    print(f"{'best of ' + str(runs):<12}{'Vow':>9}{'C':>9}{'Rust':>9}{'Rust+ovf':>10}   seconds")
    for n in names:
        best, answers = dict.fromkeys(langs, 1e9), set()
        for _ in range(runs):
            for l in langs:
                t = time.perf_counter()
                answers.add(subprocess.run([out(n, l)], capture_output=True, text=True, check=True).stdout.strip())
                best[l] = min(best[l], time.perf_counter() - t)
        if len(answers) != 1: sys.exit(f"{n}: programs disagree: {answers}")
        print(f"{n:<12}{best['vow']:>9.3f}{best['c']:>9.3f}{best['rs']:>9.3f}{best['rs_checked']:>10.3f}")
