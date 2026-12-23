// Talks to `vow lsp`, the part of the compiler that answers an editor's
// questions: JSON over standard input and output.
const { spawn } = require("child_process");

class Client {
  /** `events`: `diagnostics(uri, list)`, `lost()` when the server is gone for good. */
  constructor(command, args, events) {
    this.command = command;
    this.args = args;
    this.events = events;
    this.waiting = new Map();
    this.next = 1;
    this.deaths = [];
    this.docs = new Map();
    this.start();
  }

  start() {
    this.ready = false;
    this.buffer = Buffer.alloc(0);
    const p = (this.process = spawn(this.command, this.args, { stdio: ["pipe", "pipe", "ignore"], windowsHide: true }));
    p.on("error", () => this.ended(p));
    p.on("exit", () => this.ended(p));
    p.stdin.on("error", () => {});
    p.stdout.on("data", (d) => this.receive(d));
    this.started = this.exchange("initialize", { processId: process.pid, rootUri: null, capabilities: {}, initializationOptions: { librarySources: true } }).then((r) => {
      if (!r || !r.capabilities || p !== this.process) return;
      this.ready = this.worked = true;
      this.send({ method: "initialized", params: {} });
      for (const [uri, text] of this.docs) this.sendOpen(uri, text);
    });
  }

  ended(p) {
    if (p !== this.process) return;
    this.process = null;
    this.ready = false;
    for (const done of this.waiting.values()) done(null);
    this.waiting.clear();
    if (this.stopped) return;
    const now = Date.now();
    this.deaths = this.deaths.filter((t) => now - t < 60000).concat(now);
    // An older compiler has no `lsp`; one that keeps failing is no use either.
    if (!this.worked || this.deaths.length > 4) return this.events.lost();
    setTimeout(() => this.stopped || this.start(), 300);
  }

  receive(data) {
    this.buffer = Buffer.concat([this.buffer, data]);
    for (;;) {
      const head = this.buffer.indexOf("\r\n\r\n");
      if (head < 0) return;
      const m = /Content-Length: (\d+)/i.exec(this.buffer.toString("latin1", 0, head));
      if (!m) return this.process && this.process.kill();
      const end = head + 4 + Number(m[1]);
      if (this.buffer.length < end) return;
      const text = this.buffer.toString("utf8", head + 4, end);
      this.buffer = this.buffer.subarray(end);
      let message;
      try { message = JSON.parse(text); } catch { continue; }
      if (message.method === "textDocument/publishDiagnostics") this.events.diagnostics(message.params.uri, message.params.diagnostics);
      const done = this.waiting.get(message.id);
      if (done && !message.method) {
        this.waiting.delete(message.id);
        done(message.error ? null : message.result);
      }
    }
  }

  send(message) {
    if (!this.process) return;
    const body = Buffer.from(JSON.stringify({ jsonrpc: "2.0", ...message }));
    this.process.stdin.write(`Content-Length: ${body.length}\r\n\r\n`);
    this.process.stdin.write(body);
  }

  /** Resolves to the result, or null if there is none. */
  async request(method, params) {
    // Editors keep an early "nothing", so wait rather than give one.
    await this.started;
    return this.ready ? this.exchange(method, params) : null;
  }

  exchange(method, params) {
    if (!this.process) return Promise.resolve(null);
    const id = this.next++;
    return new Promise((done) => {
      this.waiting.set(id, done);
      this.send({ id, method, params });
    });
  }

  sendOpen(uri, text) {
    this.send({ method: "textDocument/didOpen", params: { textDocument: { uri, languageId: "vow", version: 1, text } } });
  }

  open(uri, text) {
    this.docs.set(uri, text);
    if (this.ready) this.sendOpen(uri, text);
  }

  change(uri, text) {
    if (!this.docs.has(uri) || this.docs.get(uri) === text) return;
    this.docs.set(uri, text);
    if (this.ready) this.send({ method: "textDocument/didChange", params: { textDocument: { uri, version: 1 }, contentChanges: [{ text }] } });
  }

  saved(uri) {
    if (this.ready) this.send({ method: "textDocument/didSave", params: { textDocument: { uri } } });
  }

  close(uri) {
    if (this.docs.delete(uri) && this.ready) this.send({ method: "textDocument/didClose", params: { textDocument: { uri } } });
  }

  stop() {
    this.stopped = true;
    this.send({ method: "exit", params: {} });
    const p = this.process;
    if (p) setTimeout(() => p.kill(), 1000).unref();
  }
}

module.exports = { Client };
