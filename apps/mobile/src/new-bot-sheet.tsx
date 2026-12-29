import { BOT_NAME_MAX, type Bot } from "@nexus/kit";
import { useState } from "react";
import { newBotRequest, planCantPay, type NewBotDraft } from "@/bot-rules";
import { SheetField, SheetForm } from "@/people-controls";
import { Segmented } from "@/segmented";
import { Sheet } from "@/sheet";
import { useToast } from "@/toast";
import { useBotsClient } from "@/use-bots";

/** The coding agents a bot made here can run, as the desktop's New bot offers them. */
const AGENTS = [
  { id: "claude", label: "Claude Code" },
  { id: "codex", label: "Codex" },
];

const blank = (agent: string): NewBotDraft => ({ name: "", job: "", agent, ownerKind: "person", audience: "projects" });

/**
 * New bot, in a sheet: its name, its job, the coding agent it runs, and, for an owner or admin, whether it is the
 * person's or the company's. A bot made on the phone runs in the cloud; the desktop also makes bots that run on its
 * computer or on a Claude plan. Triggers are added on the bot's page once it exists.
 */
export function NewBotSheet({ visible, onClose, admin, agent, onCreated }: {
  visible: boolean;
  onClose: () => void;
  admin: boolean;
  /** The agent to start with: Nexus's, so a new bot runs what the person already uses. */
  agent?: string;
  onCreated: (bot: Bot) => void;
}) {
  const bots = useBotsClient();
  const toast = useToast();
  const start = AGENTS.some((one) => one.id === agent) ? agent! : "claude";
  const [draft, setDraft] = useState(() => blank(start));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** No plan can pay for it: the button then says that the budget does. */
  const [onBudget, setOnBudget] = useState(false);
  const set = (change: Partial<NewBotDraft>) => {
    setDraft((now) => ({ ...now, ...change }));
    setOnBudget(false);
    setError(null);
  };

  const create = () => {
    const checked = newBotRequest(draft, onBudget ? "credits" : undefined);
    if ("error" in checked) return setError(checked.error);
    setBusy(true);
    setError(null);
    bots
      .create(checked.request)
      .then((bot) => {
        toast({ text: `Made ${bot.name}` });
        setDraft(blank(start));
        setOnBudget(false);
        onClose();
        onCreated(bot);
      })
      .catch((e: Error) => {
        const cantPay = planCantPay(e);
        setOnBudget(cantPay);
        setError(cantPay ? "Your plan can't pay for this agent in the cloud. Your organization's budget can." : e.message);
      })
      .finally(() => setBusy(false));
  };

  return (
    <Sheet visible={visible} onClose={onClose}>
      <SheetForm title="New bot" action={onBudget ? "Make bot on the budget" : "Make bot"} onSubmit={create} disabled={!draft.name.trim() || !draft.job.trim()} busy={busy} note="It runs in the cloud. Add its triggers on its page." error={error}>
        <SheetField value={draft.name} onChangeText={(name) => set({ name })} placeholder="Name, e.g. Triage" maxLength={BOT_NAME_MAX} accessibilityLabel="Bot name" autoFocus />
        <SheetField
          value={draft.job}
          onChangeText={(job) => set({ job })}
          placeholder="Its job, e.g. Label new issues and ask for missing details"
          multiline
          maxLength={2000}
          accessibilityLabel="The bot's job"
        />
        <Segmented label="Coding agent" options={AGENTS} value={draft.agent} onChange={(id) => set({ agent: id })} />
        {admin ? (
          <Segmented
            label="Owner"
            options={[{ id: "person", label: "Yours" }, { id: "company", label: "Company" }]}
            value={draft.ownerKind}
            onChange={(ownerKind) => set({ ownerKind })}
          />
        ) : null}
        <Segmented
          label="Who sees its chat"
          options={[{ id: "projects", label: "Project members" }, { id: "private", label: "Only me" }]}
          value={draft.audience}
          onChange={(audience) => set({ audience })}
        />
      </SheetForm>
    </Sheet>
  );
}
