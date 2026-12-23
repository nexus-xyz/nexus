// Builds the npm package of the core protocol's client: JavaScript and type declarations, with no dependencies.
//
//   node packages/kit/scripts/pack-client.mjs <version> <folder>
//
// It writes the package to <folder>/package and its packed file to <folder>. It publishes nothing. To publish, a person
// with rights to the npm scope runs `npm publish <folder>/<file>.tgz --access public`.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import ts from "typescript";

const kit = dirname(dirname(fileURLToPath(import.meta.url)));
const repository = dirname(dirname(kit));
const [version, folder] = process.argv.slice(2);
if (!version || !folder) throw new Error("usage: pack-client.mjs <version> <folder>");
const out = join(resolve(folder), "package");
if (existsSync(out)) throw new Error(`${out} exists`);

/** What an app imports, and its file in src. */
const ENTRIES = { ".": "protocol/client", "./types": "protocol/types", "./session-store": "protocol/session-store" };

const { config } = ts.readConfigFile(join(repository, "tsconfig.base.json"), ts.sys.readFile);
const { options } = ts.convertCompilerOptionsFromJson(config.compilerOptions, repository);
const program = ts.createProgram(Object.values(ENTRIES).map((file) => join(kit, "src", `${file}.ts`)), {
  ...options, noEmit: false, declaration: true, rootDir: join(kit, "src"), outDir: join(out, "dist"),
});
// Node wants the whole file name in an import, and the source leaves the ending out.
const IMPORT = /(\bfrom\s+|\bimport\s*\(\s*|\bimport\s+)(["'])(\.{1,2}\/[^"']+)\2/g;
const { diagnostics } = program.emit(undefined, (file, text) => {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, text.replace(IMPORT, "$1$2$3.js$2"));
});
const problems = [...ts.getPreEmitDiagnostics(program), ...diagnostics];
if (problems.length > 0) {
  throw new Error(ts.formatDiagnostics(problems, { getCanonicalFileName: (name) => name, getCurrentDirectory: () => repository, getNewLine: () => "\n" }));
}

const file = (of, ending) => `./dist/${of}${ending}`;
writeFileSync(join(out, "package.json"), `${JSON.stringify({
  name: "@nexus-xyz/protocol",
  version,
  description: "The TypeScript client of the Nexus core protocol: start agent sessions, follow them and answer them.",
  license: "MIT",
  type: "module",
  sideEffects: false,
  exports: {
    ...Object.fromEntries(Object.entries(ENTRIES).map(([name, of]) => [name, { types: file(of, ".d.ts"), default: file(of, ".js") }])),
    "./package.json": "./package.json",
  },
  files: ["dist"],
  engines: { node: ">=22" },
  repository: { type: "git", url: "git+https://github.com/nexus-xyz/nexus.git", directory: "packages/kit" },
  homepage: "https://github.com/nexus-xyz/nexus/blob/main/docs/protocol/README.md",
  bugs: "https://github.com/nexus-xyz/nexus/issues",
}, null, 2)}\n`);
cpSync(join(kit, "client-package", "README.md"), join(out, "README.md"));
cpSync(join(repository, "LICENSE"), join(out, "LICENSE"));

execFileSync("npm", ["pack", "--silent", "--pack-destination", resolve(folder)], { cwd: out, shell: process.platform === "win32" });
const packed = readdirSync(folder).find((name) => name.endsWith(".tgz"));
console.log(join(resolve(folder), packed), `${readFileSync(join(resolve(folder), packed)).length} bytes`);
