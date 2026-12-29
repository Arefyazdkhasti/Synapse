import { useState, type ReactNode } from "react";
import { useAppStore } from "../../stores/useAppStore";
import {
  agentDisplayName,
  agentDotClass,
  delegationStatusBadge,
  shortenSessionId,
} from "../shared/agentMeta";
import type { AgentProvider } from "../../types/domain";

const PROVIDERS: AgentProvider[] = [
  "gemini",
  "codex",
  "claude",
  "opencode",
  "grok",
  "cursor",
];

function formatTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return String(n);
}

function CollapsibleInspectorSection({
  title,
  meta,
  defaultOpen = true,
  children,
}: {
  title: string;
  meta?: ReactNode;
  defaultOpen?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);

  return (
    <section className="flex flex-col gap-gutter-sm">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="w-full flex items-center justify-between gap-gutter-xs text-left group py-0.5 rounded hover:bg-light-surface-container/50 transition-colors"
      >
        <div className="flex items-center gap-1 min-w-0">
          <span className="material-symbols-outlined text-[15px] text-light-on-surface-variant transition-transform duration-150">
            {open ? "expand_more" : "chevron_right"}
          </span>
          <span className="font-label text-label-sm text-light-on-surface-variant">
            {title}
          </span>
        </div>
        {meta && <div className="shrink-0">{meta}</div>}
      </button>

      {open && children}
    </section>
  );
}

