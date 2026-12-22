"""How much threads speed things up: Vow's `parallel` loops against C with OpenMP.
Times only the loop, best of N runs. Usage: python bench/parallel.py [runs]"""
import os, shutil, subprocess, sys, tempfile
from pathlib import Path

here = Path(__file__).resolve().parent
runs = int(sys.argv[1]) if len(sys.argv) > 1 else 5
exe = ".exe" if os.name == "nt" else ""
vow = here.parent / "target/release" / ("vow" + exe)
gcc = shutil.which("gcc") or "C:/msys64/mingw64/bin/gcc.exe"
env = dict(os.environ, PATH=str(Path(gcc).parent) + os.pathsep + os.environ["PATH"])
cores = os.cpu_count()

def best(program, threads):
    e = dict(env, VOW_THREADS=str(threads), OMP_NUM_THREADS=str(threads))
    out = [subprocess.run([str(program)], env=e, capture_output=True, text=True, check=True).stdout.split() for _ in range(runs)]
    return out[0][0], min(int(o[1]) for o in out) / 1e9

with tempfile.TemporaryDirectory() as tmp:
    print(f"{'':12}{'':6}{'1 thread':>10}{f'{cores} threads':>12}{'speedup':>9}")
    for name in ["mandelbrot", "matmul"]:
        src, answers = here / f"par_{name}", set()
        v, c = Path(tmp, name + "_vow" + exe), Path(tmp, name + "_c" + exe)
        subprocess.run([str(vow), "build", f"{src}.vow", "-o", str(v)], check=True, env=env)
        subprocess.run([gcc, "-O2", "-fopenmp", f"{src}.c", "-o", str(c)], check=True, env=env)
        for lang, p in [("Vow", v), ("C", c)]:
            (a, one), (b, many) = best(p, 1), best(p, cores)
            answers |= {a, b}
            print(f"{name:12}{lang:6}{one:9.3f}s{many:11.3f}s{one / many:8.1f}x")
        assert len(answers) == 1, answers
