// Runs the client of the agent control test (src/protocol/agent-control.ts) as its own process, with no Rust code:
//
//   NEXUS_CORE_URL=ws://… NEXUS_CORE_TOKEN=… node --experimental-transform-types --import ./run-ts.mjs \
//     agent-control.ts '{"project":"…","text":"…"}'
//
// The argument is what `createSession` takes, without its key. It prints one JSON object per line: `started` with the
// session, then `done` with each session's turn. Exit code 0: it got there.
import { delegate } from "../src/protocol/agent-control";
import { Client, webSocketTransport } from "../src/protocol/client";

const [start] = process.argv.slice(2);
const { NEXUS_CORE_URL: url, NEXUS_CORE_TOKEN: tokens } = process.env;
if (!start || !url || !tokens) {
  console.error("usage: NEXUS_CORE_URL=<ws address> NEXUS_CORE_TOKEN=<token> node … agent-control.ts <start as JSON>");
  process.exit(2);
}

const say = (line: object) => console.log(JSON.stringify(line));
const client = new Client({ client: { name: "agent-control", version: "1" }, tokens }, webSocketTransport(url));
try {
  say({ kind: "done", ...(await delegate(client, JSON.parse(start), (session) => say({ kind: "started", session }))) });
} catch (error) {
  console.error(error);
  process.exitCode = 1;
} finally {
  client.close();
}
