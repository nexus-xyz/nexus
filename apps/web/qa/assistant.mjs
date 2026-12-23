// The Assistant in memory, as nexus.inc passes it on at `/app/api/agent`. The fake Gateway serves it once a case calls
// `serveAssistant`. A case sets `reply`, `refuse` and `held`, and reads what was asked in `asked` and `decided`.
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** The waiting write that a question with "note" in it is answered with. */
export const CARD = `card_${"a".repeat(32)}`;
const WRITE = {
  kind: "pending_action", card: CARD, inChat: "approve-or-decline", detail: "It waits for you.", approveUrl: "https://example.com/approve",
  write: { summary: "Send the note to Grace", connector: "slack", operation: "post_message", effect: "reversible", arguments: { channel: "#design", text: "The icons are ready." } },
};
/** The watch that a question with "merges" in it is answered with. */
const WATCH = { target: { kind: "pull", repo: "acme/web", number: 12 }, every: false, said: "Tell me when it merges", cadence: "hourly", days: 7, tells: ["push"] };
const PROPOSAL = { kind: "notice", topic: "watches", state: "proposed", text: "I can watch it for you.", watch: WATCH };
const ANSWER = "Two things changed since yesterday.\n\n- **Release 0.16** went out to everyone\n- Grace asked for the new icons by Friday\n\nSee [the notes](https://example.com/notes).";

export class Assistant {
  constructor() {
    this.asked = []; this.decided = []; this.stopped = 0;
    this.reply = ANSWER;
    this.gapMs = 25;
    /** A question is refused with this, `{ status, body }`, while it is set. */
    this.refuse = undefined;
    /** While true an answer stops growing halfway. */
    this.held = false;
    const at = (minutes) => new Date(Date.now() - minutes * 60_000).toISOString();
    this.conversations = new Map([["c-old", [
      { role: "user", text: "Where is the team meeting?", at: at(95) },
      { role: "agent", text: "In the **large room**, at 10:00.", model: "auto", at: at(94) },
    ]]]);
    /** The saved model, those the organization allows, and what `@` may pick. */
    this.model = "auto";
    this.models = [{ id: "openai/gpt-5.5", name: "GPT-5.5", maker: "openai" }, { id: "anthropic/claude-sonnet-5", name: "Claude Sonnet 5", maker: "anthropic" }];
    this.items = [
      { kind: "connector", id: "linear", label: "Linear", detail: "Connected" },
      { kind: "note", id: "n6", label: "Vendor contracts" },
    ];
    /** Today's morning brief, `{ day, at, head, lines }`, and the watches the person kept. */
    this.brief = null;
    this.kept = [];
    /** What a person who never opened the Assistant is greeted with. */
    this.intro = { firstOpen: false };
  }

  /** `path` is what follows `/app/api/agent`. */
  async answer(req, res, path, query, body) {
    const json = (status, value) => { res.writeHead(status, { "content-type": "application/json" }); res.end(JSON.stringify(value)); };
    if ((body?.org ?? query.get("org")) !== "acme") return json(400, { error: "bad_request", detail: "No organization was named." });
    if (path === "/intro") {
      if (req.method === "POST") this.intro = { firstOpen: false };
      return json(200, this.intro);
    }
    if (path === "/model") {
      if (req.method === "PUT") this.model = body.model;
      return json(200, { model: this.model, models: this.models });
    }
    if (path === "/brief") return json(200, { brief: this.brief });
    if (path === "/watches" && req.method === "POST") {
      this.kept.push(body);
      const now = new Date().toISOString();
      return json(201, { watch: { id: "w1", ...WATCH, title: null, paused: false, since: now, until: now, link: "https://example.com/pull/12", lastFired: null } });
    }
    if (path === "/context") return json(200, { items: this.items });
    if (path === "/writes" && req.method === "POST") {
      const decision = query.get("decision");
      this.decided.push({ card: query.get("card"), decision, body });
      return json(200, { card: query.get("card"), decision, outcome: decision === "approve" ? "written" : "declined", text: decision === "approve" ? "Done: the note is in #design." : "Declined. Nothing was sent." });
    }
    if (path === "" && req.method === "GET") {
      const turns = this.conversations.get(query.get("conversation"));
      return turns ? json(200, { turns }) : json(404, { error: "not_found", detail: "No such conversation." });
    }
    if (path === "" && req.method === "POST") return this.ask(res, body, json);
    return json(404, { error: "not_found", detail: "No such route." });
  }

  async ask(res, body, json) {
    this.asked.push(body);
    if (this.refuse) return json(this.refuse.status, this.refuse.body);
    const id = body.conversation ?? `c-${this.asked.length}`;
    const say = (event, data) => res.write(`event: ${event}\ndata: ${JSON.stringify(data)}\n\n`);
    let gone = false;
    res.on("close", () => { if (!res.writableEnded) { gone = true; this.stopped += 1; } });
    res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
    say("started", { conversation: id });
    say("model", { model: "auto" });
    const card = body.message.includes("note") ? WRITE : body.message.includes("merges") ? PROPOSAL : undefined;
    const pieces = card ? [] : this.reply.split(/(?<= )/);
    for (const [i, delta] of pieces.entries()) {
      while (this.held && i > pieces.length / 2 && !gone) await sleep(20);
      if (gone) return;
      say("text", { delta });
      await sleep(this.gapMs);
    }
    const turns = this.conversations.get(id) ?? [];
    this.conversations.set(id, [...turns, { role: "user", text: body.message, at: new Date().toISOString() }, { role: "agent", text: card ? (card.text ?? card.write.summary) : this.reply, at: new Date().toISOString() }]);
    say("done", { conversation: id, messages: [card ?? { kind: "answer", text: this.reply, model: "auto" }] });
    res.end();
  }
}
