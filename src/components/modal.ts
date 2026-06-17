import { esc } from "../format";
import { icon } from "../icons";

interface DialogOpts {
  title?: string;
  icon?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
}

// Escape, backdrop, close, and Cancel resolve to false.
function openDialog(message: string, opts: DialogOpts): Promise<boolean> {
  return new Promise((resolve) => {
    const overlay = document.createElement("div");
    overlay.className = "modal-overlay";
    const hasCancel = opts.cancelLabel !== undefined;
    overlay.innerHTML = `
      <div class="modal-card panel" role="dialog" aria-modal="true">
        <div class="modal-head">
          <div class="modal-title">${icon(opts.icon ?? "info")} ${esc(opts.title ?? "RMW Archive")}</div>
          <button class="topbar-iconbtn" data-role="x" title="Close">${icon("x")}</button>
        </div>
        <div class="modal-body">
          <p>${esc(message)}</p>
          <div class="modal-actions">
            ${hasCancel ? `<button class="btn" data-role="cancel">${esc(opts.cancelLabel!)}</button>` : ""}
            <button class="btn ${opts.danger ? "btn-danger" : "btn-primary"}" data-role="confirm">${esc(opts.confirmLabel ?? "OK")}</button>
          </div>
        </div>
      </div>`;
    document.body.appendChild(overlay);

    let settled = false;
    const finish = (result: boolean) => {
      if (settled) return;
      settled = true;
      overlay.remove();
      window.removeEventListener("keydown", onKey, true);
      resolve(result);
    };
    // Capture-phase Escape so this (topmost) dialog closes without disturbing
    // any modal beneath it.
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopImmediatePropagation();
        finish(false);
      }
    };
    overlay.addEventListener("click", (e) => {
      if (e.target === overlay) finish(false);
    });
    overlay.querySelector('[data-role="x"]')!.addEventListener("click", () => finish(false));
    overlay.querySelector('[data-role="cancel"]')?.addEventListener("click", () => finish(false));
    overlay.querySelector('[data-role="confirm"]')!.addEventListener("click", () => finish(true));
    window.addEventListener("keydown", onKey, true);

    // Focus Cancel on destructive prompts so a stray Enter doesn't confirm.
    const initial = opts.danger && hasCancel ? "cancel" : "confirm";
    (overlay.querySelector(`[data-role="${initial}"]`) as HTMLElement | null)?.focus();
  });
}

export function showAlert(message: string, opts: DialogOpts = {}): Promise<void> {
  return openDialog(message, { confirmLabel: "OK", ...opts }).then(() => undefined);
}

export function showConfirm(message: string, opts: DialogOpts = {}): Promise<boolean> {
  return openDialog(message, { confirmLabel: "Confirm", cancelLabel: "Cancel", ...opts });
}
