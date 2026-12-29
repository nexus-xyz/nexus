import { BOT_NAME_MAX, type Bot } from "@nexus/kit";
import { useState } from "react";
import { Keyboard } from "react-native";
import { type BotBudget, BUDGETS, needsPayer, newBotRequest, type NewBotDraft } from "@/bot-rules";
import { SheetChoice, SheetField, SheetForm } from "@/people-controls";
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
 * computer or on a Claude plan. Triggers are added on the bot's page once it exists. Who pays is asked only when the
 * server says the person's plan can't: nothing is chosen for them, and the bot is made once they pick.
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
  const [asksPayer, setAsksPayer] = useState(false);
  const [payer, setPayer] = useState<BotBudget>();
  const set = (change: Partial<NewBotDraft>) => {
    setDraft((now) => ({ ...now, ...change }));
    setError(null);
    // Another agent or owner may need no such choice: the server says so again if it does.
    if (change.agent || change.ownerKind) forgetPayer();
  };
  const forgetPayer = () => {
    setAsksPayer(false);
    setPayer(undefined);
  };

  const create = () => {
    const checked = newBotRequest(draft, payer);
    if ("error" in checked) return setError(checked.error);
    setBusy(true);
    setError(null);
    bots
      .create(checked.request)
      .then((bot) => {
        toast({ text: `Made ${bot.name}` });
        setDraft(blank(start));
        forgetPayer();
        onClose();
        onCreated(bot);
      })
      .catch((e: Error) => {
        if (!needsPayer(e)) return setError(e.message);
        Keyboard.dismiss();
        setPayer(undefined);
        setAsksPayer(true);
      })
      .finally(() => setBusy(false));
  };

  return (
    <Sheet visible={visible} onClose={onClose}>
      <SheetForm title="New bot" action="Make bot" onSubmit={create} disabled={!draft.name.trim() || !draft.job.trim() || (asksPayer && !payer)} busy={busy} note="It runs in the cloud. Add its triggers on its page." error={error}>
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
        {asksPayer ? (
          <SheetChoice
            label={`Your plan can't pay for a ${AGENTS.find((one) => one.id === draft.agent)?.label ?? "cloud"} bot. Who pays?`}
            options={BUDGETS}
            value={payer}
            onChange={setPayer}
          />
        ) : null}
      </SheetForm>
    </Sheet>
  );
}
