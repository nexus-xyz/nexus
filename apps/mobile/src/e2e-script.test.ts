/** apps/mobile/scripts/e2e.sh on iOS, with a made-up `maestro` and `xcrun`: the start before the flows, and what a flow leaves behind. */
import { spawnSync } from "node:child_process";
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("../../..", import.meta.url));

describe("e2e.sh ios", () => {
  let folder: string;
  beforeEach(() => void (folder = mkdtempSync(join(tmpdir(), "e2e-script-"))));
  afterEach(() => rmSync(folder, { recursive: true, force: true }));

  /** Each program writes its line to `calls`, then does what the test says. */
  function run(does: { maestro?: string; xcrun?: string }) {
    for (const name of ["maestro", "xcrun"] as const) {
      writeFileSync(join(folder, name), `#!/bin/bash\necho "${name} $*" >> "${folder}/calls"\n${does[name] ?? ""}\n`);
      chmodSync(join(folder, name), 0o755);
    }
    const { status, stdout } = spawnSync("bash", ["apps/mobile/scripts/e2e.sh", "ios", "com.example.nexus", join(folder, "out")], {
      cwd: ROOT,
      encoding: "utf8",
      env: { ...process.env, PATH: `${folder}:${process.env.PATH}`, IOS_APP: "Nexus.app" },
    });
    return { status, stdout, calls: readFileSync(join(folder, "calls"), "utf8").trim().split("\n") };
  }
  const flowsOf = (calls: string[]) => calls.filter((call) => call.startsWith("maestro") && !call.includes("warm-up"));

  it("starts the driver and the browser before the first flow, and says how long each took", () => {
    const { status, stdout, calls } = run({});
    expect(status).toBe(0);
    expect(calls[0]).toContain("warm-up/driver.yaml");
    expect(calls[1]).toBe("xcrun simctl launch booted com.apple.SafariViewService");
    expect(flowsOf(calls).length).toBeGreaterThan(5);
    expect(stdout).toMatch(/::notice::Maestro's driver started in \d+ s\./);
    expect(stdout).toMatch(/::notice::The sign-in browser started in \d+ s\./);
  });

  it("runs no flow when the driver never comes, and says so", () => {
    const { status, stdout, calls } = run({ maestro: "exit 1" });
    expect(status).toBe(1);
    expect(stdout).toMatch(/::error::Maestro's driver did not start on the Simulator after \d+ s: its command ended with 1\. No flow ran/);
    expect(calls).toHaveLength(1);
  });

  it("runs no flow when the browser never comes, and says so", () => {
    const { status, stdout, calls } = run({ xcrun: '[ "$2" != launch ] || exit 4' });
    expect(status).toBe(1);
    expect(stdout).toContain("::error::The sign-in browser did not start on the Simulator");
    expect(flowsOf(calls)).toEqual([]);
  });

  it("ends a driver that a failed flow left starting, before the next flow", () => {
    const left = join(folder, "left");
    // The first flow gives up while its driver still starts. Each later flow says whether that driver is there.
    const { status, stdout, calls } = run({
      maestro: `case "$*" in *warm-up*) exit 0;; esac
if [ ! -f "${left}" ]; then sleep 60 & echo $! > "${left}"; exit 1; fi
if kill -0 "$(cat "${left}")" 2>/dev/null; then echo disturbed; fi`,
    });
    expect(status).toBe(1);
    expect(stdout).toContain("A process was left running");
    expect(stdout).not.toContain("disturbed");
    expect(flowsOf(calls).length).toBeGreaterThan(5);
  }, 30_000);
});
