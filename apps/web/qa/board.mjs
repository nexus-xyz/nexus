// A Board in memory, for Channels: what `crates/nexus-board-client` asks for, and nothing of Slack (404, as a Board
// without it answers). `gateway.mjs` serves it on the page's origin, as nexus.inc does. By itself, for Nexus Desktop:
// `node apps/web/qa/board.mjs <port>` and NEXUS_BOARD_URL=http://127.0.0.1:<port>/w/<organization's id>.
import http from "node:http";
import { pathToFileURL } from "node:url";

const minutes = (n) => new Date(Date.UTC(2026, 11, 22, 9, 0) + n * 60_000).toISOString();
const PEOPLE = { usr_ada: "Ada Lovelace", usr_grace: "Grace Hopper", usr_alan: "Alan Turing" };

export class Board {
  constructor(me = "usr_ada") {
    this.me = me;
    this.next = 1;
    this.messages = new Map();
    this.files = new Map();
    this.channels = ["design", "general", "releases"];
    this.rooms = [];
    /** Everything that happened, for feeds that resume. An event's cursor is its place here. */
    this.events = [];
    this.feeds = new Set();
    /** What was asked: `{ method, path, body }`. */
    this.log = [];
    /** Refuse every request with this status, as a server that is down or a person who may not read. */
    this.down = 0;
    const release = this.add("releases", "Release 0.16 is ready to try. **Two things changed:**\n\n- the sidebar opens faster\n- a file you paste shows at once", { by: "usr_grace", at: 0 });
    this.add("releases", "It opens in under a second here.", { by: "usr_alan", at: 6, re: release });
    this.add("releases", "Good. I will send the notes at noon.", { by: "usr_ada", at: 9, re: release });
    this.add("releases", "Who can test it on Windows?", { by: "usr_alan", at: 30 });
    this.add("design", "New icons for the file list are in the shared folder.", { by: "usr_grace", at: 12 });
    this.add("general", "Lunch is at one today.", { by: "usr_alan", at: 15 });
    const room = this.room(["usr_ada", "usr_grace"]);
    this.add(room.path, "Can you look at my draft before noon?", { by: "usr_grace", at: 20 });
    this.messages.get(release).reactions.eyes = ["nexus:user:usr_alan"];
  }

  actor(id) { return `nexus:user:${id}`; }

  room(people) {
    const members = [...new Set(people)].sort();
    const path = `dm/${members.map((one) => one.replace("usr_", "")).join("-")}`;
    let room = this.rooms.find((one) => one.path === path);
    if (!room) this.rooms.push((room = { path, members, synced: false, note: null }));
    return room;
  }

  /** Adds a message and answers its id. `by` is a person's id; `re` a thread's root. */
  add(channel, text, { by = this.me, re = null, at, id, attachments = [] } = {}) {
    const key = id ?? String(this.next);
    this.next += 1;
    const actor = this.actor(by);
    this.messages.set(key, {
      id: key, channel, text, re, replyTo: null, by: { actor, principal: actor, profile: null },
      author: { kind: "person", handle: by.replace("usr_", ""), name: PEOPLE[by] ?? by, avatar: null },
      labels: {}, reactions: {}, attachments: attachments.map((one) => this.files.get(one).view),
      createdAt: at === undefined ? new Date().toISOString() : minutes(at), editedAt: null, deleted: false, version: 1, revision: 1,
    });
    this.tell("message.posted", key);
    return key;
  }

  tell(type, id) {
    const message = this.messages.get(id);
    const event = { cursor: String(this.events.length + 1), type, createdAt: message.createdAt, payload: {}, message: { ...message } };
    this.events.push(event);
    for (const feed of this.feeds) feed.send(event);
  }

  change(id, type, edit) {
    const message = this.messages.get(id);
    edit(message);
    message.version += 1;
    this.tell(type, id);
  }

  get cursor() { return String(this.events.length); }
  thread(root) { return [...this.messages.values()].filter((one) => one.re === root); }

