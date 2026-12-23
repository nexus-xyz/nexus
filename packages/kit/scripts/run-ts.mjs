// Lets Node run this package's TypeScript as it is, with nothing installed: its imports name no `.ts`.
//
//   node --experimental-transform-types --import ./packages/kit/scripts/run-ts.mjs packages/kit/scripts/second-client.ts
//
// Node 22.15 or later.
import { registerHooks } from "node:module";

const LOCAL = /^\.{1,2}\//;
const NAMED = /\.(?:ts|mjs|js|json)$/;

registerHooks({
  resolve: (name, context, next) => next(LOCAL.test(name) && !NAMED.test(name) ? `${name}.ts` : name, context),
});
