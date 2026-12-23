// Shows `vow check` errors in the editor, and runs files in a terminal.
const vscode = require("vscode");
const { execFile, execFileSync } = require("child_process");
const fs = require("fs");
const path = require("path");

/** The compiler: the setting, then PATH, then where the installer put it. */
function findVow() {
  const set = vscode.workspace.getConfiguration("vow").get("path");
  if (set) return set;
  const exe = process.platform === "win32" ? "vow.exe" : "vow";
  for (const dir of (process.env.PATH || "").split(path.delimiter)) {
    if (path.isAbsolute(dir) && fs.existsSync(path.join(dir, exe))) return path.join(dir, exe);
  }
  if (process.platform === "win32") {
    try {
      const out = execFileSync("reg.exe", ["query", "HKCU\\Software\\Classes\\Vow.Source", "/v", "Compiler"], { encoding: "utf8", windowsHide: true, stdio: ["ignore", "pipe", "ignore"] });
      const found = /REG_SZ\s+(.+?)\s*$/m.exec(out);
      if (found && fs.existsSync(found[1])) return found[1];
    } catch {}
  }
  return null;
}

/** Turns compiler output into `{ file, line, col, width, text }`, from 0. */
function parseErrors(output) {
  const errors = [];
  let now = null;
  for (const line of output.split(/\r?\n/)) {
    let m;
    if ((m = /^error: (.*)$/.exec(line))) errors.push((now = { text: m[1], file: null, line: 0, col: 0, width: 1 }));
    else if (!now) continue;
    else if ((m = /^ *--> (.*):(\d+):(\d+)$/.exec(line))) Object.assign(now, { file: m[1], line: m[2] - 1, col: m[3] - 1 });
    else if ((m = /^ *\| *\t*[\t ]*(\^+)$/.exec(line))) now.width = m[1].length;
    else if ((m = /^ *= help: (.*)$/.exec(line))) now.text += `\nhelp: ${m[1]}`;
  }
  return errors;
}

function activate(context) {
  const problems = vscode.languages.createDiagnosticCollection("vow");
  /** Files with errors, by the file whose check found them. */
  const marked = new Map();
  const latest = new Map();
  let warned = false;

  function compiler() {
    const vow = findVow();
    if (!vow && !warned) {
      warned = true;
      vscode.window.showWarningMessage("The Vow compiler was not found, so errors are not shown. Set `vow.path` to vow.exe.");
    }
    return vow;
  }

  function check(doc) {
    if (doc.languageId !== "vow" || doc.uri.scheme !== "file" || !vscode.workspace.isTrusted) return;
    const vow = compiler();
    if (!vow) return;
    const key = doc.uri.toString();
    const turn = (latest.get(key) || 0) + 1;
    latest.set(key, turn);
    execFile(vow, ["check", doc.fileName], { timeout: 20000, windowsHide: true }, (error, stdout, stderr) => {
      if (latest.get(key) !== turn) return; // a newer check is running
      for (const uri of marked.get(key) || []) problems.delete(uri);
      marked.delete(key);
      if (!error) return;
      const files = new Map();
      for (const e of parseErrors(stderr)) {
        const uri = e.file && path.isAbsolute(e.file) ? vscode.Uri.file(e.file) : doc.uri;
        const d = new vscode.Diagnostic(new vscode.Range(e.line, e.col, e.line, e.col + e.width), e.text, vscode.DiagnosticSeverity.Error);
        d.source = "vow";
        const id = uri.toString();
        if (!files.has(id)) files.set(id, { uri, list: [] });
        files.get(id).list.push(d);
      }
      for (const { uri, list } of files.values()) problems.set(uri, list);
      marked.set(key, [...files.values()].map((f) => f.uri));
    });
  }

  async function run() {
    const doc = vscode.window.activeTextEditor?.document;
    if (!doc || doc.languageId !== "vow") return;
    if (!vscode.workspace.isTrusted) return vscode.window.showErrorMessage("Trust this workspace to run Vow programs.");
    if (doc.isUntitled || !(await doc.save())) return vscode.window.showErrorMessage("Save the file first.");
    const vow = findVow();
    if (!vow) return vscode.window.showErrorMessage("The Vow compiler was not found. Set `vow.path` to vow.exe.");
    const cwd = path.dirname(doc.fileName);
    const task = new vscode.Task({ type: "process" }, vscode.TaskScope.Workspace, path.basename(doc.fileName), "vow", new vscode.ProcessExecution(vow, ["run", doc.fileName], { cwd }), []);
    task.presentationOptions = { clear: true, panel: vscode.TaskPanelKind.Dedicated };
    await vscode.tasks.executeTask(task);
  }

  const automatic = (doc) => vscode.workspace.getConfiguration("vow").get("checkOnSave") && check(doc);
  context.subscriptions.push(
    problems,
    vscode.commands.registerCommand("vow.run", run),
    vscode.commands.registerCommand("vow.check", () => vscode.window.activeTextEditor && check(vscode.window.activeTextEditor.document)),
    vscode.workspace.onDidOpenTextDocument(automatic),
    vscode.workspace.onDidSaveTextDocument(automatic),
    vscode.workspace.onDidGrantWorkspaceTrust(() => vscode.workspace.textDocuments.forEach(automatic)),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      const key = doc.uri.toString();
      latest.delete(key);
      for (const uri of marked.get(key) || []) problems.delete(uri);
      marked.delete(key);
    })
  );
  vscode.workspace.textDocuments.forEach(automatic);
}

module.exports = { activate, deactivate() {}, parseErrors };
