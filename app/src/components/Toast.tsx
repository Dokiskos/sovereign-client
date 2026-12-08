export type ToastKind = "error" | "info";
export type Notify = (text: string, kind?: ToastKind) => void;

export interface ToastMsg {
  id: number;
  text: string;
  kind: ToastKind;
}

export function Toast({ toast }: { toast: ToastMsg | null }) {
  return (
    <div className="toast-host" aria-live="polite">
      {toast && (
        <div key={toast.id} className={`toast toast-${toast.kind}`} role={toast.kind === "error" ? "alert" : "status"}>
          {toast.text}
        </div>
      )}
    </div>
  );
}
