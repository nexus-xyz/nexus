// The npm package that scripts/pack-client.mjs builds, as an app outside this repository uses it: the packed file is
// installed in an empty project, Node runs it, and TypeScript checks the example of its README.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import ts from "typescript";
import { afterAll, beforeAll, expect, test } from "vitest";

const KIT = fileURLToPath(new URL("../..", import.meta.url));
const npm = { shell: process.platform === "win32", stdio: "pipe" } as const;

/** Lists the sessions of a server on the other end of a `MessagePort`. */
const APP = `
import { Client, messagePortTransport } from "@nexus-xyz/protocol";
import { SessionStore } from "@nexus-xyz/protocol/session-store";
import { PROTOCOL_VERSION } from "@nexus-xyz/protocol/types";

const connect = () => {
  const { port1, port2 } = new MessageChannel();
  port2.onmessage = ({ data }) => {
    if (typeof data !== "string") return port2.close();
    const { hello, id } = JSON.parse(data);
    port2.postMessage(JSON.stringify(hello
      ? { hello: { protocol: hello.protocol, server: { kind: "gateway", version: "1", connection: "co_1" }, features: [], limits: {}, now: "2026-12-23T00:00:00Z" } }
      : { id, ok: { rows: [{ id: "cs_1" }], next: null } }));
  };
  return port1;
};
const client = new Client({ client: { name: "app", version: "1" }, tokens: "t" }, messagePortTransport(connect));
const { rows } = await client.call("listSessions", {});
const store = new SessionStore(rows[0].id);
console.log(JSON.stringify([PROTOCOL_VERSION, client.hello().server.kind, store.session, store.after]));
client.close();
`;

let folder: string;
let app: string;

beforeAll(() => {
  folder = mkdtempSync(join(tmpdir(), "client-package-"));
  execFileSync(process.execPath, [join(KIT, "scripts/pack-client.mjs"), "1.2.3", folder], { stdio: "pipe" });
  const packed = readdirSync(folder).find((name) => name.endsWith(".tgz"))!;
  app = mkdtempSync(join(folder, "app-"));
  writeFileSync(join(app, "package.json"), '{"private":true,"type":"module"}');
  execFileSync("npm", ["install", "--offline", "--ignore-scripts", "--no-audit", "--no-fund", join("..", packed)], { ...npm, cwd: app });
}, 60_000);

afterAll(() => rmSync(folder, { recursive: true, force: true }));

test("installs with no other package, and with no source or test file", () => {
  const modules = readdirSync(join(app, "node_modules")).filter((name) => !name.startsWith("."));
  expect(modules).toEqual(["@nexus-xyz"]);
  const files = readdirSync(join(app, "node_modules/@nexus-xyz/protocol"), { recursive: true, withFileTypes: true });
  const names = files.filter((file) => file.isFile()).map(({ name }) => name);
  expect(names.filter((name) => !/\.js$|\.d\.ts$/.test(name)).sort()).toEqual(["LICENSE", "README.md", "package.json"]);
  expect(names.filter((name) => /test|fake|conformance/.test(name))).toEqual([]);
});

test("Node runs it", () => {
  writeFileSync(join(app, "app.js"), APP);
  const said = execFileSync(process.execPath, ["app.js"], { cwd: app, encoding: "utf8", timeout: 20_000 });
  expect(JSON.parse(said)).toEqual([2, "gateway", "cs_1", 0]);
});

test("its types check the README's example", () => {
  const readme = readFileSync(join(app, "node_modules/@nexus-xyz/protocol/README.md"), "utf8");
  const example = join(app, "example.ts");
  writeFileSync(example, /```ts\n([\s\S]*?)```/.exec(readme)![1]!);
  const program = ts.createProgram([example], {
    strict: true, noEmit: true, skipDefaultLibCheck: true, target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.NodeNext,
    moduleResolution: ts.ModuleResolutionKind.NodeNext, lib: ["lib.es2022.d.ts", "lib.dom.d.ts"], types: ["node"],
    typeRoots: [join(KIT, "../../node_modules/@types")],
  });
  expect(ts.getPreEmitDiagnostics(program).map(({ messageText }) => ts.flattenDiagnosticMessageText(messageText, "\n"))).toEqual([]);
}, 60_000);
