// The fake engine's terminals, as the Rust fake's (crates/nexus-protocol-fake/src/terminals.rs). A terminal echoes what
// the person writes to it, and a scenario writes the rest.
import type { Json, JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";
import { encode } from "./fake-workspace";

export class FakeTerminal {
  private title: string;
  private driver: "person" | "agent";
  private private = false;
  private exitCode?: number;
  private command?: string;
  private background = false;
  /** The agent got the result of the last `share`. */
  private shared = false;
  private startedAt?: string;
  private endedAt?: string;
  /** Closed after it ended. `restore` brings it back. */
  offTheList = false;
  /** What the agent typed in it. */
  agentInputs: string[] = [];
  private kept = new Uint8Array();
  /** The bytes before `kept` that are gone. */
  private dropped = 0;

  constructor(
    readonly id: string,
    private readonly kind: string,
    private state: string,
    private cols: number,
    private rows: number,
    private readonly createdAt: string,
  ) {
    this.title = kind;
    this.driver = kind === "shell" || state === "awaitingUser" ? "person" : "agent";
    if (state === "running") this.startedAt = createdAt;
  }

  /** Sets the command it runs, which is its title too. */
  runs(command: Json | undefined): this {
    if (typeof command === "string") {
      this.command = command;
      this.title = command;
    }
    return this;
  }

  /** The person opened it. The agent waits for no command of theirs. */
  opened(command: Json | undefined): this {
    this.driver = "person";
    this.background = this.kind === "command" && typeof command === "string";
    return this.runs(command);
  }

  get isEndedCommand(): boolean {
    return this.kind === "command" && !this.isOpen;
  }

  /** A new terminal that asks the person about a command they declined. */
  askAgain(id: string, command: Json | undefined, at: string): FakeTerminal {
    if (this.state !== "declined") throw this.wrongState();
    return new FakeTerminal(id, this.kind, "awaitingUser", this.cols, this.rows, at).runs(command ?? this.command);
  }

  get head(): number {
    return this.dropped + this.kept.length;
  }

  /** Not ended. A command that waits for the person counts. */
  get isOpen(): boolean {
    return ["awaitingUser", "starting", "running"].includes(this.state);
  }

  exit(): JsonObject {
    return { terminal: this.id, exitCode: this.exitCode ?? null };
  }

  view(): JsonObject {
    const view: JsonObject = {
      id: this.id,
      kind: this.kind,
      title: this.title,
      state: this.state,
      cols: this.cols,
      rows: this.rows,
      driver: this.driver,
      private: this.private,
      head: this.head,
      createdAt: this.createdAt,
    };
    if (this.exitCode !== undefined) view.exitCode = this.exitCode;
    if (this.command !== undefined) view.command = this.command;
    if (this.startedAt !== undefined) view.startedAt = this.startedAt;
    if (this.endedAt !== undefined) view.endedAt = this.endedAt;
    // The fake's shells run nothing, but a command that one was opened for.
    if (this.kind === "shell" && this.isOpen) view.idle = this.command === undefined;
    if (this.agentInputs.length > 0) view.agentInputs = this.agentInputs.length;
    if (this.background) view.background = true;
    if (this.shared) view.shared = true;
    return view;
  }

  /** Adds output, and drops the oldest bytes over `most`. */
  print(bytes: Uint8Array, most: number): void {
    const all = new Uint8Array(this.kept.length + bytes.length);
    all.set(this.kept);
    all.set(bytes, this.kept.length);
    const over = Math.max(all.length - most, 0);
    this.kept = all.slice(over);
    this.dropped += over;
  }

  /** The `terminalOutput` payloads from a cursor to the end. */
  output(after: number, most: number): JsonObject[] {
    const start = Math.max(after, this.dropped);
    const out: JsonObject[] = [];
    for (let at = start; at < this.head; at += most) {
      const chunk = this.kept.slice(at - this.dropped, at - this.dropped + most);
      out.push({ terminal: this.id, at, data: encode(chunk), truncated: at === start && after < start });
    }
    return out;
  }

  end(state: string, at: string, exitCode?: number): void {
    this.state = state;
    this.exitCode = exitCode;
    if (this.startedAt !== undefined) this.endedAt = at;
  }

  /** The server keeps nothing of what it printed so far. */
  private forget(): void {
    this.dropped = this.head;
    this.kept = new Uint8Array();
  }

  /** Refuses what only a running terminal takes, such as keys. */
  running(): this {
    if (this.state !== "running") throw this.wrongState();
    return this;
  }

  resize(cols: number, rows: number): void {
    this.cols = cols;
    this.rows = rows;
  }

  change(change: JsonObject, at: string): void {
    const command = this.kind === "command";
    const waits = command && this.state === "awaitingUser";
    const runs = command && this.state === "running";
    if (change.kind === "rename") this.title = String(change.title);
    else if (change.kind === "run" && waits && (change.expected ?? this.command) === this.command) {
      this.state = "running";
      this.startedAt = at;
      this.private = change.private === true;
      this.runs(change.command);
    } else if (change.kind === "decline" && waits) this.end("declined", at);
    else if (change.kind === "stop" && runs) this.end("interrupted", at);
    else if (change.kind === "take" && runs) this.driver = "person";
    else if (change.kind === "return" && runs && !this.private) this.driver = "agent";
    else if (change.kind === "hide" && runs) {
      this.private = true;
      this.shared = false;
      this.driver = "person";
      this.forget();
    } else if (change.kind === "share" && command && this.private) {
      this.shared = typeof change.result === "string";
      if (!this.shared) {
        this.private = false;
        this.forget();
      }
    } else if (change.kind === "background" && runs && this.command !== undefined) this.background = change.on === true;
    else if (change.kind === "restore" && this.offTheList) this.offTheList = false;
    else throw this.wrongState();
  }

  private wrongState(): Refusal {
    return new Refusal("terminal_wrong_state", `Terminal ${this.id} is ${this.state}.`, "terminal");
  }
}

/** The rows by id, with no `head`: output alone is no change of the list. */
export function withoutHead(rows: JsonObject[]): Map<string, string> {
  return new Map(rows.map(({ head: _, ...row }) => [String(row.id), JSON.stringify(row)]));
}
