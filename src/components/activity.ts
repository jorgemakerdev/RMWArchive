import { esc, timeAgo } from "../format";
import type { LogEntry } from "../types";

export function activityRow(entry: LogEntry): string {
  const cls = entry.level === "error" ? "log-error" : entry.level === "warn" ? "log-warn" : "";
  return `<li class="${cls}"><span class="activity-time">${timeAgo(entry.at)}</span><span class="activity-msg">${esc(entry.message)}</span></li>`;
}
