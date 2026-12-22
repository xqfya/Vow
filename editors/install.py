"""Adds Vow support to every VS Code-style editor on this computer.

usage: python editors/install.py [--remove]

Covers VS Code, Cursor, Kiro, Windsurf, VSCodium, Antigravity, Trae, Positron
and Void. For any other editor based on VS Code, use its "Install from VSIX..."
command with editors/vscode/vow.vsix.
"""
import glob, os, shutil, subprocess, sys

here = os.path.dirname(os.path.abspath(__file__))
NAMES = {
    "code": "VS Code", "code-insiders": "VS Code Insiders", "cursor": "Cursor", "kiro": "Kiro", "windsurf": "Windsurf",
    "codium": "VSCodium", "antigravity": "Antigravity", "trae": "Trae", "positron": "Positron", "void": "Void",
}
ID = "vow.vow-language"

def find(name):
    """The editor's command-line tool, on PATH or in the usual folders."""
    if os.name != "nt":
        apps = glob.glob(f"/Applications/*.app/Contents/Resources/app/bin/{name}")
        return shutil.which(name) or (apps[0] if apps else None)
    for base in (os.environ.get("LOCALAPPDATA", "") + "/Programs", os.environ.get("ProgramFiles", "")):
        for sub in ("bin", "resources/app/bin"):
            hits = glob.glob(f"{glob.escape(base)}/*/{sub}/{name}.cmd")
            if hits: return hits[0]
    return shutil.which(name + ".cmd")

def run(tool, *args):
    try:
        r = subprocess.run([tool, *args], capture_output=True, text=True, errors="replace", timeout=90)
        return r.returncode, r.stdout + r.stderr
    except (OSError, subprocess.TimeoutExpired) as e:
        return 1, str(e)

remove = "--remove" in sys.argv
if not remove: subprocess.run([sys.executable, here + "/vscode/package.py"], check=True)
found = failed = 0
for name, title in NAMES.items():
    tool = find(name)
    if not tool: continue
    found += 1
    if remove: run(tool, "--uninstall-extension", ID)
    else: code, out = run(tool, "--install-extension", here + "/vscode/vow.vsix", "--force")
    # Ask the editor itself rather than trusting the exit code.
    code2, listed = run(tool, "--list-extensions")
    ok = code2 == 0 and (ID in listed.lower().split()) != remove
    failed += not ok
    print(f"{title:<18}{('removed' if remove else 'installed') if ok else 'FAILED'}")
    if not ok: print((listed if remove else out + listed).strip()[-600:])
if not found: print("No VS Code-style editor found.")
sys.exit(1 if failed else 0)
