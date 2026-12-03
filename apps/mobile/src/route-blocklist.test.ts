import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

// metro.config.js's helper is CommonJS, as Metro loads it.
const { hiddenRoutes, routeBlockList } = createRequire(import.meta.url)("../scripts/route-blocklist.js") as {
  hiddenRoutes: (env: Record<string, string | undefined>) => string[];
  routeBlockList: (appDir: string, env: Record<string, string | undefined>) => RegExp[];
};

const APP = fileURLToPath(new URL("./app", import.meta.url));
const blocked = (route: string, env: Record<string, string | undefined>) => routeBlockList(APP, env).some((pattern) => pattern.test(`${APP}/${route}`));

describe("routes a build leaves out", () => {
  it("leaves out cloud sessions, errands and guest mode unless their flag is on", () => {
    expect(hiddenRoutes({ NODE_ENV: "development" })).toEqual([
      "(app)/(main)/cloud-sessions/",
      "(app)/(main)/errands.tsx",
      "(app)/(main)/assistant-projects.tsx",
      "(app)/(main)/assistant-project.tsx",
      "(app)/(drawer)/(chat)/errand/",
      "guest.tsx",
    ]);
    const on = { NODE_ENV: "development", EXPO_PUBLIC_NEXUS_CLOUD_SESSIONS: "on", EXPO_PUBLIC_NEXUS_AGENT_ERRANDS: " On ", EXPO_PUBLIC_NEXUS_GUEST: "on" };
    expect(hiddenRoutes(on)).toEqual([]);
  });

  it("reads each flag as the app does", () => {
    // cloud-on.ts wants exactly "on"; errands and guest mode trim and ignore case.
    expect(hiddenRoutes({ EXPO_PUBLIC_NEXUS_CLOUD_SESSIONS: "ON" })).toContain("(app)/(main)/cloud-sessions/");
    expect(hiddenRoutes({ EXPO_PUBLIC_NEXUS_AGENT_ERRANDS: "ON" })).not.toContain("(app)/(main)/errands.tsx");
    expect(hiddenRoutes({ EXPO_PUBLIC_NEXUS_GUEST: " on" })).not.toContain("guest.tsx");
  });

  it("leaves out the development screens only from a production bundle", () => {
    expect(hiddenRoutes({ NODE_ENV: "production" })).toEqual(expect.arrayContaining(["dev/", "diagnostics/"]));
    expect(hiddenRoutes({ NODE_ENV: "development" })).not.toContain("dev/");
  });

  it("matches the files on their absolute paths, and nothing beside them", () => {
    const production = { NODE_ENV: "production" };
    for (const route of ["(app)/(main)/cloud-sessions/index.tsx", "(app)/(main)/cloud-sessions/[id].tsx", "(app)/(main)/errands.tsx", "(app)/(main)/assistant-project.tsx", "(app)/(drawer)/(chat)/errand/[id].tsx", "guest.tsx", "dev/connect.tsx", "diagnostics/test-crash.tsx"]) {
      expect(blocked(route, production), route).toBe(true);
    }
    for (const route of ["(app)/(main)/chats.tsx", "(app)/(main)/errands-old.tsx", "(app)/(main)/assistant-settings.tsx", "(app)/(drawer)/(chat)/agent.tsx", "guest-x/index.tsx", "index.tsx"]) {
      expect(blocked(route, production), route).toBe(false);
    }
    // src/diagnostics.ts and src/guest.ts sit outside src/app.
    expect(routeBlockList(APP, production).some((pattern) => pattern.test(fileURLToPath(new URL("./diagnostics.ts", import.meta.url))))).toBe(false);
    expect(routeBlockList(APP, production).some((pattern) => pattern.test(fileURLToPath(new URL("./guest.ts", import.meta.url))))).toBe(false);
  });

  it("makes patterns Metro can join with its own: no flags", () => {
    expect(routeBlockList(APP, {}).every((pattern) => pattern.flags === "")).toBe(true);
  });
});
