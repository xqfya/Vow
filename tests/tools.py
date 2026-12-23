"""Tests the self-hosted compiler's editor help, packages and debugging.

usage: python tests/tools.py [vow]

Needs Git for packages and GDB for debugging; says so if one is missing.
"""
import json, os, queue, shutil, subprocess, sys, tempfile, threading
from concurrent.futures import ThreadPoolExecutor

root = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
exe = ".exe" if os.name == "nt" else ""
vow = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(root, "vow" + exe))
os.environ["PATH"] += os.pathsep + r"C:\msys64\mingw64\bin" if exe else ""

def same(what, got, want):
    if got != want: raise AssertionError(f"{what}\n  got:    {got}\n  wanted: {want}")

# ---- editor help ----

class Server:
    def __init__(self):
        self.p = subprocess.Popen([vow, "lsp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.n, self.problems, self.answers = 0, {}, queue.Queue()
        threading.Thread(target=self.listen, daemon=True).start()
        self.ask("initialize", {"capabilities": {}, "initializationOptions": {"librarySources": True}})

    def listen(self):
        while True:
            size = 0
            while (line := self.p.stdout.readline()) != b"\r\n":
                if not line: return self.answers.put(None)
                size = int(line.split(b":")[1])
            m = json.loads(self.p.stdout.read(size))
            if "method" in m: self.problems[m["params"]["uri"]] = [(d["range"]["start"]["line"], d["message"].split("\n")[0]) for d in m["params"]["diagnostics"]]
            else: self.answers.put(m)

    def send(self, m):
        body = json.dumps({"jsonrpc": "2.0", **m}).encode()
        self.p.stdin.write(b"Content-Length: %d\r\n\r\n%b" % (len(body), body))
        self.p.stdin.flush()

    def ask(self, method, params):
        self.n += 1
        self.send({"id": self.n, "method": method, "params": params})
        m = self.answers.get(timeout=30)
        if m is None: raise AssertionError(f"the server ended during {method}")
        same("answer to", m["id"], self.n)
        return m.get("result")

    def show(self, uri, text, first=False):
        doc = {"uri": uri, "languageId": "vow", "version": 1, "text": text}
        if first: self.send({"method": "textDocument/didOpen", "params": {"textDocument": doc}})
        else: self.send({"method": "textDocument/didChange", "params": {"textDocument": doc, "contentChanges": [{"text": text}]}})
        self.ask("shutdown", None)  # errors come before the answer
        self.uri, self.text = uri, text

    def at(self, method, mark, off=0):
        before = self.text[:self.text.index(mark) + off]
        line = before[before.rfind("\n") + 1:]
        place = {"line": before.count("\n"), "character": len(line.encode("utf-16-le")) // 2}
        return self.ask("textDocument/" + method, {"textDocument": {"uri": self.uri}, "position": place, "context": {"includeDeclaration": True}})

SAMPLE = '''import "std:json"
/// A place.
record Point { x: Int, name: String }
choice Shape {
    Circle(Float)
    Dot
}
const LIMIT: Int = 5
/// Adds them up.
vow total(points: List<Point>, by: Int) -> Int {
    var sum = 0
    for p in points { sum += p.x * by }
    sum
}
vow main() uses Console {
    let point = Point { x: 3, name: "hi" }
    let t = total([point.clone()], LIMIT)
    let s = Circle(1.0)
    when s { Circle(r) => print("😀 {r} {t} {point.name}"), Dot => {} }
    print(show_json(Null))
    print("last")
}
'''

def editor():
    s = Server()
    uri = "file:///c%3A/nowhere/demo.vow" if exe else "file:///nowhere/demo.vow"
    s.show(uri, SAMPLE, first=True)
    same("errors", s.problems[uri], [])
    def hover(mark, off=0):
        h = s.at("hover", mark, off)
        return h and h["contents"]["value"].replace("```vow\n", "").replace("\n```", "")
    same("hover", hover("total(["), "vow total(points: List<Point>, by: Int) -> Int\n\nAdds them up.")
    same("hover on a local", hover("point.clone"), "point: Point")
    same("hover after an emoji", hover("{point.name}", 7), "name: String")
    same("hover on a constant", hover("LIMIT)"), "const LIMIT: Int")
    def goes(mark, off=0):
        d = s.at("definition", mark, off)
        return d and (d["uri"].rsplit("/", 1)[1], d["range"]["start"]["line"], d["range"]["start"]["character"])
    same("definition", goes("total(["), ("demo.vow", 9, 4))
    same("definition of a field", goes("x * by"), ("demo.vow", 2, 15))
    same("definition of a variant", goes("Circle(r"), ("demo.vow", 4, 4))
    same("definition of a pattern's name", goes("{r}", 1), ("demo.vow", 18, 20))
    same("definition in the library", goes("show_json")[0], "json.vow")
    same("library source", s.ask("vow/source", {"uri": "vow:/json.vow"})[:7], "// JSON")
    same("uses", [u["range"]["start"]["line"] for u in s.at("references", "total([")], [9, 16])
    same("uses of a field", [u["range"]["start"]["line"] for u in s.at("references", "x: Int")], [2, 11, 15])
    same("outline", sorted(x["name"] for x in s.ask("textDocument/documentSymbol", {"textDocument": {"uri": uri}})), ["LIMIT", "Point", "Shape", "main", "total"])
    h = s.at("signatureHelp", ", LIMIT", 2)
    same("argument", (h["signatures"][0]["label"], h["activeParameter"]), ("vow total(points: List<Point>, by: Int) -> Int", 1))

    def offers(new, off, want, old='print("last")', mark=None):
        s.show(uri, SAMPLE.replace(old, new))
        got = [i["label"] for i in sorted(s.at("completion", mark or new, off), key=lambda i: i["sortText"])]
        missing = [w for w in want if w not in got]
        if missing or not got: raise AssertionError(f"after typing {new!r}: no {missing} in {got[:20]}")
        return got
    same("fields come first", offers("point.\n", 6, ["name", "x", "clone"])[:2], ["name", "x"])
    for new, off in (("point.na\n", 8), ("if point.", 9), ("while point.", 12), ('print("{point.}")', 14), ("total([point.", 13), ("when point.", 11), ("let k = point.\n", 14)):
        offers(new, off, ["name", "x"])
    offers("for q in [1].", 13, ["map", "len"])
    offers("let k = ", 8, ["point", "t", "total", "LIMIT", "Point", "Circle"])
    offers("po\n", 2, ["point"])
    offers("points.map(|q| q.)\n}", 17, ["x"], old="sum\n}")
    offers('import "std:j', 13, ["json", "files"], old='import "std:json"')
    # The rest of the file being wrong must not matter.
    broken = SAMPLE.replace("= 5", "= = 5").replace("let s = Circle(1.0)", "let s = nonsense(1)").replace('print("last")', "point.\n")
    s.show(uri, broken)
    if "name" not in [i["label"] for i in s.at("completion", "point.\n", 6)]: raise AssertionError("no completion in a broken file")
    same("hover in a broken file", hover("total(["), "vow total(points: List<Point>, by: Int) -> Int\n\nAdds them up.")
    # Every statement is checked, not only up to the first error.
    s.show(uri, SAMPLE.replace("* by", "* bye").replace("t = total(", "t = totl("))
    same("errors", s.problems[uri], [(11, "unknown name `bye`"), (16, "unknown function `totl`")])

    # Unsaved text in one file counts for the others.
    with tempfile.TemporaryDirectory() as d:
        base = "file://" + ("/" if exe else "") + os.path.realpath(d).replace("\\", "/").replace(":", "%3A")
        open(d + "/lib.vow", "w").write("vow one() -> Int { 1 }\n")
        s.show(base + "/use.vow", 'import "lib.vow"\nvow main() uses Console { print("{one()}") }\n', first=True)
        same("import", s.problems[base + "/use.vow"], [])
        s.show(base + "/lib.vow", "vow two() -> Int { 1 }\n", first=True)
        same("unsaved change", s.problems[base + "/use.vow"], [(1, "unknown function `one`")])
        s.send({"method": "textDocument/didClose", "params": {"textDocument": {"uri": base + "/lib.vow"}}})
    # Nothing typed on the way to a program may end the server.
    s.show(uri, SAMPLE)
    for i in range(0, len(SAMPLE), 7):
        s.show(uri, SAMPLE[:i])
        s.at("completion", SAMPLE[:i][-1:] or "", 0) if not i else s.ask("textDocument/completion", {"textDocument": {"uri": uri}, "position": {"line": SAMPLE[:i].count("\n"), "character": 999}})
    s.send({"method": "exit", "params": {}})
    same("exit", s.p.wait(10), 0)
    return "editor help"

# ---- packages ----

def packages():
    if not shutil.which("git"): return "packages NOT tested: no Git"
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d:
        d = os.path.realpath(d).replace("\\", "/")
        config = d + "/gitconfig"
        # Web addresses lead to folders here, so nothing goes over the network.
        open(config, "w").write(f'[user]\nname = t\nemail = t@t.invalid\n[init]\ndefaultBranch = main\n[url "{d}/"]\ninsteadOf = https://example.invalid/\n')
        env = {**os.environ, "GIT_CONFIG_GLOBAL": config, "GIT_CONFIG_NOSYSTEM": "1", "LC_ALL": "C"}
        def git(where, *a): subprocess.run(["git", *a], cwd=where, env=env, check=True, capture_output=True)
        def commit(name, files, tag=None):
            where = f"{d}/{name}"
            new = not os.path.isdir(where)
            os.makedirs(where, exist_ok=True)
            if new: git(where, "init", "-q")
            for f, t in files.items(): open(f"{where}/{f}", "w", newline="\n").write(t)
            git(where, "add", "-A")
            git(where, "commit", "-qm", "change")
            if tag: git(where, "tag", tag)
        def run(*a, code=0, cwd=d + "/app"):
            r = subprocess.run([vow, *a], cwd=cwd, env=env, capture_output=True, text=True)
            same(f"vow {' '.join(a)}\n{r.stdout}{r.stderr}exit code", r.returncode, code)
            return r.stdout + r.stderr
        need = lambda **k: json.dumps({"packages": {n: {"from": "https://example.invalid/" + n, **({"version": v} if v else {})} for n, v in k.items()}})
        commit("tint", {"tint.vow": 'vow tint() -> Int { 1 }\n'}, "v1")
        commit("shapes", {"shapes.vow": 'import "pkg:tint"\nimport "more.vow"\nvow area(w: Int) -> Int { w * more() + tint() }\n', "more.vow": "vow more() -> Int { 10 }\n", "vow.json": need(tint="v1")}, "v1")
        commit("tint", {"tint.vow": 'vow tint() -> Int { 2 }\n'}, "v2")
        run("new", "app", cwd=d)
        run("new", "app", cwd=d, code=1)
        same("hello", run("run", "main.vow"), "Hello from app!\n")
        if "it only computes" not in run("add", "example.invalid/shapes@v1"): raise AssertionError("wrong effects")
        open(d + "/app/main.vow", "w").write('import "pkg:shapes"\nimport "pkg:tint"\nvow main() uses Console { print("{area(2)} {tint()}") }\n')
        same("a package of a package", run("run", "main.vow"), "21 1\n")
        # New commits change nothing until they are asked for.
        commit("shapes", {"more.vow": "vow more() -> Int { 100 }\n"})
        shutil.rmtree(d + "/app/packages")
        run("install")
        same("the locked commit", run("run", "main.vow"), "21 1\n")
        run("add", "https://example.invalid/shapes")
        same("the newest commit", run("run", "main.vow"), "201 1\n")
        # This project's own choice wins over what a package asks for.
        run("add", "example.invalid/tint@v2")
        same("own version", run("run", "main.vow"), "202 2\n")
        run("remove", "tint")
        same("back to the package's", run("run", "main.vow"), "201 1\n")
        # Two packages that disagree.
        commit("other", {"other.vow": "\n", "vow.json": need(tint="v2")})
        if "choose one" not in run("add", "example.invalid/other", code=1): raise AssertionError("no conflict")
        # What a stranger's package must not do.
        commit("local", {"vow.json": json.dumps({"packages": {"secret": {"from": "../../private"}}})})
        run("add", "example.invalid/local", code=1)
        commit("climb", {"vow.json": json.dumps({"packages": {"../../evil": {"from": "https://example.invalid/tint"}}})})
        run("add", "example.invalid/climb", code=1)
        commit("peek", {"peek.vow": 'const X: String = embed("../../main.vow")\n'})
        run("add", "example.invalid/peek")
        open(d + "/app/peek.vow", "w").write('import "pkg:peek"\nvow main() uses Console { print(X) }\n')
        if "outside its own folder" not in run("check", "peek.vow", code=1): raise AssertionError("a package read a file outside its folder")
        run("remove", "peek")
        for bad in ("ext::sh -c x/y", "--upload-pack=x/y", "http://example.invalid/tint", "../nowhere", "example.invalid/tint@--force", "example.invalid/tint@v9"): run("add", bad, code=1)
        # Work of one's own in `packages` is never replaced.
        os.makedirs(d + "/app/packages/tint2")
        open(d + "/app/packages/tint2/mine", "w").write("mine")
        run("add", "example.invalid/tint", "tint2", code=1)
        same("own files", open(d + "/app/packages/tint2/mine").read(), "mine")
        same("the project after failures", list(json.load(open(d + "/app/vow.json"))["packages"]), ["shapes"])
        same("nothing half done", sorted(os.listdir(d + "/app/packages")), ["shapes", "tint", "tint2"])
    return "packages"

# ---- debugging ----

PROGRAM = '''choice Shape {
    Circle(Float)
    Named(String, Int)
}
record Point { x: Int, name: String }
vow add_up(xs: List<Int>, by: Int) -> Int {
    var sum = 0
    for x in xs {
        let more = x * by
        sum += more
    }
    sum
}
vow main() uses Console {
    let p = Point { x: 3, name: "tea" }
    let s = Named("round", 7)
    let maybe = Some([1, 2])
    let n = add_up([4, 5], p.x)
    print("{n} {p.name} {is_some(maybe)}")
    when s { Circle(_) => {}, Named(t, _) => print(t) }
}
'''

def debugging():
    if not shutil.which("gdb"): return "debugging NOT tested: no GDB"
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d:
        open(d + "/look.vow", "w").write(PROGRAM)
        steps = ["break look.vow:10", "run", "print more", "print sum", "print xs", "continue", "print more", "delete", "break look.vow:19", "continue", "print p", "print s", "print maybe", "print n", "next", "continue", "quit"]
        r = subprocess.run([vow, "debug", d + "/look.vow"], input="\n".join(steps) + "\n", capture_output=True, text=True, timeout=60)
        out = r.stdout + r.stderr
        for want in ("sum += more", "$1 = 12", "$2 = 0", "$3 = 2 item(s) = {4, 5}", "$4 = 15", '$5 = Point = {x = 3, name = "tea"}', '$6 = Named = {0 = "round", 1 = 7}', "$7 = Some = {0 = 2 item(s) = {1, 2}}", "$8 = 27", "27 tea true", "round"):
            if want not in out: raise AssertionError(f"no {want!r} in\n{out[-3500:]}")
    return "debugging"

with ThreadPoolExecutor(3) as pool:
    failed = False
    for job in [pool.submit(f) for f in (editor, packages, debugging)]:
        try: print("ok:", job.result(), flush=True)
        except (AssertionError, queue.Empty, subprocess.SubprocessError, OSError, KeyError, TypeError) as e:
            failed = True
            print(f"FAILED: {type(e).__name__}: {e}", flush=True)
sys.exit(failed)
