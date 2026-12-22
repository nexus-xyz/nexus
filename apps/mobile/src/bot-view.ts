/**
 * Which part of the phone's Bots section is on screen.
 * `loading` while the list loads, `off` when this Gateway does not serve bots, `list` for the bot list
 * (or the notice when it failed), `chat` for one bot's chat, `profile` for one bot's profile
 * (`from` is where it was opened, where Back returns), and `new` for the New bot form.
 */
export type BotView =
  | { kind: "loading" }
  | { kind: "off" }
  | { kind: "list"; failed: boolean }
  | { kind: "chat"; id: string; composer: boolean }
  | { kind: "profile"; id: string; from: "chat" | "list" }
  | { kind: "new" };

export type CloseStep = "new" | "profile" | "chat" | "back";

/** What Back does: leave the New bot form, leave a profile for where it was opened, leave a bot's chat for the list, or leave Bots. */
export function closeStep(view: BotView): CloseStep {
  const steps: readonly { step: CloseStep; when: boolean }[] = [
    { step: "new", when: view.kind === "new" },
    { step: "chat", when: view.kind === "chat" },
    { step: "profile", when: view.kind === "profile" },
  ];
  return steps.find((item) => item.when)?.step ?? "back";
}
