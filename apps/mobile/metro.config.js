// @nexus/kit lives outside this app (packages/kit) and is not an npm dependency: the tsconfig path resolves the
// import, and Metro has to watch the folder to bundle it.
const path = require("node:path");
const { getDefaultConfig } = require("expo/metro-config");
const { routeBlockList } = require("./scripts/route-blocklist");

// The diagram renderer (src/mermaid-renderer.tsx) is a DOM component, the app's one web bundle. Mermaid loads each kind
// of diagram with import(), and `expo export` fails on the chunks that makes ("Asset not found: …__common-….js"): it
// renames them to their MD5 but not the names they require each other by. So exports keep each web bundle whole.
process.env.EXPO_NO_BUNDLE_SPLITTING ??= "1";

const config = getDefaultConfig(__dirname);
config.watchFolders = [path.resolve(__dirname, "../../packages/kit")];
// The kit's own imports (noble, for the device link's Noise handshake) resolve from this app's dependencies: a build
// installs only apps/mobile, so there is no node_modules beside the kit.
config.resolver.nodeModulesPaths = [...(config.resolver.nodeModulesPaths ?? []), path.resolve(__dirname, "node_modules")];
// Screens a build turns off are not in its bundle (scripts/route-blocklist.js). Expo CLI sets NODE_ENV before it
// loads this file: "production" for `expo export` without --dev, for `expo export:embed --dev false` (the Release
// build's "Bundle React Native code" phase) and for `expo run` in Release; "development" for `expo start`.
config.resolver.blockList = [].concat(config.resolver.blockList ?? [], routeBlockList(path.join(__dirname, "src/app"), process.env));
module.exports = config;
