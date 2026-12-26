// The `customAgents` operations of the fake server, as the Rust fake's
// (crates/nexus-protocol-fake/src/custom_agents.rs). Every proposal is of the same program. A session on an approved
// agent is a session as any other, that only an app of the feature sees.
import type { JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";
import type { FakeAsks } from "./fake-requests";

const PROGRAM = "/opt/hermes/bin/hermes";
const ARGS = ["acp", "--profile", "work"];

const notFound = () => new Refusal("custom_agent_not_found", "No approved agent has this id.", "agent");

export class FakeCustomAgents {
  private approved: JsonObject[] = [];
  private reviewed?: { id: string; request: string };
  /** How many reviews and approvals there were. */
  private made = 0;

  /** `asks`: what the agents of all sessions ask for. `start` makes the session of an approved agent. */
  answer(
    name: string,
    args: JsonObject,
    asks: FakeAsks[],
    start: (session: string, customAgent: JsonObject) => void,
  ): JsonObject {
    switch (name) {
      case "listCustomAgents":
        return { agents: structuredClone(this.approved) };
      case "reviewCustomAgent":
        return this.review(String(args.request), asks);
      case "approveCustomAgent":
        return this.approve(args.review, asks);
      case "declineCustomAgent":
        this.proposed(String(args.request), asks).proposalEnds(String(args.request));
        return {};
      case "revokeCustomAgent":
        this.agent(args.agent);
        this.approved = this.approved.filter(({ id }) => id !== args.agent);
        return {};
      default: {
        if (String(args.text).trim() === "") throw new Refusal("invalid_request", "Write a message first.", "text");
        const { id, name } = this.agent(args.agent);
        this.made += 1;
        const session = `custom-${this.made}`;
        start(session, { id: String(id), name: String(name) });
        return { session };
      }
    }
  }

  private agent(id: unknown): JsonObject {
    const found = this.approved.find((agent) => agent.id === id);
    if (!found) throw notFound();
    return found;
  }

  private proposed(request: string, asks: FakeAsks[]): FakeAsks {
    const found = asks.find((each) => each.proposes(request));
    if (!found) throw new Refusal("prompt_not_open", "The request is not open any more.", "request");
    return found;
  }

  private review(request: string, asks: FakeAsks[]): JsonObject {
    this.proposed(request, asks);
    this.made += 1;
    this.reviewed = { id: `cr_${this.made}`, request };
    const profile = JSON.stringify({ version: 1, name: "Hermes", protocol: "acp", command: PROGRAM, args: ARGS });
    return {
      review: this.reviewed.id,
      proposed: { name: "Hermes", command: PROGRAM, program: PROGRAM, args: ARGS, folder: "project", environment: [], tools: [], profile },
      warning: "The agent can use its own tools, network, credentials and memory.",
    };
  }

  private approve(review: unknown, asks: FakeAsks[]): JsonObject {
    const { reviewed } = this;
    if (reviewed === undefined || reviewed.id !== review) {
      throw new Refusal("review_changed", "Review the proposal again.", "review");
    }
    this.reviewed = undefined;
    const from = this.proposed(reviewed.request, asks);
    if (this.approved.length > 0) throw new Refusal("custom_agent_exists", "An approved agent has this name.", "review");
    from.proposalEnds(reviewed.request);
    this.made += 1;
    const id = `local-${this.made}`;
    this.approved.push({ id, name: "Hermes", command: "hermes acp --profile work" });
    return { agent: id };
  }
}
