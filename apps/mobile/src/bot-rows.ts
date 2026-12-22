import type { BotListItem } from "@nexus/kit";

/**
 * The phone's bot rows. Nexus is left out. The person's own bots come first, then company bots.
 * Each set is ordered by folded name, then id. A company row carries the label Company. There is no length cap.
 */
export interface BotRow extends BotListItem {
  label: "Company" | null;
}

export function botRows(bots: readonly BotListItem[]): BotRow[] {
  return bots
    .filter((bot) => bot.kind !== "nexus")
    .sort(byName)
    .map((bot) => ({ ...bot, label: bot.ownerKind === "company" ? "Company" : null }));
}

function cmp(x: string | number, y: string | number): number {
  return x < y ? -1 : x > y ? 1 : 0;
}

function byName(a: BotListItem, b: BotListItem): number {
  const company = (bot: BotListItem) => (bot.ownerKind === "company" ? 1 : 0);
  return cmp(company(a), company(b)) || cmp(a.name.toLowerCase(), b.name.toLowerCase()) || cmp(a.id, b.id);
}
