// The fake engine's terminals, as the Rust fake's (crates/nexus-protocol-fake/src/terminals.rs). A terminal echoes what
// the person writes to it, and a scenario writes the rest.
import type { JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";
import { encode } from "./fake-workspace";

export class FakeTerminal {
  private title: string;
  private driver: "person" | "agent";
  private private = false;
  private exitCode?: number;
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
    this.driver = kind === "shell" ? "person" : "agent";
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

  end(state: string, exitCode?: number): void {
    this.state = state;
    this.exitCode = exitCode;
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

  change(change: JsonObject): void {
    const command = this.kind === "command";
    const waits = command && this.state === "awaitingUser";
    const runs = command && this.state === "running";
    if (change.kind === "rename") this.title = String(change.title);
    else if (change.kind === "run" && waits) {
      this.state = "running";
      if (typeof change.command === "string") this.title = change.command;
    } else if (change.kind === "decline" && waits) this.end("declined");
    else if (change.kind === "stop" && runs) this.end("interrupted");
    else if (change.kind === "take" && runs) this.driver = "person";
    else if (change.kind === "return" && runs && !this.private) this.driver = "agent";
    else if (change.kind === "hide" && runs) {
      this.private = true;
      this.driver = "person";
    } else if (change.kind === "share" && command && this.private) this.private = false;
    else throw this.wrongState();
  }

  private wrongState(): Refusal {
    return new Refusal("terminal_wrong_state", `Terminal ${this.id} is ${this.state}.`, "terminal");
  }
}
