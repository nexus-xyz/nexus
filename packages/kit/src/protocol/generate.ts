// Turns the core protocol's JSON Schema (crates/nexus-protocol/protocol.json) into TypeScript: one type per
// definition, the operation table with each operation's argument and answer types, the pushes and the error codes.
// protocol.test.ts keeps src/protocol/types.ts equal to what this returns.

type Schema = { [key: string]: unknown };

const HEADER = `// Generated from crates/nexus-protocol/protocol.json by src/protocol/generate.ts. Do not edit.
// Regenerate: NEXUS_WRITE_PROTOCOL=1 npx vitest run packages/kit/src/protocol
/* eslint-disable */
`;

const isSchema = (value: unknown): value is Schema =>
  typeof value === "object" && value !== null && !Array.isArray(value);

const KEY = /^[A-Za-z_$][A-Za-z0-9_$]*$/;
const key = (name: string) => (KEY.test(name) ? name : JSON.stringify(name));

function comment(text: unknown, indent: string): string {
  if (typeof text !== "string" || text.trim() === "") return "";
  const lines = text.trim().replaceAll("*/", "* /").split("\n");
  if (lines.length === 1) return `${indent}/** ${lines[0]} */\n`;
  return `${indent}/**\n${lines.map((line) => `${indent} *${line ? ` ${line}` : ""}`).join("\n")}\n${indent} */\n`;
}

function typeOf(schema: unknown, indent: string): string {
  if (schema === true || schema === undefined) return "unknown";
  if (schema === false) return "never";
  if (!isSchema(schema)) return "unknown";
  if (typeof schema.$ref === "string") return schema.$ref.replace(/^#\/\$defs\//, "");
  if ("const" in schema) return JSON.stringify(schema.const);
  if (Array.isArray(schema.enum)) {
    const values = schema.enum.map((value) => JSON.stringify(value));
    // An open set: a newer server may send a value this app does not know.
    if (schema["x-nexus-open"] === true) values.push("(string & {})");
    return values.join(" | ");
  }
  for (const union of ["anyOf", "oneOf"] as const) {
    const branches = schema[union];
    if (Array.isArray(branches)) return unique(branches.map((branch) => typeOf(branch, indent))).join(" | ");
  }
  if (Array.isArray(schema.allOf) && schema.allOf.length > 0) {
    return schema.allOf.map((part) => typeOf(part, indent)).join(" & ");
  }
  const types = Array.isArray(schema.type) ? schema.type : schema.type === undefined ? [] : [schema.type];
  if (types.length === 0) return isSchema(schema.properties) ? objectOf(schema, indent) : "unknown";
  return unique(types.map((type) => single(String(type), schema, indent))).join(" | ");
}

function single(type: string, schema: Schema, indent: string): string {
  switch (type) {
    case "string":
      return "string";
    case "integer":
    case "number":
      return "number";
    case "boolean":
      return "boolean";
    case "null":
      return "null";
    case "array": {
      const item = typeOf(schema.items, indent);
      return /^[\w.]+$/.test(item) ? `${item}[]` : `Array<${item}>`;
    }
    case "object":
      return objectOf(schema, indent);
    default:
      return "unknown";
  }
}

function objectOf(schema: Schema, indent: string): string {
  const properties = isSchema(schema.properties) ? schema.properties : {};
  const required = new Set(Array.isArray(schema.required) ? schema.required.map(String) : []);
  const inner = `${indent}  `;
  const fields = Object.entries(properties).map(([name, property]) => {
    const optional = required.has(name) ? "" : "?";
    return `${comment(isSchema(property) ? property.description : undefined, inner)}${inner}${key(name)}${optional}: ${typeOf(property, inner)};\n`;
  });
  const extra = schema.additionalProperties;
  if (extra !== undefined && extra !== false) {
    fields.push(`${inner}[key: string]: ${extra === true ? "unknown" : typeOf(extra, inner)};\n`);
  }
  if (fields.length === 0) return extra === false ? "Record<string, never>" : "Record<string, unknown>";
  return `{\n${fields.join("")}${indent}}`;
}

const unique = (items: string[]) => [...new Set(items)];

/** The TypeScript for a protocol.json document. */
export function generate(protocol: Schema): string {
  const out: string[] = [HEADER];
  out.push(`/** The protocol version these types describe. */\nexport const PROTOCOL_VERSION = ${JSON.stringify(protocol.protocol)} as const;\n`);
  const defs = isSchema(protocol.$defs) ? protocol.$defs : {};
  for (const [name, schema] of Object.entries(defs)) {
    out.push(`${comment(isSchema(schema) ? schema.description : undefined, "")}export type ${name} = ${typeOf(schema, "")};\n`);
  }

  const operations = Array.isArray(protocol.operations) ? protocol.operations.filter(isSchema) : [];
  out.push("/** Each operation's arguments and answer, by name. */\nexport interface Operations {\n");
  for (const op of operations) {
    out.push(`  ${key(String(op.name))}: { args: ${typeOf(op.args, "    ")}; answer: ${typeOf(op.answer, "    ")} };\n`);
  }
  out.push("}\n\nexport type OperationName = keyof Operations;\n");
  const table = operations.map((op) => ({
    name: op.name,
    level: op.level,
    scope: op.scope ?? null,
    servers: op.servers,
    feature: op.feature ?? null,
    idempotencyKey: op.idempotencyKey,
    pushes: op.pushes,
  }));
  out.push(`\n/** The operation table: level, scope, servers, feature, whether it needs idempotencyKey, and its pushes. */\nexport const OPERATIONS = ${JSON.stringify(table, null, 2)} as const;\n`);

  const pushes = Array.isArray(protocol.pushes) ? protocol.pushes.filter(isSchema) : [];
  out.push("\n/** Each push's payload, by event name. */\nexport interface Pushes {\n");
  for (const push of pushes) out.push(`  ${key(String(push.name))}: ${typeOf(push.payload, "  ")};\n`);
  out.push("}\n\nexport type PushName = keyof Pushes;\n");

  const codes = Array.isArray(protocol.errorCodes) ? protocol.errorCodes.filter(isSchema) : [];
  const codeTable = codes.map((code) => ({ code: code.code, type: code.type, meaning: code.meaning }));
  out.push(`\n/** The error codes the spec names, with their type. A server may send others. */\nexport const ERROR_CODES = ${JSON.stringify(codeTable, null, 2)} as const;\n`);
  out.push("\nexport type ErrorCode = (typeof ERROR_CODES)[number][\"code\"] | (string & {});\n");
  return out.join("\n").replace(/\n{3,}/g, "\n\n");
}
