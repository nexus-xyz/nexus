import type { MonthReportSetting } from "@nexus/kit";
import { useFocusEffect } from "expo-router";
import { useCallback, useState } from "react";
import { useArtifacts } from "@/auth";

/**
 * The monthly usage report's switch (`/v1/notifications/settings/month-report`), read on each visit. `setting` is null
 * until the Gateway answers, when the report does not reach this person (`applies` false), and when the read fails, as
 * on a Gateway without the setting: the row is then not shown. A change shows at once and is put back if the Gateway
 * refuses it. `wanted` false reads nothing: the screen does not show the row.
 */
export function useMonthReportSetting(wanted = true) {
  const artifacts = useArtifacts();
  const [setting, setSetting] = useState<MonthReportSetting | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useFocusEffect(
    useCallback(() => {
      if (wanted) artifacts.monthReportSetting().then(setSetting, () => setSetting(null));
    }, [artifacts, wanted]),
  );

  const set = (on: boolean) => {
    if (!setting || saving) return;
    const before = setting;
    setSetting({ ...setting, on });
    setSaving(true);
    setError(null);
    artifacts
      .setMonthReportSetting(on)
      .then(setSetting, (e: Error) => {
        setSetting(before);
        setError(e.message);
      })
      .finally(() => setSaving(false));
  };

  return { setting: setting?.applies ? setting : null, saving, error, set };
}