export function InspectorPanel() {
  const detail = useAppStore((s) => s.detail);
  const agents = useAppStore((s) => s.agents);
  const commandApprovals = useAppStore((s) => s.commandApprovals);
  const resolveCommandApproval = useAppStore((s) => s.resolveCommandApproval);
  const setInspectedSnapshot = useAppStore((s) => s.setInspectedSnapshot);
  const toggleInspector = useAppStore((s) => s.toggleInspector);

  const delegations = detail?.delegations ?? [];
  const pendingDelegations = delegations.filter((d) => d.status === "pending");
  const pendingCommandApprovals = Object.values(commandApprovals).filter(
    (a) => a.status === "pending"
  );
  const totalPending = pendingDelegations.length + pendingCommandApprovals.length;
  const focusCommand = pendingCommandApprovals[0] ?? null;
  const focusDelegation = pendingDelegations[0] ?? delegations[delegations.length - 1] ?? null;
  const latestSnapshot = detail?.snapshots[0] ?? null;
  const sessions = detail?.nativeSessions ?? [];
  const usageStats = detail?.usageStats ?? [];

  const visibleProviders = PROVIDERS.filter((provider) => {
    const info = agents.find((a) => a.id === provider);
    const hasSession = sessions.some((s) => s.agentId === provider);
    const hasUsage = usageStats.some((u) => u.agentId === provider);
    return hasSession || hasUsage || (info?.enabled ?? true);
  });

  const totalConvTokens = usageStats.reduce((sum, u) => sum + u.totalTokens, 0);

  return (
    <aside className="w-[272px] xl:w-[296px] h-full shrink-0 bg-light-surface-container-low border-l border-light-outline-variant p-gutter-lg flex flex-col gap-gutter-lg overflow-y-auto">
      {/* Inspector Header + Pending Count + Close Button */}
      <div className="flex items-center justify-between gap-gutter-xs">
        <div className="flex items-center gap-gutter-xs">
          <h2 className="font-headline text-headline-md text-light-on-surface">Inspector</h2>
          <span
            role="status"
            title="Pending approvals"
            className="inline-flex items-center justify-center min-w-[20px] h-5 px-gutter-xs rounded-full bg-light-primary/10 text-light-primary font-label text-label-sm tabular-nums"
          >
            {totalPending}
          </span>
        </div>
        <button
          type="button"
          onClick={() => toggleInspector()}
          title="Close Inspector"
          aria-label="Close Inspector"
          className="w-7 h-7 inline-flex items-center justify-center rounded hover:bg-light-surface-container text-light-on-surface-variant hover:text-light-on-surface transition-colors"
        >
          <span className="material-symbols-outlined text-[16px]">chevron_right</span>
        </button>
      </div>

      {/* Agent Usage Percentage Block */}
      <CollapsibleInspectorSection
        title="AGENT USAGE"
        meta={
          <span className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums" dir="ltr">
            {totalConvTokens > 0 ? `${formatTokens(totalConvTokens)} tok` : "0%"}
          </span>
        }
      >

        <div className="rounded-md bg-light-surface-container-lowest border border-light-outline-variant p-gutter-md flex flex-col gap-gutter-sm">
          {visibleProviders.map((provider) => {
            const stat = usageStats.find((u) => u.agentId === provider);
            const quotaPct = stat?.quotaUsedPercent ?? null;
            const sharePct =
              totalConvTokens > 0 && stat
                ? Math.round((stat.totalTokens / totalConvTokens) * 100)
                : 0;
            const ctxPct =
              stat?.contextWindow && stat.contextWindow > 0 && stat.lastTurnTokens > 0
                ? Math.min(100, Math.round((stat.lastTurnTokens / stat.contextWindow) * 100))
                : null;
            const displayPct = quotaPct !== null ? Math.round(quotaPct) : sharePct;

            return (
              <div key={provider} className="flex flex-col gap-1">
                <div className="flex items-center justify-between gap-gutter-xs">
                  <div className="flex items-center gap-1.5 min-w-0">
                    <span className={`w-2 h-2 rounded-full shrink-0 ${agentDotClass(provider)}`} />
                    <span className="font-label text-label-md text-light-on-surface truncate" dir="ltr">
                      {agentDisplayName(provider)}
                    </span>
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0" dir="ltr">
                    {stat && stat.totalTokens > 0 && (
                      <span className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums">
                        {formatTokens(stat.totalTokens)}
                        {ctxPct !== null ? ` · ${ctxPct}% ctx` : ""}
                      </span>
                    )}
                    <span className="font-mono text-mono-sm font-semibold text-light-on-surface tabular-nums min-w-[34px] text-right">
                      {displayPct}%
                    </span>
                  </div>
                </div>
                <div className="h-1.5 w-full rounded-full bg-light-surface-container overflow-hidden">
                  <div
                    className={`h-full rounded-full transition-all duration-surface-enter ${agentDotClass(
                      provider
                    )}`}
                    style={{ width: `${Math.min(100, Math.max(0, displayPct))}%` }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      </CollapsibleInspectorSection>

      {/* Approval Center Block */}
      <CollapsibleInspectorSection title="APPROVAL CENTER">
        {focusCommand ? (
          <div className="rounded-md bg-light-surface-container-lowest border border-warning/60 p-gutter-md flex flex-col gap-gutter-sm">
            <div className="flex items-center justify-between gap-gutter-xs">
              <span className="font-label text-label-lg text-light-on-surface" dir="ltr">
                Shell · {agentDisplayName(focusCommand.agentId)}
              </span>
              <span className="font-label text-label-sm text-warning">Approval Needed</span>
            </div>
            {focusCommand.command && (
              <code
                dir="ltr"
                className="rounded bg-light-surface-container-low px-2 py-1 font-mono text-mono-sm text-light-on-surface break-all"
              >
                {focusCommand.command}
              </code>
            )}
            {focusCommand.reason && (
              <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
                {focusCommand.reason}
              </p>
            )}
            <div className="flex items-center justify-end gap-1.5 pt-gutter-xs border-t border-light-outline-variant">
              <button
                type="button"
                onClick={() => void resolveCommandApproval(focusCommand.id, "decline")}
                className="px-2 py-1 rounded bg-light-surface-container-low border border-light-outline-variant font-label text-label-sm text-light-on-surface"
              >
                Reject
              </button>
              <button
                type="button"
                onClick={() => void resolveCommandApproval(focusCommand.id, "accept")}
                className="px-2 py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm"
              >
                Approve & Run
              </button>
            </div>
          </div>
        ) : focusDelegation ? (
          <div className="rounded-md bg-light-surface-container-lowest border border-light-outline-variant p-gutter-md flex flex-col gap-gutter-sm">
            <div className="flex items-center justify-between">
              <span className="font-label text-label-lg text-light-on-surface" dir="ltr">
                {agentDisplayName(focusDelegation.sourceAgent)} →{" "}
                {agentDisplayName(focusDelegation.targetAgent)}
              </span>
              <span
                className={`font-label text-label-sm ${
                  focusDelegation.status === "pending"
                    ? "text-warning"
                    : focusDelegation.status === "completed"
                    ? "text-success"
                    : focusDelegation.status === "rejected" || focusDelegation.status === "failed"
                    ? "text-light-error"
                    : "text-light-secondary"
                }`}
              >
                {delegationStatusBadge(focusDelegation.status).text}
              </span>
            </div>
            <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
              {focusDelegation.permissionScope === "read-only"
                ? `${agentDisplayName(focusDelegation.targetAgent)} access is limited to read-only repository inspection; edits are disabled.`
                : `Write access is scoped to the active workspace directory.`}
            </p>
            <div className="flex items-center justify-between pt-gutter-xs border-t border-light-outline-variant">
              <span className="font-mono text-mono-sm text-light-on-surface-variant">
                policy: {detail?.conversation.approvalPolicy ?? "manual"}
              </span>
              <span className="font-mono text-mono-sm text-light-on-surface-variant">
                scope: {focusDelegation.permissionScope}
              </span>
            </div>
          </div>
        ) : (
          <div className="rounded-md bg-light-surface-container-lowest border border-light-outline-variant p-gutter-md flex flex-col gap-gutter-sm">
            <p className="font-body text-body-sm text-light-on-surface-variant">
              No active delegation requests. Any cross-agent handoff requires your approval before execution.
            </p>
            <div className="flex items-center justify-between pt-gutter-xs border-t border-light-outline-variant">
              <span className="font-mono text-mono-sm text-light-on-surface-variant">
                policy: manual
              </span>
              <span className="font-mono text-mono-sm text-light-on-surface-variant">
                scope: read-only
              </span>
            </div>
          </div>
        )}
      </CollapsibleInspectorSection>

      {/* Context Snapshot Inspector */}
      <CollapsibleInspectorSection
        title="CONTEXT SNAPSHOT"
        meta={
          <span className="font-mono text-mono-sm text-light-on-surface-variant">
            {latestSnapshot ? latestSnapshot.id : "—"}
          </span>
        }
      >

        {latestSnapshot ? (
          <button
            type="button"
            onClick={() => setInspectedSnapshot(latestSnapshot)}
            className="w-full text-left rounded bg-light-surface-container-lowest border border-light-outline-variant p-gutter-md flex flex-col gap-gutter-sm hover:bg-light-surface-container transition-colors duration-state-change ease-state-change cursor-pointer"
          >
            <header className="w-full flex items-center justify-between gap-gutter-sm">
              <h3 className="font-headline text-headline-sm text-light-on-surface">
                Shared Context Bundle
              </h3>
              <span className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums">
                {(latestSnapshot.byteSize / 1024).toFixed(1)} KB
              </span>
            </header>
            <ul className="w-full flex flex-col gap-gutter-xs font-mono text-mono-sm text-light-on-surface-variant text-left">
              {latestSnapshot.summaryItems.slice(0, 6).map((item, idx) => (
                <li key={idx} className="truncate">
                  • {item}
                </li>
              ))}
            </ul>
          </button>
        ) : (
          <div className="rounded bg-light-surface-container-lowest border border-light-outline-variant p-gutter-md">
            <p className="font-body text-body-sm text-light-on-surface-variant">
              Send your first message to generate an inspectable context snapshot.
            </p>
          </div>
        )}
      </CollapsibleInspectorSection>

      {/* Independent Native Sessions */}
      <CollapsibleInspectorSection title="NATIVE SESSIONS">
        <div className="rounded-md bg-light-surface-container-lowest border border-light-outline-variant p-gutter-md flex flex-col gap-gutter-sm">
          {visibleProviders.map((provider) => {
            const match = sessions.find((s) => s.agentId === provider);
            return (
              <div key={provider} className="flex items-center justify-between gap-gutter-sm">
                <span className="font-label text-label-md text-light-on-surface" dir="ltr">
                  {agentDisplayName(provider)}
                </span>
                <span
                  className="font-mono text-mono-sm text-light-on-surface-variant truncate max-w-[140px]"
                  dir="ltr"
                  title={match?.nativeSessionId ?? "Not initialized"}
                >
                  {match ? shortenSessionId(match.nativeSessionId) : "—"}
                </span>
              </div>
            );
          })}
        </div>
      </CollapsibleInspectorSection>
    </aside>
  );
}