  /** Answers one request. `path` is what follows the Board's address, such as `/channels`. */
  answer(req, res, path, query, body) {
    this.log.push({ method: req.method, path, body: Buffer.isBuffer(body) ? body.length : body });
    const json = (status, value) => { res.writeHead(status, { "content-type": "application/json" }); res.end(JSON.stringify(value)); };
    const no = (status, code, message = code) => json(status, { error: { code, message } });
    if (this.down) return no(this.down, "down", "The Board is down");
    const [, what, id, act] = path.split("/").map(decodeURIComponent);
    const post = req.method === "POST";
    if (what === "channels") {
      const paths = [...this.channels, ...this.rooms.map((one) => one.path)];
      return json(200, { channels: paths.map((one) => ({ path: one })), cursor: this.cursor, next: null });
    }
    if (what === "dms" && post) return json(200, this.room([this.me, ...body.members.map((one) => one.replace("nexus:user:", ""))]));
    if (what === "dms") return json(200, { dms: this.rooms });
    if (what === "threads") {
      const roots = [...this.messages.values()].filter((one) => one.channel === query.get("channel") && !one.re);
      const threads = roots.map((message) => { const replies = this.thread(message.id); return { message, replies: replies.length, last: replies.at(-1) ?? null }; });
      return json(200, { threads, cursor: this.cursor, older: null });
    }
    if (what === "events") return this.feed(req, res, query.get("channel"));
    if (what === "search") {
      const words = query.get("q").toLowerCase();
      return json(200, { messages: [...this.messages.values()].filter((one) => !one.deleted && one.text.toLowerCase().includes(words)), slack: null });
    }
    if (what === "thread-sessions") return json(200, query.has("root") ? { session: null } : { enabled: false, agent: null, repo: null });
    if (what === "attachments" && post) {
      const view = { id: `att_${this.files.size + 1}`, name: decodeURIComponent(req.headers["x-board-filename"] ?? "file"), type: req.headers["content-type"], size: body.length };
      this.files.set(view.id, { view, bytes: body });
      return json(200, { attachment: view });
    }
    if (what === "attachments") {
      const file = this.files.get(id);
      if (!file) return no(404, "not_found");
      res.writeHead(200, { "content-type": file.view.type, "content-length": file.view.size });
      return res.end(file.bytes);
    }
    if (what === "messages" && post && !id) {
      if (body.id && this.messages.has(body.id)) return json(200, { message: this.messages.get(body.id) });
      const parent = body.re && this.messages.get(body.re);
      if (body.re && !parent) return no(404, "not_found");
      const made = this.add(parent?.channel ?? body.channel, body.text, { re: parent ? (parent.re ?? parent.id) : null, id: body.id, attachments: body.attachments });
      return json(200, { message: this.messages.get(made) });
    }
    const message = what === "messages" && this.messages.get(id);
    if (!message) return no(404, "not_found", "No such page");
    if (!post) {
      const root = this.messages.get(message.re ?? message.id);
      return json(200, { message: root, replies: this.thread(root.id), cursor: this.cursor });
    }
    if (act !== "reactions" && body.revision && body.revision !== message.revision) return no(409, "revision_conflict", "Someone changed it first");
    if (act === "edit") this.change(id, "message.edited", (one) => Object.assign(one, { text: body.text, editedAt: new Date().toISOString(), revision: one.revision + 1 }));
    if (act === "delete") this.change(id, "message.deleted", (one) => Object.assign(one, { text: "", deleted: true, reactions: {}, attachments: [], revision: one.revision + 1 }));
    if (act === "reactions") this.change(id, body.remove ? "reaction.removed" : "reaction.added", (one) => {
      const who = (one.reactions[body.emoji] ?? []).filter((actor) => actor !== this.actor(this.me));
      if (!body.remove) who.push(this.actor(this.me));
      if (who.length) one.reactions[body.emoji] = who; else delete one.reactions[body.emoji];
    });
    return json(200, {});
  }

  feed(req, res, channel) {
    res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
    res.write(": hello\n\n");
    const feed = {
      send: (event) => { if (!channel || event.message.channel === channel) res.write(`id: ${event.cursor}\nevent: board\ndata: ${JSON.stringify(event)}\n\n`); },
      drop: () => res.destroy(),
    };
    for (const event of this.events.slice(Number(req.headers["last-event-id"] ?? this.cursor))) feed.send(event);
    this.feeds.add(feed);
    const ping = setInterval(() => res.write(": ping\n\n"), 15_000);
    res.on("close", () => { clearInterval(ping); this.feeds.delete(feed); });
  }

  /** Cuts every live feed, as a lost connection does. */
  drop() { for (const feed of this.feeds) feed.drop(); }
}

/** The body as this Board takes it: a file's bytes, else JSON. */
export async function read(req, path) {
  const chunks = [];
  for await (const chunk of req) chunks.push(chunk);
  const bytes = Buffer.concat(chunks);
  if (path === "/attachments") return bytes;
  return bytes.length ? JSON.parse(bytes.toString()) : undefined;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const board = new Board();
  http.createServer(async (req, res) => {
    const url = new URL(req.url, "http://x");
    const path = url.pathname.replace(/^\/w\/[^/]+/, "");
    board.answer(req, res, path, url.searchParams, await read(req, path));
  }).listen(Number(process.argv[2]), "127.0.0.1");
}
