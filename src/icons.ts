const icons = import.meta.glob("./assets/icons/*.svg", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

export function icon(name: string, cls = ""): string {
  const raw = icons[`./assets/icons/${name}.svg`] ?? icons["./assets/icons/info.svg"] ?? "";
  // Per-icon classes support brand marks that cannot inherit currentColor.
  const classes = cls ? `icon icon-${name} ${cls}` : `icon icon-${name}`;
  return `<span class="${classes}">${raw}</span>`;
}
