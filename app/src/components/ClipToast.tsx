import { t } from "../i18n";

/** The "Clip saved" window at the bottom right of the screen (see clips.rs `toast`). */
export function ClipToast({ name }: { name: string }) {
  return (
    <div className="clip-toast" role="status">
      <svg viewBox="0 0 24 24" aria-hidden>
        <rect x="3.5" y="5.5" width="17" height="13" rx="2" />
        <path d="M10.5 9.5v5l4-2.5z" />
      </svg>
      <div>
        <p className="clip-toast-title">{t("Clip saved")}</p>
        <p className="clip-toast-name">{name}</p>
      </div>
    </div>
  );
}
