// The `agentInstalls` operations in the fake server, as the Rust fake's (crates/nexus-protocol-fake/src/agent_installs.rs).
// An install or update runs until the next `checkAgents`, which ends it well, or until `cancelAgentInstall`.
import type { JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";

/** The version that an install gives. */
const INSTALLED = "1.0.0";

const installOf = (agent: JsonObject) => agent.install as JsonObject;

function running(agent: JsonObject): JsonObject | undefined {
  const run = installOf(agent).run as JsonObject | undefined;
  return run?.state === "running" ? run : undefined;
}

/** What `installAgent` can do for `agent` while no other install runs. */
function offer(agent: JsonObject): "install" | "update" | undefined {
  const { state, update } = installOf(agent);
  if (state === "missing") return "install";
  return update !== undefined && (update as JsonObject).byHand === undefined ? "update" : undefined;
}

function ends(run: JsonObject, state: string): void {
  delete run.stage;
  run.state = state;
}

export class FakeAgentInstalls {
  private count = 0;

  /** `agents` is the server's own list: an install changes it. */
  constructor(private agents: JsonObject[]) {}

  /** `can` as it is now: nothing installs beside an install that runs. */
  private offerInstalls(): void {
    const busy = this.agents.some(running);
    for (const agent of this.agents) {
      const offered = busy ? undefined : offer(agent);
      const can = ((agent.can ?? []) as string[]).filter((each) => each !== "install" && each !== "update");
      if (offered) can.push(offered);
      if (can.length > 0) agent.can = can;
      else delete agent.can;
    }
  }

  install({ agent: id }: JsonObject): JsonObject {
    if (this.agents.some(running)) throw new Refusal("install_running", "An install runs already.", "agent");
    const agent = this.agents.find((agent) => agent.agent === id);
    if (!agent) throw new Refusal("invalid_request", "There is no such agent.", "agent");
    const install = installOf(agent);
    if ((install.update as JsonObject | undefined)?.byHand === "needsPassword") {
      throw new Refusal("password_needed", "The update needs a password.", "agent");
    }
    const kind = offer(agent);
    if (!kind) throw new Refusal("invalid_request", "There is nothing to install.", "agent");
    this.count += 1;
    const run = { id: `in_${this.count}`, kind, state: "running", stage: "Downloading" };
    install.run = run;
    this.offerInstalls();
    return { run: { ...run } };
  }

  cancel({ run: id }: JsonObject): JsonObject {
    const run = this.agents.map(running).find((run) => run?.id === id);
    if (!run) throw new Refusal("install_not_running", "The install is over.", "run");
    ends(run, "cancelled");
    this.offerInstalls();
    return {};
  }

  /** The install that runs ends well. */
  finish(): void {
    const agent = this.agents.find(running);
    if (!agent) return;
    const install = installOf(agent);
    ends(install.run as JsonObject, "done");
    install.version = (install.update as JsonObject | undefined)?.version ?? INSTALLED;
    install.state = "installed";
    delete install.update;
    delete install.command;
    this.offerInstalls();
  }
}
