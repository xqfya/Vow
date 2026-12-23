# Shows Vow values in GDB the way Vow code writes them. `vow debug` loads this.
import gdb

def text(ptr, n):
    n = int(n)
    if n < 0 or n > 1 << 40: return "<not set yet>"
    if n == 0: return '""'
    try: s = bytes(gdb.selected_inferior().read_memory(int(ptr), min(n, 400))).decode("utf-8", "replace")
    except (gdb.MemoryError, gdb.error, OverflowError): return "<not set yet>"
    for a, b in (("\\", "\\\\"), ('"', '\\"'), ("\n", "\\n"), ("\t", "\\t"), ("\r", "\\r")): s = s.replace(a, b)
    return '"' + s + '"' + ("..." if n > 400 else "")

class String:
    def __init__(self, v): self.v = v
    def to_string(self): return text(self.v["ptr"], self.v["len"])

class Items:
    def __init__(self, v): self.v = v
    def to_string(self):
        n = int(self.v["len"])
        return "%d item(s)" % n if 0 <= n < 1 << 40 else "<not set yet>"
    def display_hint(self): return "array"
    def children(self):
        n = int(self.v["len"])
        if not 0 <= n < 1 << 40: return
        for i in range(min(n, 200)):
            try: yield "[%d]" % i, (self.v["ptr"] + i).dereference()
            except gdb.error: return

def names_of(name):
    """What the compiler says the parts of this type are called."""
    s = gdb.lookup_static_symbol("names_of_" + name) or gdb.lookup_global_symbol("names_of_" + name)
    if s is None: return None
    out = []
    for part in s.value().string().split("|"):
        variant, _, fields = part.partition(":")
        out.append((variant, fields.split(",") if fields else []))
    return out

class Record:
    def __init__(self, v, names): self.v, self.names = v, names
    def to_string(self): return self.names[0][0]
    def children(self):
        for i, n in enumerate(self.names[0][1]): yield n, self.v["f%d" % i]

class Choice:
    def __init__(self, v, names): self.v, self.names, self.tag = v, names, int(v["tag"])
    def to_string(self): return self.names[self.tag][0] if 0 <= self.tag < len(self.names) else "<not set yet>"
    def children(self):
        if not 0 <= self.tag < len(self.names): return
        for i, n in enumerate(self.names[self.tag][1]): yield n or "%d" % i, self.v["v%d" % self.tag]["f%d" % i]

class Boxed:
    def __init__(self, v): self.v = v
    def to_string(self): return "Box"
    def children(self):
        if int(self.v["ptr"]): yield "value", self.v["ptr"].dereference()

def find(v):
    t = v.type.strip_typedefs()
    if t.code == gdb.TYPE_CODE_PTR:
        # Borrowed values are pointers in C but not in Vow.
        to = t.target().unqualified()
        if not (str(to).startswith("T$") or str(to) == "Str") or not int(v): return None
        try:
            v = v.dereference()
            v.fetch_lazy()
        except gdb.error: return None
        t = v.type.strip_typedefs()
    if t.code != gdb.TYPE_CODE_STRUCT: return None
    name = str(v.type.unqualified()).replace("struct ", "")
    fields = [f.name for f in t.fields()]
    if name == "Str": return String(v)
    if fields == ["ptr", "len", "cap"]: return Items(v)
    if name.startswith("T$Box$"): return Boxed(v)
    names = names_of(name) if name.startswith("T$") else None
    if not names: return None
    return Choice(v, names) if fields[:1] == ["tag"] else Record(v, names)
gdb.pretty_printers.append(find)
