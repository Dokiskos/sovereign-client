import { useEffect, useState } from "react";

import { onVoiceMic, voiceListening } from "../api";
import { t } from "../i18n";

/** A mic in the top bar while clips listen for a spoken phrase. */
export function MicIndicator() {
  const [on, setOn] = useState(false);
  useEffect(() => {
    voiceListening().then(setOn).catch(() => {});
    const off = onVoiceMic(setOn);
    return () => void off.then((f) => f()).catch(() => {});
  }, []);
  if (!on) return null;
  const label = t("Listening for clip phrases");
  return (
    <span className="mic-on" role="status" aria-label={label} title={label}>
      <svg viewBox="0 0 24 24" aria-hidden>
        <rect x="9" y="3.5" width="6" height="11" rx="3" />
        <path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v2.5" />
      </svg>
    </span>
  );
}
