// The `workspaceExtras` operations of the fake server, as the Rust fake's (crates/nexus-protocol-fake/src/extras.rs):
// a large save, a session's pull requests, and its project's commands.
import type { Json, JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";
import { decode } from "./fake-workspace";

/** The uploads, by session and the app's name while their chunks come, and then by the attachment's id. */
export class FakeUploads {
  private readonly chunks = new Map<string, number[]>();
  private readonly done = new Map<string, { session: Json | undefined; bytes: Uint8Array }>();

  keep(args: JsonObject): void {
    const name = JSON.stringify([args.session, args.upload]);
    this.chunks.set(name, [...(this.chunks.get(name) ?? []), ...decode(String(args.data), "data")]);
  }

  end(args: JsonObject, attachment: string): void {
    const name = JSON.stringify([args.session, args.upload]);
    this.done.set(attachment, { session: args.session, bytes: Uint8Array.from(this.chunks.get(name) ?? []) });
    this.chunks.delete(name);
  }

  of({ session, attachment }: JsonObject): Uint8Array {
    const upload = this.done.get(String(attachment));
    if (upload && upload.session === session) return upload.bytes;
    throw new Refusal("invalid_request", "The session has no such upload.", "attachment");
  }

  used({ attachment }: JsonObject): void {
    this.done.delete(String(attachment));
  }
}

interface WithPulls {
  /** The URLs of the linked pull requests, the latest last. */
  pullRequests: string[];
}

/** The fake's agent pushes no branch. */
export const pullsOf = ({ pullRequests }: WithPulls): JsonObject => ({
  pullRequests: pullRequests.map((url) => ({ url })),
  pushedBranches: [],
});

/** Changes a session's links. True: a pull request merged. */
export function changePulls(session: WithPulls, { kind, url, urls }: JsonObject): boolean {
  const named = kind === "found" ? [String(url)] : Array.isArray(urls) ? urls.map(String) : [];
  if (kind === "merged") return true;
  if (kind === "detach") {
    session.pullRequests = session.pullRequests.filter((known) => !named.includes(known));
    return false;
  }
  if (kind !== "attach" && kind !== "found") throw new Refusal("invalid_request", `There is no change ${String(kind)}.`);
  if (!named.every((link) => /^https?:\/\//.test(link))) {
    throw new Refusal("invalid_request", "A pull request is a web address.", "change");
  }
  // No session of the fake has a branch of its own, so it takes none that an app found.
  if (kind === "attach") session.pullRequests = [...new Set([...session.pullRequests, ...named])];
  return false;
}

/** The commands of each project. */
export class FakeCommands {
  private readonly lists = new Map<string, JsonObject[]>();

  of(project: string): JsonObject {
    return { commands: this.lists.get(project) ?? [] };
  }

  set(project: string, commands: Json | undefined): JsonObject {
    const wrong = (message: string) => new Refusal("invalid_request", message, "commands");
    const kept: JsonObject[] = [];
    for (const command of (Array.isArray(commands) ? commands : []) as JsonObject[]) {
      const [id, name, line, key] = [command.id, command.name, command.command, command.shortcut].map((text) => String(text ?? "").trim());
      if (!id || !name || !line) throw wrong("Each command has an id, a name and a command.");
      const same = (other: JsonObject) =>
        other.id === id || String(other.name).toLowerCase() === name.toLowerCase() || (key && other.shortcut === key);
      if (kept.some(same)) throw wrong("Two commands share an id, a name or a key.");
      kept.push({ id, name, command: line, ...(key && { shortcut: key }) });
    }
    this.lists.set(project, kept);
    return { commands: kept };
  }
}
