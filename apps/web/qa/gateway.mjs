// The bundle's static host and a fake Gateway on one origin, as nexus.inc serves them. Each case gets its own, in this
// process, so a case changes `chats`, `stream`, `session` and `faults` directly and reads what was asked in `log`.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import zlib from "node:zlib";

const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json", ".ttf": "font/ttf" };
const compressed = new Map();

function brotli(file) {
  const key = `${file}:${fs.statSync(file).mtimeMs}`;
  if (!compressed.has(key)) {
    // Quality 11 on the WebAssembly takes most of a minute. The cases do not need it.
    const quality = Number(process.env.QA_BROTLI ?? 3);
    compressed.set(key, zlib.brotliCompressSync(fs.readFileSync(file), { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: quality, [zlib.constants.BROTLI_PARAM_LGWIN]: 24 } }));
  }
  return compressed.get(key);
}

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
export const WORDS = "Here is an answer that arrives word by word so a test can watch it grow and cut it off halfway. ".repeat(3).trim().split(" ");

export function turns(id, count) {
  return Array.from({ length: count }, (_, i) =>
    i % 2
      ? { id: `${id}_m${i}`, role: "assistant", content: `Answer ${i} in ${id}. See [the docs](https://example.com/docs) and the **bold** part.\n\n- first point\n- second point with \`code\`\n\n${"Plain words fill the line so that it wraps. ".repeat(4)}` }
      : { id: `${id}_m${i}`, role: "user", content: `Question ${i} in ${id}?` },
  );
}

export class Gateway {
  constructor(dist) {
    this.dist = path.resolve(dist);
    this.log = []; this.files = [];
    this.faults = [];
    /** How the next answers stream: `end` is finish, drop, stall, malformed, error or early. */
    this.stream = { words: WORDS, gapMs: 25, end: "finish", at: 10 };
    this.session = { status: 200, body: null, delayMs: 0 };
    this.token = 1;
    /** Tokens Gateway no longer takes. */
    this.expired = new Set();
    this.titles = ["Release plan", "Wasm size", "Trip to Lisbon", "Hiring loop"];
    this.chats = this.titles.map((title, i) => ({ id: `cs_${i + 1}`, title, updatedAt: new Date(Date.now() - (i + 1) * 3_600_000).toISOString(), messages: turns(`cs_${i + 1}`, 12) }));
    this.sockets = new Set();
  }

  async listen() {
    this.server = http.createServer((req, res) => this.answer(req, res).catch((error) => { console.error("fake gateway:", error); res.destroy(); }));
    this.server.on("connection", (socket) => { this.sockets.add(socket); socket.on("close", () => this.sockets.delete(socket)); });
    await new Promise((done) => this.server.listen(this.port ?? 0, "127.0.0.1", done));
    this.port = this.server.address().port;
    this.origin = `http://127.0.0.1:${this.port}`;
    return this;
  }

  async close() {
    for (const socket of this.sockets) socket.destroy();
    await new Promise((done) => this.server.close(done));
  }

  /** Answers `method path` with `status` instead, `times` times. `path` is a regular expression. */
  fail(method, route, status, { body, headers = {}, times = Infinity, delayMs = 0 } = {}) {
    this.faults.push({ method, route, status, body: body ?? { error: { message: `made to fail with ${status}`, code: `test_${status}` } }, headers, times, delayMs });
  }

  /** The texts people sent, in order. */
  get sent() {
    return this.log.filter((entry) => entry.method === "POST" && entry.path.endsWith("/messages")).map((entry) => entry.body?.content);
  }

  count(method, route) {
    return this.log.filter((entry) => entry.method === method && route.test(entry.path)).length;
  }

