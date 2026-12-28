import type { AgentProvider, AgentStatus, DelegationStatus } from "../../types/domain";

export function agentDotClass(agent: AgentProvider): string {
  switch (agent) {
    case "gemini":
      return "bg-agent-gemini";
    case "codex":
      return "bg-agent-codex";
    case "claude":
      return "bg-agent-claude";
    case "opencode":
      return "bg-agent-opencode";
    case "grok":
      return "bg-agent-grok";
    case "cursor":
      return "bg-agent-cursor";
  }
}

export function agentDisplayName(agent: AgentProvider): string {
  switch (agent) {
    case "gemini":
      return "Gemini";
    case "codex":
      return "Codex";
    case "claude":
      return "Claude";
    case "opencode":
      return "OpenCode";
    case "grok":
      return "Grok Build";
    case "cursor":
      return "Cursor";
  }
}

export function agentStatusLabel(
  status: AgentStatus,
  hasPendingDelegation = false,
  enabled = true
): {
  text: string;
  colorClass: string;
} {
  if (!enabled) {
    return { text: "غیرفعال", colorClass: "text-light-on-surface-variant opacity-70" };
  }
  if (hasPendingDelegation && status === "available") {
    return { text: "در انتظار تأیید", colorClass: "text-warning" };
  }
  switch (status) {
    case "available":
      return { text: "آماده", colorClass: "text-success" };
    case "running":
      return { text: "در حال اجرا", colorClass: "text-light-secondary" };
    case "authentication_required":
      return { text: "نیاز به احراز هویت", colorClass: "text-warning" };
    case "not_installed":
      return { text: "نصب نشده", colorClass: "text-light-on-surface-variant" };
    case "configuration_error":
      return { text: "خطای پیکربندی", colorClass: "text-light-error" };
    case "unavailable":
      return { text: "آماده‌باش", colorClass: "text-light-on-surface-variant" };
  }
}

export function delegationStatusBadge(status: DelegationStatus): {
  text: string;
  className: string;
} {
  switch (status) {
    case "pending":
      return {
        text: "نیاز به تأیید",
        className: "bg-light-surface-variant text-light-on-surface-variant",
      };
    case "approved":
    case "running":
      return {
        text: "در حال اجرا",
        className: "bg-light-secondary text-light-on-secondary",
      };
    case "completed":
      return {
        text: "تأیید و اجرا شد",
        className: "bg-light-tertiary text-light-on-tertiary",
      };
    case "rejected":
      return {
        text: "رد شد",
        className: "bg-light-error-container text-light-on-error-container",
      };
    case "failed":
      return {
        text: "خطا در اجرا",
        className: "bg-light-error-container text-light-on-error-container",
      };
    case "cancelled":
      return {
        text: "لغو شد",
        className: "bg-light-surface-container text-light-on-surface-variant",
      };
  }
}

export function formatShortTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false });
}

export function shortenSessionId(id: string): string {
  if (id.length <= 10) return id;
  return id.slice(0, 8);
}
