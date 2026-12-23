import type { Bot, RunCard } from "@nexus/kit";
import { DRAWER_BOTS, botStatus, statusWord } from "@/bot-rules";
import { Initial } from "@/list";
import { NavIcon, NavRow, NavSection } from "@/nav-row";

/** A bot's chat, a page of the drawer beside Chat. `nexus` names the person's own Nexus. */
export const botChatHref = (id: string) => ({ pathname: "/bot/[id]" as const, params: { id } });

/**
 * The drawer's bots, as the desktop's sidebar has them (`apps/desktop/src/workspace/sidebar_bots.rs`): Nexus pinned on
 * top, in the Assistant's place, then a short list of the person's bots with what each is doing, "All bots" for the
 * rest, and New bot when there are none. Shown only while bots are on (`use-bots.ts`).
 */
export function BotsDrawer({ nexus, nexusPlace, others, runs, now, current, onOpen, onAll, onNew }: {
  nexus?: Bot;
  /** The organization's setting for its place (`hiddenMobilePlaces`'s `assistant`): an owner sees it marked. */
  nexusPlace: "visible" | "owner" | "hidden";
  others: Bot[];
  runs: Record<string, RunCard[]>;
  now: number;
  /** The bot whose chat is on screen. */
  current?: string;
  onOpen: (id: string) => void;
  onAll: () => void;
  onNew: () => void;
}) {
  const shown = others.slice(0, DRAWER_BOTS);
  const more = others.length - shown.length;
  const nexusWord = nexus ? statusWord(botStatus(nexus, runs[nexus.id], now)) : null;
  return (
    <>
      {/* Nexus is a bot too, and the first one: Gateway makes it on its first use, so the row is there before it lists. */}
      {nexusPlace === "hidden" ? null : (
        <NavRow
          leading={<NavIcon name="mark" />}
          label="Nexus"
          detail={nexusPlace === "owner" ? "Hidden for members" : undefined}
          stateWord={nexusWord}
          selected={current === "nexus" || (!!nexus && current === nexus.id)}
          onPress={() => onOpen("nexus")}
          accessibilityLabel={["Nexus", nexusPlace === "owner" ? "Hidden for members" : undefined, nexusWord].filter(Boolean).join(", ")}
        />
      )}
      <NavSection>Bots</NavSection>
      {shown.map((bot) => {
        const word = statusWord(botStatus(bot, runs[bot.id], now));
        return (
          <NavRow
            key={bot.id}
            leading={<Initial name={bot.name} size={22} round />}
            label={bot.name}
            stateWord={word}
            selected={current === bot.id}
            onPress={() => onOpen(bot.id)}
            accessibilityLabel={[bot.name, bot.ownerKind === "company" ? "Company bot" : undefined, word].filter(Boolean).join(", ")}
          />
        );
      })}
      {others.length ? (
        <NavRow
          leading={<NavIcon name="more" />}
          label="All bots"
          meta={more > 0 ? String(others.length) : undefined}
          onPress={onAll}
          accessibilityLabel={more > 0 ? `All bots, ${others.length}` : "All bots"}
        />
      ) : (
        <NavRow leading={<NavIcon name="plus" />} label="Make a bot" onPress={onNew} />
      )}
    </>
  );
}
