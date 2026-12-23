"""Runs every program in docs/ and compares what it prints with the text there.

usage: python tests/docs.py [vow] [--freeze VERSION]

--freeze saves the guide's programs in tests/stable, where they have to keep
working in every later version. See docs/stability.md.
"""
import glob, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

root = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
args = sys.argv[1:]
freeze = args.pop(args.index("--freeze") + 1) if "--freeze" in args else None
if freeze: args.remove("--freeze")
vow = os.path.abspath(args[0]) if args else os.path.join(root, "vow.exe" if os.name == "nt" else "vow")

programs = []
for path in sorted(glob.glob(root + "/docs/*.md")):
    text = open(path, encoding="utf-8").read()
    for m in re.finditer(r"```vow\n(.*?)```\n(?:```text\n(.*?)```)?", text, re.S):
        programs.append((f"{os.path.basename(path)}:{text[:m.start()].count(chr(10)) + 1}", m[1], m[2]))

def check(p):
    where, code, want = p
    with tempfile.TemporaryDirectory() as d:
        open(d + "/x.vow", "w", encoding="utf-8", newline="\n").write(code)
        r = subprocess.run([vow, "run" if want is not None else "check", "x.vow"], cwd=d, capture_output=True, encoding="utf-8")
    if r.returncode: return f"{where}: {r.stdout}{r.stderr}"
    if want is not None and r.stdout.replace("\r\n", "\n") != want: return f"{where}: prints\n{r.stdout}"

with ThreadPoolExecutor(6) as pool: bad = [b for b in pool.map(check, programs) if b]
if bad: sys.exit("\n".join(bad))
print(f"all {len(programs)} programs in docs/ work")
if freeze:
    out = f"{root}/tests/stable/{freeze}"
    os.makedirs(out)
    for i, (where, code, want) in enumerate(p for p in programs if p[2] is not None):
        name = f"{out}/{where.split('.')[0]}_{i + 1:02}"
        open(name + ".vow", "w", encoding="utf-8", newline="\n").write(code)
        open(name + ".out", "w", encoding="utf-8", newline="\n").write(want)
