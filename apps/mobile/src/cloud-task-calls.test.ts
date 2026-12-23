import { expect, it } from "vitest";
import { phone, refusal, target, TO_MACHINE, type Answer, type Sent } from "./cloud-gateway.fake";
import { CloudTasks } from "./cloud-tasks";

const features = ["sessions", "agentWork"];
const task = (seq: number, status: string) => ({
  seq, at: "2026-12-23T10:00:00Z",
  event: { kind: "task", taskId: "b1", taskType: "local_bash", description: "npm test", status, detail: { backgrounded: true } },
});

it("reads every page of the tasks, their output and a stop through Gateway, and opens no stream to the machine", async () => {
  let stopped = false;
  const { steer, sent, connect } = phone(({ call, args }): Answer => {
    switch (call) {
      case "readTaskOutput": return { ok: { output: "\x1b[31mOne failure\x1b[0m\n", totalBytes: 21, truncated: false } };
      case "changeTask": stopped = true; return { ok: {} };
      default: {
        const events = [{ seq: 1, at: "2026-12-23T09:00:00Z", event: { kind: "user", text: "Test it" } }, task(2, "running"), ...stopped ? [task(3, "stopped")] : []];
        return { ok: { events: events.filter(({ seq }) => seq > Number(args.after)).slice(0, 1), head: events.length } };
      }
    }
  }, { features });
  const tasks = new CloudTasks(steer, target);
  expect((await tasks.read()).tasks()).toMatchObject([{ id: "b1", command: "npm test", status: "running", startedAt: Date.parse("2026-12-23T10:00:00Z") }]);
  await expect(tasks.output("b1")).resolves.toEqual({ output: "One failure\n", truncated: false });
  expect((await tasks.stop("b1")).tasks()).toMatchObject([{ id: "b1", status: "stopped" }]);
  expect(sent.map(({ call, args }) => [call, args.after ?? args.task ?? args.change])).toEqual([
    ["listSessionEvents", 0], ["listSessionEvents", 1], ["readTaskOutput", "b1"],
    ["changeTask", { kind: "stop", task: "b1" }], ["listSessionEvents", 2],
  ]);
  expect(sent.every(({ args }) => args.session === "cs_1")).toBe(true);
  expect(connect).not.toHaveBeenCalled();
});

it.each([
  ["a Gateway without the agent's work", { features: ["sessions", "fullWorkspace"] }, (): Answer => ({ ok: {} })],
  ["a machine from before it", { features }, () => refusal("unknown_call")],
  ["a machine that sleeps", { features }, () => refusal("host_offline")],
])("goes to the machine for %s", async (_, options, answer: (sent: Sent) => Answer) => {
  const { steer, connect } = phone(answer, options);
  await expect(steer.taskEvents(target, 0)).rejects.toThrow(TO_MACHINE);
  await expect(steer.taskOutput(target, "b1")).rejects.toThrow(TO_MACHINE);
  await expect(steer.stopTask(target, "b1")).rejects.toThrow(TO_MACHINE);
  expect(connect).toHaveBeenCalledTimes(3);
});

it("says why a stop was refused, and does not ask the machine then", async () => {
  const { steer, connect } = phone(() => refusal("invalid_request", "No such task."), { features });
  await expect(steer.stopTask(target, "b9")).rejects.toThrow("No such task.");
  expect(connect).not.toHaveBeenCalled();
});
