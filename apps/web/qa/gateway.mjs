// The bundle's static host and a fake Gateway on one origin, as nexus.inc serves them. Each case gets its own, in this
// process, so a case changes `chats`, `stream`, `session` and `faults` directly and reads what was asked in `log`.
// Chats go over the core protocol (`core.mjs`). HTTP answers the page, the sign-in, who it is, and a new chat.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import zlib from "node:zlib";
import { Assistant } from "./assistant.mjs";
import { Board, read } from "./board.mjs";
import { Core } from "./core.mjs";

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

/** Where nexus.inc passes requests on to the organization's Board. */
const BOARD = "/app/api/board/ten_acme";
/** Where nexus.inc passes requests on to the Assistant. */
const AGENT = "/app/api/agent";
const PEOPLE = [["usr_ada", "Ada Lovelace"], ["usr_grace", "Grace Hopper"], ["usr_alan", "Alan Turing"]].map(([userId, name]) => ({ userId, name, email: `${name.split(" ")[0].toLowerCase()}@example.com`, online: userId !== "usr_alan", activity: null }));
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
    /** How the next answers stream: `end` is finish, drop, stall, unknown, machine, error or early. */
    this.stream = { words: WORDS, gapMs: 25, end: "finish", at: 10 };
    this.session = { status: 200, body: null, delayMs: 0 };
    this.token = 1;
    this.made = 0;
    /** What nexus.inc's page tells the app: where its session and sign-out are. */
    this.boot = { v: 1, session: "/app/api/session", signOut: "/app/sign-out" };
    // The pages nexus.inc has handed over to the app.
    this.boot.owns = [{ pattern: "" }, { pattern: "/sessions/:id", not: ["cloud"] }, { pattern: "/settings/preferences" }];
    /** The person's accounts (`GET /v1/orgs`), the one the last sign-in was for, and how often the list was read. */
    this.orgs = [
      { id: "t_acme", slug: "acme", name: "Acme", kind: "company", role: "member" },
      { id: "t_beta", slug: "beta-labs", name: "Beta Labs", kind: "company", role: "admin" },
      { id: "t_sam", slug: "sam", name: "Sam Rivera", kind: "personal", role: "owner" },
    ];
    this.org = "acme";
    /** The person's notifications (`/v1/notifications`), newest first. None: Gateway keeps no inbox for them. */
    this.notices = undefined;
    this.marks = [];
    /** Gateway's key for Web Push. None: it sends no push. */
    this.pushKey = undefined;
    /** The live devices that take push, as `{ id, token }`. */
    this.devices = [];
    this.orgReads = 0;
    /** Tokens Gateway no longer takes. */
    this.expired = new Set();
    /** Sign-ins ended early, on another device. Gateway refuses each call at once, and closes the connection only at its next check. */
    this.withdrawn = new Set();
    this.titles = ["Release plan", "Wasm size", "Trip to Lisbon", "Hiring loop"];
    this.chats = this.titles.map((title, i) => ({ id: `cs_${i + 1}`, title, updatedAt: new Date(Date.now() - (i + 1) * 3_600_000).toISOString(), messages: turns(`cs_${i + 1}`, 12) }));
    /** The organization's Board, once a case calls `serveBoard`. */
    this.board = undefined;
    /** The Assistant, once a case calls `serveAssistant`. */
    this.assistant = undefined;
    /** What `listModels` tells, as `{ id, name }`. Empty: a server without that call. */
    this.models = [];
    /** The same for each agent of Code sessions, as `listModels` answers it. It takes the place of `models`. */
    this.agents = undefined;
    /** The person's projects, `{ id, name, org }`, for Code sessions to be in. */
    this.projects = [];
    /** What a new Code session may start with, as the fake server's `setup` takes it. */
    this.start = undefined;
    this.sockets = new Set();
    this.core = new Core(this);
  }

  async listen() {
    this.server = http.createServer((req, res) => this.answer(req, res).catch((error) => { console.error("fake gateway:", error); res.destroy(); }));
    this.server.on("connection", (socket) => { this.sockets.add(socket); socket.on("close", () => this.sockets.delete(socket)); });
    this.server.on("upgrade", (req, socket, head) => {
      const refused = this.faults.find((one) => one.times > 0 && one.method === "UPGRADE");
      if (refused || !this.core.on) {
        if (refused) refused.times -= 1;
        return socket.end(`HTTP/1.1 ${refused?.status ?? 404} No\r\nconnection: close\r\n\r\n${refused?.body ?? ""}`);
      }
      this.core.upgrade(req, socket, head);
    });
    await new Promise((done) => this.server.listen(this.port ?? 0, "127.0.0.1", done));
    this.port = this.server.address().port;
    this.origin = `http://127.0.0.1:${this.port}`;
    return this;
  }

  async close() {
    this.core.close();
    for (const socket of this.sockets) socket.destroy();
    await new Promise((done) => this.server.close(done));
  }

  /** Answers `method path` with `status` instead, `times` times. `path` is a regular expression. */
  fail(method, route, status, { body, headers = {}, times = Infinity, delayMs = 0 } = {}) {
    this.faults.push({ method, route, status, body: body ?? { error: { message: `made to fail with ${status}`, code: `test_${status}` } }, headers, times, delayMs });
  }

  /** The page names a Board from now on, so the app offers Channels. */
  serveBoard() {
    this.board = new Board();
    this.boot.board = BOARD;
    return this.board;
  }

  /** The page names the Assistant from now on, so the app offers it. */
  serveAssistant() {
    this.assistant = new Assistant();
    this.boot.agent = AGENT;
    return this.assistant;
  }

  get sent() { return this.core.sent; }

  count(method, route) {
    return this.log.filter((entry) => entry.method === method && route.test(entry.path)).length;
  }

  async answer(req, res) {
    const url = new URL(req.url, "http://x");
    const route = decodeURIComponent(url.pathname);
    if (!route.startsWith("/v1/") && !route.startsWith("/app/api/")) return this.file(req, res, route);
    if (this.board && route.startsWith(`${BOARD}/`)) return this.toBoard(req, res, url);
    let text = "";
    for await (const chunk of req) text += chunk;
    let body;
    try { body = text ? JSON.parse(text) : undefined; } catch { body = text; }
    this.log.push({ method: req.method, path: route, query: url.search, body, headers: req.headers, at: Date.now() });
    const json = (status, value, headers = {}) => {
      res.writeHead(status, { "content-type": "application/json", ...headers });
      res.end(typeof value === "string" ? value : JSON.stringify(value));
    };
    const fault = this.faults.find((one) => one.times > 0 && one.method === req.method && one.route.test(route));
    if (fault) {
      fault.times -= 1;
      await sleep(fault.delayMs);
      if (fault.status) return json(fault.status, fault.body, fault.headers);
    }
    if (route === "/v1/core") return this.core.on ? json(426, { error: { message: "Open a WebSocket here", code: "upgrade_required" } }) : json(404, { error: { message: "no such route" } });
    if (route === "/app/api/session") {
      await sleep(this.session.delayMs);
      if (this.session.status !== 200) return json(this.session.status, this.session.body ?? {});
      this.org = body?.org ?? "acme";
      return json(200, { token: `token-${this.token++}`, tenant: { name: "Acme", slug: this.org } });
    }
    // The browser sends no token here: nexus.inc adds the person's sign-in from the page's cookie.
    if (this.assistant && (route === AGENT || route.startsWith(`${AGENT}/`))) return this.assistant.answer(req, res, route.slice(AGENT.length), url.searchParams, body);
    const bearer = req.headers.authorization?.replace("Bearer ", "");
    if (!bearer || this.expired.has(bearer) || this.withdrawn.has(bearer)) return json(401, { error: { message: "This sign-in has expired", code: "unauthorized" } });
    if (req.method !== "GET" && !req.headers["idempotency-key"]) return json(428, { error: { message: "this request changes state: send an Idempotency-Key header", code: "idempotency_key_required" } });
    if (route === "/v1/tenants/me") return json(200, { user: { id: "usr_ada", ...(this.board ? { name: "Ada Lovelace", email: "ada@example.com" } : { name: "Sam Rivera", email: "sam@example.com" }) }, tenant: { id: "ten_acme", name: "Acme", kind: "company" }, role: "owner", permissions: ["org.billing", "spend.read_all", "chat_apps.manage", "provider_keys.manage", "referrals.read"] });
    if (route === "/v1/presence") return json(200, { members: PEOPLE, showOnline: true });
    // The server searches the web with an engine of its own, and the organization allows it.
    if (route === "/v1/orgs/settings") return json(200, { "webSearch.engine": "borrowed" });
    if (route === "/v1/search") return json(200, { groups: [
      { label: "Chats", results: [{ entity: "session", id: "cs_2", title: "Wasm size", subtitle: "…the tiles museum is closed on Mondays…", url: "/app/acme/sessions/cs_2" }] },
      { label: "People", results: [{ entity: "member", id: "u_2", title: "Tilde Berg", subtitle: "tilde@example.com", url: "/app/acme/people/u_2" }] },
    ] });
    if (route === "/v1/skills") return json(200, { skills: [{ name: "review", description: "Reads a change and says what could go wrong." }, { name: "tone", description: "Writes the way you do." }] });
    if (route === "/v1/skill-library") return json(200, { skills: [{ name: "release-notes", description: "Turns merged changes into release notes.", scope: "org" }] });
    if (route === "/v1/chat/sessions" && req.method === "POST") {
      const chat = { id: `cs_new${this.made += 1}`, title: "", updatedAt: new Date().toISOString() };
      this.core.add({ ...chat, row: { model: body?.model ?? null } });
      return json(200, chat);
    }
    if (route === "/v1/notifications/push-key" && this.pushKey) return json(200, { publicKey: this.pushKey });
    if (route === "/v1/notifications/push-key") return json(503, { error: { message: "No push keys", code: "not_configured" } });
    if (route === "/v1/notifications/devices" && req.method === "POST") {
      let device = this.devices.find((one) => one.token === body.token);
      if (!device) this.devices.push(device = { id: `ndv_${this.made += 1}`, token: body.token });
      return json(200, { id: device.id, platform: body.platform });
    }
    const device = /^\/v1\/notifications\/devices\/([^/]+)$/.exec(route);
    if (device && req.method === "DELETE") {
      const held = this.devices.some((one) => one.id === device[1]);
      this.devices = this.devices.filter((one) => one.id !== device[1]);
      return held ? json(200, { id: device[1] }) : json(404, { error: { message: "No such device", code: "not_found" } });
    }
    if (route === "/v1/notifications" && this.notices) {
      const unread = url.searchParams.get("unread") === "true";
      return json(200, { items: this.notices.filter((one) => !unread || !one.readAt) });
    }
    const mark = this.notices && /^\/v1\/notifications\/([^/]+)\/(read|done)$/.exec(route);
    if (mark && req.method === "POST") {
      const one = this.notices.find((each) => each.id === mark[1]);
      this.marks.push(`${mark[1]} ${mark[2]}`);
      one.readAt = new Date().toISOString();
      if (mark[2] === "done") this.notices = this.notices.filter((each) => each !== one);
      return json(200, one);
    }
    if (route === "/v1/orgs") {
      this.orgReads += 1;
      return json(200, { orgs: this.orgs.map((org) => ({ ...org, current: org.slug === this.org })) });
    }
    return json(404, { error: { message: "no such route", code: "not_found" } });
  }

  /** A request for the Board, with the person's sign-in checked as nexus.inc checks it. */
  async toBoard(req, res, url) {
    const path = url.pathname.slice(BOARD.length);
    const body = await read(req, path);
    const bearer = req.headers.authorization?.replace("Bearer ", "");
    this.log.push({ method: req.method, path: url.pathname, query: url.search, body: Buffer.isBuffer(body) ? body.length : body, headers: req.headers, at: Date.now() });
    if (!bearer || this.expired.has(bearer) || this.withdrawn.has(bearer)) {
      res.writeHead(401, { "content-type": "application/json" });
      return res.end(JSON.stringify({ error: { code: "unauthorized", message: "This sign-in has expired" } }));
    }
    return this.board.answer(req, res, path, url.searchParams, body);
  }

  file(req, res, route) {
    this.files.push(route);
    // nexus.inc's push worker. What it shows is nexus.inc's.
    if (route === "/push-worker.js") {
      res.writeHead(200, { "content-type": "text/javascript" });
      return res.end('addEventListener("install", () => skipWaiting()); addEventListener("activate", (event) => event.waitUntil(clients.claim()));');
    }
    if (route === "/favicon.ico") { res.writeHead(204); return res.end(); }
    // nexus.inc's /app/<org> opens the organization where it lives: all of these at the root.
    const org = this.orgs.find((one) => route === `/app/${one.slug}`);
    if (org) { res.writeHead(307, { location: `/${org.slug}` }); return res.end(); }
    let file = path.join(this.dist, route);
    const page = !path.extname(route);
    if (page) file = path.join(this.dist, "index.html");
    if (!file.startsWith(this.dist) || !fs.existsSync(file)) { res.writeHead(404); return res.end("not found"); }
    const type = TYPES[path.extname(file)] ?? "application/octet-stream";
    if (page) {
      // The two tags nexus.inc's page adds: its base path, and where its session and sign-out are.
      const boot = JSON.stringify(this.boot);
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
