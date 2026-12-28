// A person's cloud machines in the fake server, with `changeMachine`, as the Rust fake's
// (crates/nexus-protocol-fake/src/machines.rs).
import type { JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";

const MINUTE_MS = 60_000;

const refused = (message: string, param: string) => new Refusal("invalid_request", message, param);

type Hold = { until?: string };

/** The later end wins, and one with no end is the latest. */
function longer(held: Hold | undefined, asked: Hold): Hold {
  if (!held) return asked;
  if (!held.until || !asked.until) return {};
  return Date.parse(held.until) >= Date.parse(asked.until) ? held : asked;
}

export class FakeMachines {
  private all: JsonObject[];

  constructor(machines: JsonObject[]) {
    this.all = machines.map((machine) => ({ ...machine }));
  }

  /** Every machine, for the first push of a watch. */
  list(): JsonObject {
    return { reset: true, more: false, rows: [...this.all], removed: [] };
  }

  /** The machine after the change, and whether it is another than before. `now` and `later` are times of the fake's clock. */
  change({ machine: id, change }: JsonObject, now: string, later: (ms: number) => string): { machine: JsonObject; changed: boolean } {
    const at = this.all.findIndex((machine) => machine.id === id);
    const before = this.all[at];
    if (!before) throw refused("There is no such machine.", "machine");
    const machine = { ...before };
    const { kind, minutes } = change as JsonObject;
    switch (kind) {
      case "wake":
        Object.assign(machine, { state: "ready", online: true });
        delete machine.sleepingSince;
        delete machine.sleepReason;
        break;
      case "sleep":
        Object.assign(machine, { state: "sleeping", online: false, sleepingSince: machine.sleepingSince ?? now });
        delete machine.sleepAt;
        delete machine.hold;
        break;
      case "hold":
        if (machine.state !== "ready") throw refused("Only a machine that runs can stay awake. Wake it first.", "machine");
        if (minutes === 0) throw refused("A machine stays awake for a minute or more.", "change");
        machine.hold = longer(machine.hold as Hold | undefined, minutes === undefined ? {} : { until: later(Number(minutes) * MINUTE_MS) });
        break;
      case "release":
        delete machine.hold;
        break;
      default:
        throw refused("A machine wakes, sleeps, or takes and ends a hold.", "change");
    }
    this.all[at] = machine;
    return { machine, changed: JSON.stringify(machine) !== JSON.stringify(before) };
  }
}
