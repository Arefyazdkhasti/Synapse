import type {
  AgentProvider,
  AgentStatus,
  CommandApprovalStatus,
  DelegationStatus,
} from "../../types/domain";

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
    return { text: "Disabled", colorClass: "text-light-on-surface-variant opacity-70" };
  }
  if (hasPendingDelegation && status === "available") {
    return { text: "Awaiting Approval", colorClass: "text-warning" };
  }
  switch (status) {
    case "available":
      return { text: "Ready", colorClass: "text-success" };
    case "running":
      return { text: "Running", colorClass: "text-light-secondary" };
    case "authentication_required":
      return { text: "Auth Required", colorClass: "text-warning" };
    case "not_installed":
      return { text: "Not Installed", colorClass: "text-light-on-surface-variant" };
    case "configuration_error":
      return { text: "Config Error", colorClass: "text-light-error" };
    case "unavailable":
      return { text: "Standby", colorClass: "text-light-on-surface-variant" };
  }
}

export function delegationStatusBadge(status: DelegationStatus): {
  text: string;
  className: string;
} {
  switch (status) {
    case "pending":
      return {
        text: "Approval Needed",
        className: "bg-light-surface-variant text-light-on-surface-variant",
      };
    case "approved":
    case "running":
      return {
        text: "Running",
        className: "bg-light-secondary text-light-on-secondary",
      };
    case "completed":
      return {
        text: "Completed",
        className: "bg-light-tertiary-container text-light-on-tertiary-container",
      };
    case "rejected":
      return {
        text: "Rejected",
        className: "bg-light-error-container text-light-on-error-container",
      };
    case "failed":
      return {
        text: "Failed",
        className: "bg-light-error-container text-light-on-error-container",
      };
    case "cancelled":
      return {
        text: "Cancelled",
        className: "bg-light-surface-container text-light-on-surface-variant",
      };
  }
}

export function commandApprovalStatusBadge(status: CommandApprovalStatus): {
  text: string;
  className: string;
} {
  switch (status) {
    case "pending":
      return {
        text: "Approval Needed",
        className: "bg-light-surface-variant text-light-on-surface-variant",
      };
    case "approved":
      return {
        text: "Approved",
        className: "bg-light-tertiary-container text-light-on-tertiary-container",
      };
    case "approved_for_session":
      return {
        text: "Approved (Session)",
        className: "bg-light-tertiary-container text-light-on-tertiary-container",
      };
    case "rejected":
      return {
        text: "Rejected",
        className: "bg-light-error-container text-light-on-error-container",
      };
    case "cancelled":
      return {
        text: "Cancelled",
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
