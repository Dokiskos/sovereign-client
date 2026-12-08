import { useEffect, useState } from "react";
import { onUpdateStatus, updateStatus, type UpdateStatus } from "./api";
import { t } from "./i18n";

/** The updater's live state: the stored one first, then every "update-status". */
export function useUpdateStatus() {
  const [status, setStatus] = useState<UpdateStatus>();
  useEffect(() => {
    let live = true;
    const off = onUpdateStatus((s) => live && setStatus(s));
    // Read after listening, so no change between the two is missed.
    off
      .then(updateStatus)
      .then((s) => live && setStatus((cur) => cur ?? s))
      .catch(() => {}); // cosmetic: the result text just stays empty
    return () => {
      live = false;
      off.then((f) => f()).catch(() => {});
    };
  }, []);
  return status;
}

export function statusText(s?: UpdateStatus): string {
  switch (s?.state) {
    case "checking":
      return t("Checking…");
    case "uptodate":
      return t("You're up to date");
    case "downloading":
      return t("Downloading {v}…", { v: s.version ?? "" });
    case "ready":
      return t("Update ready");
    case "error":
      return s.message ?? t("Update failed");
    default:
      return "";
  }
}