  async answer(req, res) {
    const url = new URL(req.url, "http://x");
    const route = decodeURIComponent(url.pathname);
    if (!route.startsWith("/v1/") && !route.startsWith("/app/api/")) return this.file(req, res, route);
    let text = "";
    for await (const chunk of req) text += chunk;
    let body;
    try { body = text ? JSON.parse(text) : undefined; } catch { body = text; }
    this.log.push({ method: req.method, path: route, query: url.search, body, headers: req.headers, at: Date.now() });
    const json = (status, value, headers = {}) => {
      res.writeHead(status, { "content-type": "application/json", ...headers });
      res.end(typeof value === "string" ? value : JSON.stringify(value));
    };
    // A slow answer holds what was stored when it was asked, not when it leaves.
    const asked = structuredClone(this.chats);
    const fault = this.faults.find((one) => one.times > 0 && one.method === req.method && one.route.test(route));
    if (fault) {
      fault.times -= 1;
      await sleep(fault.delayMs);
      if (fault.status) return json(fault.status, fault.body, fault.headers);
    }
    if (route === "/app/api/session") {
      await sleep(this.session.delayMs);
      if (this.session.status !== 200) return json(this.session.status, this.session.body ?? {});
      return json(200, { token: `token-${this.token++}`, tenant: { name: "Acme", slug: body?.org ?? "acme" } });
    }
    const bearer = req.headers.authorization?.replace("Bearer ", "");
    if (!bearer || this.expired.has(bearer)) return json(401, { error: { message: "This sign-in has expired", code: "unauthorized" } });
    if (route === "/v1/tenants/me") return json(200, { user: { name: "Sam Rivera", email: "sam@example.com" }, tenant: { name: "Acme", kind: "company" } });
    const summary = ({ id, title, updatedAt }) => ({ id, title, updatedAt });
    if (route === "/v1/chat/sessions" && req.method === "GET") return json(200, { sessions: asked.map(summary) });
    if (route === "/v1/chat/sessions" && req.method === "POST") {
      const chat = { id: `cs_new${this.chats.length + 1}`, title: "", updatedAt: new Date().toISOString(), messages: [] };
      this.chats.unshift(chat);
      return json(200, summary(chat));
    }
    // The raw path: an id can hold an encoded slash.
    const [, encoded = "", messages] = url.pathname.match(/^\/v1\/chat\/sessions\/([^/]+)(\/messages)?$/) ?? [];
    const id = decodeURIComponent(encoded);
    const chat = this.chats.find((one) => one.id === id);
    if (!chat) return json(404, { error: { message: "no chat session with that id", code: "session_not_found" } });
    if (!messages) return json(200, asked.find((one) => one.id === id));
    return this.stream_(req, res, chat, body?.content ?? "");
  }

  /** One answer, in the shape Gateway streams: the stored question, the text, then the session and the stored answer. */
  async stream_(req, res, chat, content) {
    const { words, gapMs, end, at } = this.stream;
    const question = { id: `q_${Date.now()}`, role: "user", content };
    chat.messages.push(question);
    chat.updatedAt = new Date().toISOString();
    res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-store" });
    const send = (value) => res.write(`data: ${JSON.stringify(value)}\n\n`);
    send({ nexus: { question } });
    let said = "";
    for (const [i, word] of words.entries()) {
      if (i === at && end !== "finish") {
        // Gateway keeps what it said, whoever still listens.
        chat.messages.push({ id: `a_${Date.now()}`, role: "assistant", content: said });
        if (end === "drop") return req.socket.destroy();
        if (end === "stall") return;
        if (end === "malformed") { res.write("data: {oops\n\n"); return res.end(); }
        if (end === "error") { send({ error: { message: "The model stopped answering", code: "model_failed" } }); return res.end(); }
        return res.end();
      }
      said += `${word} `;
      send({ choices: [{ delta: { content: `${word} ` } }] });
      if (gapMs) await sleep(gapMs);
    }
    const message = { id: `a_${Date.now()}`, role: "assistant", content: said };
    chat.messages.push(message);
    chat.title ||= content.slice(0, 40);
    send({ nexus: { session: { id: chat.id, title: chat.title, updatedAt: chat.updatedAt }, message } });
    res.write("data: [DONE]\n\n");
    res.end();
  }

  file(req, res, route) {
    this.files.push(route);
    if (route === "/favicon.ico") { res.writeHead(204); return res.end(); }
    let file = path.join(this.dist, route);
    const page = !path.extname(route);
    if (page) file = path.join(this.dist, "index.html");
    if (!file.startsWith(this.dist) || !fs.existsSync(file)) { res.writeHead(404); return res.end("not found"); }
    const type = TYPES[path.extname(file)] ?? "application/octet-stream";
    if (page) {
      // The two tags nexus.inc's page adds: its base path, and where its session and sign-out are.
      const boot = JSON.stringify({ v: 1, session: "/app/api/session", signOut: "/app/sign-out" });
      const html = fs.readFileSync(file, "utf8").replace("<title>", `<meta name="nexus-base" content=""><script type="application/json" id="nexus-boot">${boot}</script><title>`);
      res.writeHead(200, { "content-type": type, "cache-control": "no-cache" });
      return res.end(html);
    }
    const headers = { "content-type": type, "cache-control": route.startsWith("/assets/") ? "public, max-age=31536000, immutable" : "no-cache" };
    if (/\bbr\b/.test(req.headers["accept-encoding"] ?? "")) {
      res.writeHead(200, { ...headers, "content-encoding": "br" });
      return res.end(brotli(file));
    }
    res.writeHead(200, headers);
    res.end(fs.readFileSync(file));
  }
}
