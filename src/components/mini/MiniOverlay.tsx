import { useEffect, useState } from "react";
import synapseLogo from "../../assets/synapse-logo.png";
import {
  applyThemeAndFont,
  loadSavedPersianFont,
  loadSavedTheme,
} from "../../lib/preferences";
import { api, subscribeWorkspaceEvents } from "../../lib/tauri";
import { agentDisplayName, agentDotClass } from "../shared/agentMeta";
import type {
  AgentProvider,
  CommandApprovalRequest,
  DelegationRequest,
  RoutingDecisionEvent,
} from "../../types/domain";

interface MiniRunState {
  executionId: string;
  conversationId: string;
  agentId: AgentProvider;
  activity: string;
}

export function MiniOverlay() {
  const [runs, setRuns] = useState<Record<string, MiniRunState>>({});
  const [routingDecision, setRoutingDecision] = useState<RoutingDecisionEvent | null>(null);
  const [pendingDelegations, setPendingDelegations] = useState<DelegationRequest[]>([]);
  const [pendingCommandApprovals, setPendingCommandApprovals] = useState<
    CommandApprovalRequest[]
  >([]);
  const [activeAgentCount, setActiveAgentCount] = useState(0);

  const hydrate = async () => {
    try {
      const live = await api.getLiveStatus();
      setActiveAgentCount(live.activeAgentCount);
      setPendingDelegations(live.pendingDelegations);
      setPendingCommandApprovals(live.pendingCommandApprovals);
      setRuns((prev) => {
        const next: Record<string, MiniRunState> = {};
        for (const r of live.runningExecutions) {
          next[r.executionId] = prev[r.executionId] ?? {
            executionId: r.executionId,
            conversationId: r.conversationId,
            agentId: r.agentId,
            activity: "Processing...",
          };
        }
        return next;
      });
    } catch {
      // Ignore transient IPC init timing
    }
  };

  useEffect(() => {
    document.documentElement.classList.add("mini-transparent");
    document.body.classList.add("mini-transparent");
    applyThemeAndFont(loadSavedTheme(), loadSavedPersianFont());
    hydrate();

    let unlisten: (() => void) | undefined;
    subscribeWorkspaceEvents({
      onExecutionState: (execState) => {
        if (execState.status === "running") {
          setRoutingDecision(null);
          setRuns((prev) => ({
            ...prev,
            [execState.executionId]: {
              executionId: execState.executionId,
              conversationId: execState.conversationId,
              agentId: execState.agentId,
              activity: "Running...",
            },
          }));
        } else {
          setRuns((prev) => {
            const copy = { ...prev };
            delete copy[execState.executionId];
            return copy;
          });
          hydrate();
        }
      },
      onRoutingDecision: (decision) => {
        setRoutingDecision(decision);
      },
      onToolActivity: (tool) => {
        setRuns((prev) => {
          const existing = prev[tool.executionId];
          if (!existing) return prev;
          return {
            ...prev,
            [tool.executionId]: {
              ...existing,
              activity: tool.summary,
            },
          };
        });
      },
      onStreamDelta: (delta) => {
        setRuns((prev) => {
          const existing = prev[delta.executionId];
          if (!existing) return prev;
          return {
            ...prev,
            [delta.executionId]: {
              ...existing,
              activity: "Streaming response...",
            },
          };
        });
      },
      onEvent: (ev) => {
        if (ev.eventType.startsWith("agent.delegation.")) {
          hydrate();
        }
      },
      onDecisionNeeded: () => {
        hydrate();
      },
      onCommandApproval: () => {
        hydrate();
      },
      onPreferencesChanged: (prefs) => {
        applyThemeAndFont(prefs.theme, prefs.persianFont);
      },
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      document.documentElement.classList.remove("mini-transparent");
      document.body.classList.remove("mini-transparent");
      if (unlisten) unlisten();
    };
  }, []);

  const runList = Object.values(runs);
  const topRun = runList[0] ?? null;
  const topCommandApproval = pendingCommandApprovals[0] ?? null;
  const topDecision = pendingDelegations[0] ?? null;
  const hasAlert = topDecision !== null || topCommandApproval !== null;
  const isBusy = runList.length > 0 || routingDecision !== null;

  return (
    <div className="group h-screen w-screen bg-transparent select-none flex flex-col items-center justify-center gap-2 p-2">
      {/* Subtle hover-only close pill */}
      <button
        type="button"
        onClick={() => api.hideMiniWindow()}
        title="Hide Mini"
        className="absolute top-1.5 right-2 z-20 w-5 h-5 rounded-full bg-light-surface-container-lowest border border-light-outline-variant shadow-sm inline-flex items-center justify-center text-light-on-surface-variant hover:text-light-error opacity-0 group-hover:opacity-100 transition-opacity duration-state-change"
      >
        <span className="material-symbols-outlined text-[12px]">close</span>
      </button>

      {/* Floating Animated Synapse Logo (draggable across screen) */}
      <div
        data-tauri-drag-region
        onDoubleClick={() => api.focusMainWindow()}
        title="Drag to move · Double-click to open Synapse"
        className="relative flex items-center justify-center cursor-grab active:cursor-grabbing"
      >
        {/* Smooth ambient orbital ring when running or awaiting decision */}
        {(isBusy || hasAlert) && (
          <span
            data-tauri-drag-region
            className={`pointer-events-none absolute -inset-2 rounded-[22px] opacity-80 animate-synapse-orbit ${
              hasAlert
                ? "bg-[conic-gradient(from_0deg,transparent_0%,rgba(245,158,11,0.65)_50%,transparent_100%)]"
                : "bg-[conic-gradient(from_0deg,transparent_0%,rgba(0,184,123,0.65)_50%,transparent_100%)] dark:bg-[conic-gradient(from_0deg,transparent_0%,rgba(0,217,146,0.75)_50%,transparent_100%)]"
            }`}
            style={{ filter: "blur(5px)" }}
          />
        )}

        <img
          data-tauri-drag-region
          src={synapseLogo}
          alt="Synapse"
          draggable={false}
          className={`relative w-14 h-14 object-contain drop-shadow-[0_8px_16px_rgba(0,0,0,0.22)] dark:drop-shadow-[0_0_8px_rgba(0,217,146,0.35)] ${
            isBusy || hasAlert ? "animate-synapse-active" : "animate-synapse-idle"
          }`}
        />
      </div>

      {/* Who & What Status Text Below the Logo (solid non-transparent pill) */}
      {topCommandApproval ? (
        <button
          type="button"
          onClick={() => api.focusMainWindow()}
          className="max-w-[228px] px-3 py-1.5 rounded-full bg-light-surface-container-lowest dark:bg-light-surface-container-low border border-warning shadow-md emerald-panel-shadow flex items-center gap-1.5 hover:bg-light-surface-container transition-colors"
        >
          <span className="w-2 h-2 rounded-full bg-warning animate-pulse shrink-0" />
          <span className="font-label text-label-sm text-light-on-surface truncate">
            Approve: {agentDisplayName(topCommandApproval.agentId)} ·{" "}
            {topCommandApproval.command ?? "Shell command"}
          </span>
        </button>
      ) : topDecision ? (
        <button
          type="button"
          onClick={() => api.focusMainWindow()}
          className="max-w-[228px] px-3 py-1.5 rounded-full bg-light-surface-container-lowest dark:bg-light-surface-container-low border border-warning shadow-md emerald-panel-shadow flex items-center gap-1.5 hover:bg-light-surface-container transition-colors"
        >
          <span className="w-2 h-2 rounded-full bg-warning animate-pulse shrink-0" />
          <span className="font-label text-label-sm text-light-on-surface truncate">
            Decision:{" "}
            <span>
              {agentDisplayName(topDecision.sourceAgent)} →{" "}
              {agentDisplayName(topDecision.targetAgent)}
            </span>
          </span>
        </button>
      ) : topRun ? (
        <div
          onClick={() => api.focusMainWindow()}
          role="button"
          tabIndex={0}
          onKeyDown={(e) => {
            if (e.key === "Enter") api.focusMainWindow();
          }}
          className="max-w-[228px] px-3 py-1.5 rounded-full bg-light-surface-container-lowest dark:bg-light-surface-container-low border border-light-outline-variant dark:border-light-primary/60 shadow-md emerald-panel-shadow flex items-center gap-1.5 cursor-pointer hover:bg-light-surface-container transition-colors"
        >
          <span className={`w-2 h-2 rounded-full shrink-0 emerald-signal-glow ${agentDotClass(topRun.agentId)}`} />
          <span className="font-headline text-label-md text-light-on-surface shrink-0">
            {agentDisplayName(topRun.agentId)}
          </span>
          <span className="text-light-outline-variant">·</span>
          <span className="font-body text-body-sm text-light-on-surface-variant truncate">
            {runList.length > 1 ? `+${runList.length - 1} · ${topRun.activity}` : topRun.activity}
          </span>
        </div>
      ) : routingDecision ? (
        <div
          onClick={() => api.focusMainWindow()}
          role="button"
          tabIndex={0}
          onKeyDown={(e) => {
            if (e.key === "Enter") api.focusMainWindow();
          }}
          className="max-w-[228px] px-3 py-1.5 rounded-full bg-light-surface-container-lowest dark:bg-light-surface-container-low border border-light-primary/60 shadow-md emerald-panel-shadow flex items-center gap-1.5 cursor-pointer hover:bg-light-surface-container transition-colors"
        >
          <span className="w-2 h-2 rounded-full bg-light-primary animate-pulse shrink-0" />
          <span className="font-headline text-label-md text-light-on-surface shrink-0">
            Auto
          </span>
          <span className="text-light-outline-variant">·</span>
          <span className="font-body text-body-sm text-light-on-surface-variant truncate">
            {routingDecision.stage === "selected" && routingDecision.agentName
              ? `Starting ${routingDecision.agentName}...`
              : "Choosing best model..."}
          </span>
        </div>
      ) : (
        <button
          type="button"
          onClick={() => api.focusMainWindow()}
          className="max-w-[228px] px-3 py-1.5 rounded-full bg-light-surface-container-lowest dark:bg-light-surface-container-low border border-light-outline-variant shadow-md emerald-panel-shadow flex items-center gap-1.5 hover:bg-light-surface-container transition-colors"
        >
          <span className="w-2 h-2 rounded-full bg-success emerald-signal-glow shrink-0" />
          <span className="font-label text-label-sm text-light-on-surface truncate">
            Synapse Ready ({activeAgentCount})
          </span>
        </button>
      )}
    </div>
  );
}
