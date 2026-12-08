import { updateApply, updateLater } from "../api";
import { useUpdateStatus } from "../update";
import type { Notify } from "./Toast";
import { t } from "../i18n";

/** Offers a downloaded update; "Later" leaves it to be installed when the app quits. */
export function UpdateBanner({ notify }: { notify: Notify }) {
  const status = useUpdateStatus();
  // The backend keeps "ready" while the update is good and remembers "Later" for the session.
  if (status?.state !== "ready" || !status.version || status.dismissed) return null;
  const version = status.version;
  return (
    <div className="update-banner" role="status">
      <span>{t("Sovereign Client {v} is ready", { v: version })}</span>
      <button className="btn-primary" onClick={() => updateApply().catch((e) => notify(String(e)))}>
        {t("Restart to update")}
      </button>
      <button className="btn" onClick={() => updateLater(version).catch((e) => notify(String(e)))}>
        {t("Later")}
      </button>
    </div>
  );
}
