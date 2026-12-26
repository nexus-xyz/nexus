// The person's own MCP servers in the fake server, with the `mcpServers` operations, as the Rust fake's
// (crates/nexus-protocol-fake/src/mcp_servers.rs).
import type { JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";
import type { ChangeMcpServerArgs, McpRun, McpServer, McpServerInput } from "./types";

const refused = (message: string, param: string) => new Refusal("invalid_request", message, param);

const same = (one: string, other: string) => one.toLowerCase() === other.toLowerCase();

const runs = (run: McpRun) => (run.kind === "command" ? run.command.trim() !== "" : /^https?:\/\//.test(run.url));

/** The server as the list keeps it. `was`: the one it replaces. */
function read(input: McpServerInput, was?: McpServer): McpServer {
  const name = input.name.trim();
  if (!/^[\w-]{1,64}$/.test(name)) throw refused("Use letters, digits, - and _.", "change.server.name");
  if (!runs(input.runs)) throw refused("A server needs a command or a URL.", "change.server.runs");
  const secrets: McpServer["secrets"] = [];
  for (const secret of input.secrets ?? []) {
    if (!/^[\w-]+$/.test(secret.name) || secrets.some((other) => same(other.name, secret.name))) {
      throw refused("This is no name for a secret here.", "change.server.secrets");
    }
    const kept = was?.name === name && was.secrets.some((other) => other.name === secret.name && other.saved);
    secrets.push({ name: secret.name, saved: kept || Boolean(secret.value) });
  }
  return { name, on: was?.on ?? true, runs: input.runs, secrets };
}

export class FakeMcpServers {
  private servers: McpServer[] = [];

  now(): JsonObject {
    return JSON.parse(JSON.stringify({ servers: this.servers })) as JsonObject;
  }

  change(args: JsonObject): JsonObject {
    const { change } = args as unknown as ChangeMcpServerArgs;
    const at = change.kind === "add" ? this.servers.length : this.servers.findIndex(({ name }) => name === change.name);
    const was = this.servers[at];
    if (change.kind !== "add" && !was) throw refused("There is no such server.", "change.name");
    const next = [...this.servers];
    if (change.kind === "remove") next.splice(at, 1);
    else if (change.kind === "turn") next[at] = { ...(was as McpServer), on: change.on };
    else {
      const server = read(change.server, was);
      if (next.some((other, place) => place !== at && same(other.name, server.name))) {
        throw refused("Another server has this name.", "change.server.name");
      }
      next[at] = server;
    }
    this.servers = next;
    return this.now();
  }
}
