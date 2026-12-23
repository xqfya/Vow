"""Times Vow's two backends against C. Builds in parallel, measures one at a time.

usage: python bench/llvm.py <self-hosted vow> [runs]"""
import os, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

here = os.path.dirname(os.path.abspath(__file__))
vow = os.path.abspath(sys.argv[1])
runs = int(sys.argv[2]) if len(sys.argv) > 2 else 5
cc = os.environ.get("VOW_CC") or shutil.which("gcc") or "gcc"
ways = {
    "Vow, C":      [vow, "build"],
    "Vow, LLVM":   [vow, "--llvm", "build"],
    "LLVM tuned":  [vow, "--llvm", "--cpu", "native", "--fast-math", "build"],
    "C -O2":       [cc, "-O2"],
    "C tuned":     [cc, "-O3", "-march=native", "-ffast-math"],
}
with tempfile.TemporaryDirectory() as tmp:
    def out(n, w): return os.path.join(tmp, f"{n}_{w}.exe".replace(" ", "").replace(",", ""))
    names = ["tensor", "matmul", "nbody", "sieve", "trees"]
    jobs = [c + [os.path.join(here, n + (".vow" if c[0] == vow else ".c")), "-o", out(n, w)] + ([] if c[0] == vow else ["-lm"]) for n in names for w, c in ways.items()]
    with ThreadPoolExecutor(4) as p:
        for r in p.map(lambda j: subprocess.run(j, capture_output=True, text=True), jobs):
            if r.returncode: sys.exit(r.stderr)
    print(f"{'best of ' + str(runs):<12}" + "".join(f"{w:>12}" for w in ways) + "   seconds")
    for n in names:
        best, answers = dict.fromkeys(ways, 1e9), {}
        for _ in range(runs):
            for w in ways:
                t = time.perf_counter()
                answers[w] = subprocess.run([out(n, w)], capture_output=True, text=True, check=True).stdout.strip()
                best[w] = min(best[w], time.perf_counter() - t)
        # Tuned programs may round differently.
        if len({a for w, a in answers.items() if "tuned" not in w}) != 1: sys.exit(f"{n}: programs disagree: {answers}")
        print(f"{n:<12}" + "".join(f"{b:>12.3f}" for b in best.values()) + ("" if len(set(answers.values())) == 1 else "   tuned rounds differently"))
