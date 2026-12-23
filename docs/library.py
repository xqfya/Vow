"""Writes docs/library.md from the comments in lib/: python docs/library.py"""
import os, re
here = os.path.dirname(os.path.abspath(__file__))
about = {
    "prelude": ("Always there", "No import needed."),
    "files": ("std:files", "Folders, and raw input and output."),
    "json": ("std:json", "Reading, changing and writing JSON."),
    "system": ("std:system", "Web requests, other programs and the clock. Includes `std:files`."),
    "secret": ("std:secret", "Random bytes and hidden input."),
    "crypto": ("std:crypto", "Hashes and encryption. Not audited; do not protect anything serious with it."),
    "sha1": ("std:sha1", "SHA-1, for checksums only."),
    "zip": ("std:zip", "Reading and writing zip files."),
    "unicode": ("std:unicode", "Normal forms of text."),
    "ffi": ("std:ffi", "Working with C and shared libraries."),
    "window": ("std:window", "One window that the program draws itself. Windows only."),
    "vault64": ("std:vault64", "Encrypting text with a password."),
}
out = ["# The library", "", "Made from the comments in `lib/` by `docs/library.py`. `x.f(y)` is the same as `f(x, y)`.", ""]
out += [f"- [{t}](#{re.sub('[^a-z0-9 -]', '', t.lower()).replace(' ', '-')}): {d}" for t, d in about.values()] + [""]
for name, (title, line) in about.items():
    out += [f"## {title}", "", line, "", "| | |", "|---|---|"]
    docs = []
    for l in open(f"{here}/../lib/{name}.vow", encoding="utf-8").read().split("\n"):
        if l.startswith("///"): docs.append(l[3:].strip()); continue
        m = re.match(r"(?:builtin |unsafe )*(?:vow|record|choice|const|pact) (.*?)\s*(?:\{.*|= .*)?$", l)
        if m:
            sig = re.sub(r"^builtin ", "", l)
            sig = re.sub(r"\s*\{\s*$", "", sig) if re.match(r"(record|choice|pact)", sig) else re.split(r" \{| = ", sig)[0]
            # Without a comment, the inner workings of the bigger parts stay out.
            if docs or name in ("prelude", "files", "json", "system"): out.append(f"| `{sig.strip()}` | {' '.join(docs)} |".replace("||", "\\|\\|"))
        docs = []
    out.append("")
open(f"{here}/library.md", "w", encoding="utf-8", newline="\n").write("\n".join(out))
