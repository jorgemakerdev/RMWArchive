// Changes emit a bubbling `choicechange` event with `{ id, value }`.

import { esc } from "../format";
import { icon } from "../icons";

export interface ChoiceOption {
  value: number;
  label: string;
  desc?: string;
}

export function choiceHtml(id: string, options: ChoiceOption[], value: number): string {
  const current = options.find((o) => o.value === value) ?? options[0];
  const items = options
    .map(
      (o) => `
      <button type="button" class="choice-opt ${o.value === current.value ? "is-selected" : ""}" data-value="${o.value}" role="option">
        <span class="choice-opt-main">
          <span class="choice-opt-label">${esc(o.label)}</span>
          ${o.desc ? `<span class="choice-opt-desc">${esc(o.desc)}</span>` : ""}
        </span>
        <span class="choice-opt-check">${icon("check")}</span>
      </button>`
    )
    .join("");
  return `
  <div class="choice" data-choice-id="${esc(id)}" data-value="${current.value}">
    <button type="button" class="choice-btn" aria-haspopup="listbox" aria-expanded="false">
      <span class="choice-btn-label">${esc(current.label)}</span>
      <span class="choice-btn-caret">${icon("chevron-down")}</span>
    </button>
    <div class="choice-menu" role="listbox" hidden>${items}</div>
  </div>`;
}

function closeChoice(choice: HTMLElement) {
  choice.classList.remove("is-open");
  const menu = choice.querySelector<HTMLElement>(".choice-menu");
  if (menu) menu.hidden = true;
  choice.querySelector(".choice-btn")?.setAttribute("aria-expanded", "false");
}

export function wireChoices(root: HTMLElement | Document = document) {
  root.querySelectorAll<HTMLElement>(".choice").forEach((choice) => {
    if (choice.dataset.wired) return;
    choice.dataset.wired = "1";
    const btn = choice.querySelector<HTMLButtonElement>(".choice-btn")!;
    const menu = choice.querySelector<HTMLElement>(".choice-menu")!;
    const labelEl = choice.querySelector<HTMLElement>(".choice-btn-label")!;

    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      if (choice.classList.contains("is-open")) {
        closeChoice(choice);
        return;
      }
      document
        .querySelectorAll<HTMLElement>(".choice.is-open")
        .forEach((c) => c !== choice && closeChoice(c));
      menu.hidden = false;
      choice.classList.add("is-open");
      btn.setAttribute("aria-expanded", "true");
    });

    menu.querySelectorAll<HTMLButtonElement>(".choice-opt").forEach((opt) => {
      opt.addEventListener("click", () => {
        const value = Number(opt.dataset.value);
        choice.dataset.value = String(value);
        labelEl.textContent = opt.querySelector(".choice-opt-label")?.textContent ?? "";
        menu
          .querySelectorAll(".choice-opt")
          .forEach((o) => o.classList.toggle("is-selected", o === opt));
        closeChoice(choice);
        choice.dispatchEvent(
          new CustomEvent("choicechange", {
            bubbles: true,
            detail: { id: choice.dataset.choiceId, value },
          })
        );
      });
    });
  });

  const w = window as unknown as { __choiceWired?: boolean };
  if (!w.__choiceWired) {
    w.__choiceWired = true;
    document.addEventListener("click", (e) => {
      document.querySelectorAll<HTMLElement>(".choice.is-open").forEach((c) => {
        if (!c.contains(e.target as Node)) closeChoice(c);
      });
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        document.querySelectorAll<HTMLElement>(".choice.is-open").forEach(closeChoice);
      }
    });
  }
}

export function choiceValue(root: HTMLElement | Document, id: string): number {
  const el = root.querySelector<HTMLElement>(`.choice[data-choice-id="${CSS.escape(id)}"]`);
  return el ? Number(el.dataset.value) : 0;
}
