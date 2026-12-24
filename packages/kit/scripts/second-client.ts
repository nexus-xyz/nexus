// Runs the second client of the independence test (src/protocol/second-client.ts) as its own process, with no Rust code:
//
//   NEXUS_CORE_URL=wss://… NEXUS_CORE_TOKEN=… node second-client.mjs <session>
//
// From this folder, Node runs it without a build: see run-ts.mjs. The engine's own test does
// (crates/nexus-host/src/v2/independence_tests.rs).
//
// It prints one JSON object per line: each step, then `{"kind":"done"}` with what it learned. Exit code 0: it got there.
// A server's own tests keep a copy built with esbuild, as they have no access to this folder:
//
//   npx esbuild packages/kit/scripts/second-client.ts --bundle --platform=node --format=esm --outfile=second-client.mjs
import { Client, webSocketTransport } from "../src/protocol/client";
import { takeOver } from "../src/protocol/second-client";

const [session] = process.argv.slice(2);
const { NEXUS_CORE_URL: url, NEXUS_CORE_TOKEN: tokens } = process.env;
if (!session || !url || !tokens) {
  console.error("usage: NEXUS_CORE_URL=<ws address> NEXUS_CORE_TOKEN=<token> node second-client.mjs <session>");
  process.exit(2);
}

const say = (line: object) => console.log(JSON.stringify(line));
const client = new Client({ client: { name: "second-client", version: "1" }, tokens }, webSocketTransport(url));
try {
  say({ kind: "done", ...(await takeOver(client, session, say)) });
} catch (error) {
  console.error(error);
  process.exitCode = 1;
} finally {
  client.close();
}
