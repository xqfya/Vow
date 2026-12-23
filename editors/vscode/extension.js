// Help while typing from `vow lsp`, a Run button, and debugging through GDB.
const vscode = require("vscode");
const { execFile, execFileSync } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { Client } = require("./client");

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
      if (client || latest.get(key) !== turn) return; // a newer check is running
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

  /** The language server, once it has started; null while checks run on save. */
  let client = null;
  const isVow = (doc) => doc.languageId === "vow" && doc.uri.scheme === "file";
  const range = (r) => new vscode.Range(r.start.line, r.start.character, r.end.line, r.end.character);
  const place = (l) => new vscode.Location(vscode.Uri.parse(l.uri), range(l.range));

  function startClient() {
    if (client || !vscode.workspace.isTrusted || !vscode.workspace.getConfiguration("vow").get("liveHelp")) return;
    const vow = compiler();
    if (!vow) return;
    client = new Client(vow, ["lsp"], {
      diagnostics(uri, list) {
        problems.set(vscode.Uri.parse(uri), list.map((d) => {
          const out = new vscode.Diagnostic(range(d.range), d.message, vscode.DiagnosticSeverity.Error);
          out.source = "vow";
          return out;
        }));
      },
      lost() {
        client = null;
        problems.clear();
        vscode.workspace.textDocuments.forEach(automatic);
      },
    });
    for (const doc of vscode.workspace.textDocuments) if (isVow(doc)) client.open(doc.uri.toString(), doc.getText());
  }

  // Sends what was typed once there is a pause, or when a question needs it.
  const typed = new Map();
  function flush(doc) {
    const key = doc.uri.toString();
    clearTimeout(typed.get(key));
    typed.delete(key);
    if (client) client.change(key, doc.getText());
  }
  async function ask(method, doc, position, cancel) {
    if (!client || !isVow(doc)) return null;
    flush(doc);
    const r = await client.request(`textDocument/${method}`, {
      textDocument: { uri: doc.uri.toString() },
      ...(position && { position: { line: position.line, character: position.character } }),
    });
    return cancel && cancel.isCancellationRequested ? null : r;
  }
  function text(m) {
    return m && new vscode.MarkdownString(m.value);
  }
  const vowFiles = { language: "vow", scheme: "file" };
  const help = [
    vscode.languages.registerHoverProvider(vowFiles, {
      async provideHover(doc, at, cancel) {
        const r = await ask("hover", doc, at, cancel);
        return r && new vscode.Hover(text(r.contents), range(r.range));
      },
    }),
    vscode.languages.registerDefinitionProvider(vowFiles, {
      async provideDefinition(doc, at, cancel) {
        const r = await ask("definition", doc, at, cancel);
        return r && place(r);
      },
    }),
    vscode.languages.registerReferenceProvider(vowFiles, {
      async provideReferences(doc, at, _context, cancel) {
        return ((await ask("references", doc, at, cancel)) || []).map(place);
      },
    }),
    vscode.languages.registerDocumentHighlightProvider(vowFiles, {
      async provideDocumentHighlights(doc, at, cancel) {
        return ((await ask("documentHighlight", doc, at, cancel)) || []).map((l) => new vscode.DocumentHighlight(range(l.range)));
      },
    }),
    vscode.languages.registerDocumentSymbolProvider(vowFiles, {
      async provideDocumentSymbols(doc, cancel) {
        // The protocol counts kinds from 1, and VS Code from 0.
        return ((await ask("documentSymbol", doc, null, cancel)) || []).map((s) => new vscode.SymbolInformation(s.name, s.kind - 1, "", place(s.location)));
      },
    }),
    vscode.languages.registerCompletionItemProvider(vowFiles, {
      async provideCompletionItems(doc, at, cancel) {
        return ((await ask("completion", doc, at, cancel)) || []).map((c) => {
          const item = new vscode.CompletionItem(c.label, c.kind - 1);
          item.detail = c.detail;
          item.sortText = c.sortText;
          return item;
        });
      },
    }, ".", ":"),
    vscode.languages.registerSignatureHelpProvider(vowFiles, {
      async provideSignatureHelp(doc, at, cancel) {
        const r = await ask("signatureHelp", doc, at, cancel);
        if (!r) return null;
        const out = new vscode.SignatureHelp();
        out.activeSignature = r.activeSignature;
        out.activeParameter = r.activeParameter;
        out.signatures = r.signatures.map((s) => {
          const one = new vscode.SignatureInformation(s.label, s.documentation);
          one.parameters = s.parameters.map((p) => new vscode.ParameterInformation(p.label));
          return one;
        });
        return out;
      },
    }, "(", ","),
    // The standard library, when a definition is in there.
    vscode.workspace.registerTextDocumentContentProvider("vow", {
      async provideTextDocumentContent(uri) {
        return (client && (await client.request("vow/source", { uri: uri.toString(true) }))) || "";
      },
    }),
  ];

  // ---- debugging ----

  /** GDB: the setting, then PATH, then the usual places. */
  function findGdb() {
    const set = vscode.workspace.getConfiguration("vow").get("gdbPath");
    if (set) return set;
    const windows = process.platform === "win32";
    const dirs = (process.env.PATH || "").split(path.delimiter).filter((d) => path.isAbsolute(d));
    if (windows) dirs.push("C:\\msys64\\ucrt64\\bin", "C:\\msys64\\mingw64\\bin");
    return dirs.map((d) => path.join(d, windows ? "gdb.exe" : "gdb")).find((f) => fs.existsSync(f));
  }
  const built = new Map();
  const debug = [
    vscode.debug.registerDebugConfigurationProvider("vow", {
      async resolveDebugConfigurationWithSubstitutedVariables(_folder, config) {
        const active = vscode.window.activeTextEditor?.document;
        if (!config.type) {
          if (!active || !isVow(active)) return undefined;
          config = { type: "vow", name: "Debug Vow file", request: "launch", program: active.fileName };
        }
        if (!vscode.workspace.isTrusted) return void vscode.window.showErrorMessage("Trust this workspace to debug Vow programs.");
        const vow = findVow();
        if (!vow) return void vscode.window.showErrorMessage("The Vow compiler was not found. Set `vow.path` to vow.exe.");
        if (!findGdb()) return void vscode.window.showErrorMessage("Debugging needs GDB 14 or newer. Install it, or set `vow.gdbPath`.");
        await vscode.workspace.saveAll(false);
        const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vow-debug-"));
        const exe = path.join(dir, path.basename(config.program, ".vow") + (process.platform === "win32" ? ".exe" : ""));
        const problem = await new Promise((done) => execFile(vow, ["--debug", "build", config.program, "-o", exe], { windowsHide: true }, (e, _out, err) => done(e ? err || String(e) : null)));
        if (problem) {
          fs.rmSync(dir, { recursive: true, force: true });
          const first = parseErrors(problem)[0];
          vscode.window.showErrorMessage(`Vow: ${first ? first.text : problem.slice(0, 300)}`);
          return undefined;
        }
        built.set(exe, dir);
        // GDB wants a program here; the source file stays in `source`.
        return { ...config, source: config.program, program: exe, args: config.args || [], cwd: config.cwd || path.dirname(config.program) };
      },
    }),
    vscode.debug.registerDebugAdapterDescriptorFactory("vow", {
      createDebugAdapterDescriptor(session) {
        const window_ = session.configuration.externalConsole ? ["-iex", "set new-console on"] : [];
        return new vscode.DebugAdapterExecutable(findGdb(), ["-q", "-nx", ...window_, "-iex", "skip -gfi <vow>", "-iex", "skip -gfi *.vow.c", "-x", path.join(__dirname, "debug.py"), "-i", "dap"]);
      },
    }),
    vscode.debug.onDidTerminateDebugSession((session) => {
      const exe = session.configuration.program;
      const dir = built.get(exe);
      if (!dir) return;
      built.delete(exe);
      // Windows keeps the file locked for a moment after the program ends.
      setTimeout(() => fs.rm(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 }, () => {}), 500);
    }),
    vscode.commands.registerCommand("vow.debug", () => {
      const doc = vscode.window.activeTextEditor?.document;
      if (doc && isVow(doc)) vscode.debug.startDebugging(vscode.workspace.getWorkspaceFolder(doc.uri), { type: "vow", name: "Debug Vow file", request: "launch", program: doc.fileName });
    }),
  ];

  const automatic = (doc) => !client && vscode.workspace.getConfiguration("vow").get("checkOnSave") && check(doc);
  startClient();
  context.subscriptions.push(
    problems,
    ...help,
    ...debug,
    { dispose: () => client && client.stop() },
    vscode.commands.registerCommand("vow.run", run),
    vscode.commands.registerCommand("vow.check", () => {
      const doc = vscode.window.activeTextEditor?.document;
      if (!doc) return;
      if (client && isVow(doc)) {
        flush(doc);
        client.saved(doc.uri.toString());
      } else check(doc);
    }),
    vscode.workspace.onDidOpenTextDocument((doc) => {
      if (client && isVow(doc)) client.open(doc.uri.toString(), doc.getText());
      else automatic(doc);
    }),
    vscode.workspace.onDidChangeTextDocument(({ document }) => {
      if (!client || !isVow(document)) return;
      const key = document.uri.toString();
      clearTimeout(typed.get(key));
      typed.set(key, setTimeout(() => flush(document), 250));
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (client && isVow(doc)) {
        flush(doc);
        client.saved(doc.uri.toString());
      } else automatic(doc);
    }),
    vscode.workspace.onDidGrantWorkspaceTrust(() => {
      startClient();
      vscode.workspace.textDocuments.forEach(automatic);
    }),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (!e.affectsConfiguration("vow.path") && !e.affectsConfiguration("vow.liveHelp")) return;
      if (client) client.stop();
      client = null;
      problems.clear();
      startClient();
      vscode.workspace.textDocuments.forEach(automatic);
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      const key = doc.uri.toString();
      clearTimeout(typed.get(key));
      typed.delete(key);
      if (client) client.close(key);
      latest.delete(key);
      for (const uri of marked.get(key) || []) problems.delete(uri);
      marked.delete(key);
    })
  );
  vscode.workspace.textDocuments.forEach(automatic);
}

module.exports = { activate, deactivate() {}, parseErrors };
