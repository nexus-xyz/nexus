// The coding agents in the fake server, with the `agents` and `agentAccounts` operations, as the Rust fake's
// (crates/nexus-protocol-fake/src/agents.rs). A sign-in waits for the person at once, and any code but `wrong` ends it
// well.
import type { JsonObject } from "./conformance";
import { FakeAgentInstalls } from "./fake-agent-installs";
import { Refusal } from "./fake-refusal";

const LINK = "https://sign-in.example.com/";
const CODE = "ABCD-1234";
/** The account that a sign-in with `new` adds. */
const ADDED = "a_new";
const RUNS = ["starting", "waiting", "reading"];

const refused = (message: string, param: string) => new Refusal("invalid_request", message, param);
const accountsOf = (agent: JsonObject) => (agent.accounts ?? []) as JsonObject[];

function waits(signIn: JsonObject, mode: string): void {
  delete signIn.code;
  delete signIn.takesCode;
  Object.assign(signIn, { mode, state: "waiting", link: LINK }, mode === "deviceCode" ? { code: CODE } : { takesCode: true });
}

function ends(signIn: JsonObject, state: string): void {
  for (const field of ["link", "code", "takesCode", "message"]) delete signIn[field];
  signIn.state = state;
}

/** The fake has the agents of one computer, as an engine does. */
export function ownComputer({ machine }: JsonObject): void {
  if (machine !== undefined) throw refused("This server has only its own computer.", "machine");
}

export class FakeAgents {
  private all: JsonObject[];
  private signIns = 0;
  readonly installs: FakeAgentInstalls;

  constructor(agents: JsonObject[]) {
    this.all = structuredClone(agents);
    this.installs = new FakeAgentInstalls(this.all);
  }

  list(): JsonObject {
    return { agents: structuredClone(this.all) };
  }

  /** The accounts of an agent. None for one that the server does not know. */
  accounts(id: unknown): JsonObject[] {
    return this.all.filter((agent) => agent.agent === id).flatMap(accountsOf);
  }

  private agent(id: unknown): JsonObject {
    const agent = this.all.find((agent) => agent.agent === id);
    if (!agent) throw refused("There is no such agent.", "agent");
    return agent;
  }

  private account(agent: JsonObject, id: unknown): JsonObject {
    const account = accountsOf(agent).find((account) => account.id === id);
    if (!account) throw refused("The agent has no such account.", "account");
    return account;
  }

  check({ agent }: JsonObject): JsonObject {
    if (agent !== undefined) this.agent(agent);
    this.installs.finish();
    return {};
  }

  signIn(args: JsonObject): JsonObject {
    if (args.new === true && args.account !== undefined) throw refused("A new account has no id yet.", "account");
    const agent = this.agent(args.agent);
    const account = args.account ?? "";
    if (args.new !== true) this.account(agent, account);
    if (RUNS.includes(String((agent.signIn as JsonObject | undefined)?.state))) {
      throw new Refusal("sign_in_running", "A sign-in of this agent runs already.");
    }
    this.signIns += 1;
    const signIn: JsonObject = { id: `si_${this.signIns}`, ...(args.new !== true && { account }) };
    waits(signIn, String(args.mode ?? "browser"));
    agent.signIn = signIn;
    return { signIn: signIn.id! };
  }

  continue(args: JsonObject): JsonObject {
    const agent = this.all.find(({ signIn }) => (signIn as JsonObject | undefined)?.id === args.signIn);
    const signIn = agent?.signIn as JsonObject | undefined;
    if (!agent || !signIn || !RUNS.includes(String(signIn.state))) {
      throw new Refusal("sign_in_not_open", "The sign-in is over.", "signIn");
    }
    const step = args.step as JsonObject;
    if (step.kind === "cancel") ends(signIn, "cancelled");
    else if (step.kind === "deviceCode") waits(signIn, "deviceCode");
    else if (!signIn.takesCode) throw refused("This sign-in takes no code.", "step");
    else if (step.code === "wrong") signIn.message = "The code is not right.";
    else {
      ends(signIn, "done");
      signIn.account ??= ADDED;
      const known = accountsOf(agent).find((account) => account.id === signIn.account);
      if (known) known.state = "signedIn";
      else agent.accounts = [...accountsOf(agent), { id: signIn.account, state: "signedIn" }];
    }
    return {};
  }

  change(args: JsonObject): JsonObject {
    const agent = this.agent(args.agent);
    const change = args.change as JsonObject;
    if (change.kind === "switchAccounts") {
      agent.switchesAccounts = change.on!;
      return {};
    }
    const account = this.account(agent, change.account);
    switch (change.kind) {
      case "startOn":
        for (const each of accountsOf(agent)) delete each.starts;
        account.starts = true;
        return {};
      case "skipAccount":
        if (change.skip) account.skipped = true;
        else delete account.skipped;
        return {};
      case "signOut": {
        for (const field of ["email", "plan", "limits"]) delete account[field];
        account.state = "signedOut";
        if (account.id === "") return {};
        agent.accounts = accountsOf(agent).filter((each) => each !== account);
        // New sessions never start on an account that is gone.
        if (account.starts) this.account(agent, "").starts = true;
        return {};
      }
      case "useReset": {
        const resets = account.resets as JsonObject | undefined;
        if (!resets || Number(resets.available) === 0) {
          throw new Refusal("no_reset_left", "The account has no reset left.");
        }
        resets.available = Number(resets.available) - 1;
        for (const limit of (account.limits ?? []) as JsonObject[]) limit.usedPercent = 0;
        return {};
      }
      default:
        throw refused("There is no such change.", "change");
    }
  }
}
