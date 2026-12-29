import { create } from "zustand";
import { api } from "../lib/tauri";
import {
  loadSavedAdvisorMode,
  loadSavedEditor,
  loadSavedHybridAiRouter,
  loadSavedPersianFont,
  loadSavedTheme,
  saveAndBroadcastPreferences,
  saveSavedAdvisorMode,
  saveSavedEditor,
  saveSavedHybridAiRouter,
  type AppTheme,
  type PersianFont,
  type PreferredEditor,
} from "../lib/preferences";
import type {
  AgentInfo,
  AgentModelOption,
  AgentProvider,
  CanonicalEvent,
  CommandApprovalDecision,
  CommandApprovalRequest,
  CommandApprovalStatus,
  ContextSnapshot,
  ConversationDetail,
  ConversationSummary,
  DecisionNeededEvent,
  ExecutionStateChangedEvent,
  RoutingDecisionEvent,
  RoutingMode,
  StreamDeltaEvent,
  ToolActivityEvent,
  Workspace,
} from "../types/domain";

export interface AutoRoutingState {
  conversationId: string;
  stage: "analyzing" | "selected";
  startedAtMs: number;
  agentId?: AgentProvider | null;
  agentName?: string | null;
  modelDisplayName?: string | null;
  reason?: string | null;
  source?: string | null;
}

export interface ActiveStreamBuffer {
  executionId: string;
  agentId: AgentProvider;
  text: string;
  tools: ToolActivityEvent[];
  startedAtMs: number;
  modelDisplayName?: string | null;
  routingReason?: string | null;
  autoRouted?: boolean;
}

interface AppState {
  loading: boolean;
  probingAgents: boolean;
  errorBanner: string | null;
  decisionBanner: DecisionNeededEvent | null;
  miniVisible: boolean;

  workspaces: Workspace[];
  activeWorkspaceId: string | null;
  workspaceFiles: string[];

  agents: AgentInfo[];
  agentModels: Partial<Record<AgentProvider, AgentModelOption[]>>;
  loadingModels: boolean;
  conversations: ConversationSummary[];
  activeConversationId: string | null;
  detail: ConversationDetail | null;

  streamingBuffers: Record<string, ActiveStreamBuffer>;
  autoRoutingState: AutoRoutingState | null;
  commandApprovals: Record<string, CommandApprovalRequest>;
  selectedAgent: AgentProvider;
  routingMode: RoutingMode;
  selectedFiles: string[];

  showAgentSettings: boolean;
  showFilePicker: boolean;
  inspectedSnapshot: ContextSnapshot | null;

  showSidebar: boolean;
  showInspector: boolean;
  executionScope: "read-only" | "workspace-write";
  hybridAiRouter: boolean;
  advisorMode: boolean;
  toggleSidebar: () => void;
  toggleInspector: () => void;
  setExecutionScope: (scope: "read-only" | "workspace-write") => void;
  setRoutingMode: (mode: RoutingMode) => void;
  setHybridAiRouter: (enabled: boolean) => void;
  setAdvisorMode: (enabled: boolean) => void;

  theme: AppTheme;
  persianFont: PersianFont;
  preferredEditor: PreferredEditor;
  setTheme: (theme: AppTheme) => void;
  setPersianFont: (font: PersianFont) => void;
  setPreferredEditor: (editor: PreferredEditor) => void;

  setErrorBanner: (msg: string | null) => void;
  setDecisionBanner: (d: DecisionNeededEvent | null) => void;
  setMiniVisible: (visible: boolean) => void;
  toggleMini: () => Promise<void>;
  setSelectedAgent: (agent: AgentProvider) => void;
  toggleSelectedFile: (path: string) => void;
  clearSelectedFiles: () => void;
  setShowAgentSettings: (open: boolean) => void;
  setShowFilePicker: (open: boolean) => void;
  setInspectedSnapshot: (snap: ContextSnapshot | null) => void;

  init: () => Promise<void>;
  selectWorkspace: (workspaceId: string) => Promise<void>;
  addWorkspace: (rootPath: string) => Promise<void>;
  removeWorkspace: (workspaceId: string) => Promise<void>;

  selectConversation: (conversationId: string) => Promise<void>;
  createConversation: (title?: string) => Promise<ConversationSummary | null>;
  renameConversation: (conversationId: string, title: string) => Promise<void>;
  deleteConversation: (conversationId: string) => Promise<void>;

  sendMessage: (
    content: string,
    overrides?: {
      autoRoute?: boolean;
      modelOverride?: string | null;
      selectedAgentOverride?: AgentProvider;
    }
  ) => Promise<void>;
  cancelExecutions: () => Promise<void>;
  approveDelegation: (delegationId: string) => Promise<void>;
  rejectDelegation: (delegationId: string) => Promise<void>;
  resolveCommandApproval: (
    approvalId: string,
    decision: CommandApprovalDecision
  ) => Promise<void>;

  refreshAgents: () => Promise<void>;
  loadAgentModels: (agentId?: AgentProvider) => Promise<void>;
  saveAgentConfig: (params: {
    agentId: AgentProvider;
    customExecutablePath: string | null;
    defaultModel: string | null;
    enabled: boolean;
  }) => Promise<void>;

  handleCanonicalEvent: (ev: CanonicalEvent) => void;
  handleStreamDelta: (delta: StreamDeltaEvent) => void;
  handleToolActivity: (tool: ToolActivityEvent) => void;
  handleExecutionState: (state: ExecutionStateChangedEvent) => void;
  handleCommandApproval: (approval: CommandApprovalRequest) => void;
  handleRoutingDecision: (decision: RoutingDecisionEvent) => void;
  handleSnapshot: (snap: ContextSnapshot) => void;
}

export const useAppStore = create<AppState>((set, get) => ({
  loading: true,
  probingAgents: false,
  errorBanner: null,
  decisionBanner: null,
  miniVisible: false,

  workspaces: [],
  activeWorkspaceId: null,
  workspaceFiles: [],

  agents: [],
  agentModels: {},
  loadingModels: false,
  conversations: [],
  activeConversationId: null,
  detail: null,

  streamingBuffers: {},
  autoRoutingState: null,
  commandApprovals: {},
  selectedAgent: "gemini",
  routingMode: "manual",
  selectedFiles: [],

  showAgentSettings: false,
  showFilePicker: false,
  inspectedSnapshot: null,

  showSidebar: true,
  showInspector: true,
  executionScope: "workspace-write",
  hybridAiRouter: loadSavedHybridAiRouter(),
  advisorMode: loadSavedAdvisorMode(),
  toggleSidebar: () => set((s) => ({ showSidebar: !s.showSidebar })),
  toggleInspector: () => set((s) => ({ showInspector: !s.showInspector })),
  setExecutionScope: (executionScope) => set({ executionScope }),
  setRoutingMode: (routingMode) => set({ routingMode }),
  setHybridAiRouter: (hybridAiRouter) => {
    saveSavedHybridAiRouter(hybridAiRouter);
    set({ hybridAiRouter });
  },
  setAdvisorMode: (advisorMode) => {
    saveSavedAdvisorMode(advisorMode);
    set({ advisorMode });
  },

  theme: loadSavedTheme(),
  persianFont: loadSavedPersianFont(),
  preferredEditor: loadSavedEditor(),
  setTheme: (theme) => {
    const font = get().persianFont;
    saveAndBroadcastPreferences(theme, font);
    set({ theme });
  },
  setPersianFont: (persianFont) => {
    const theme = get().theme;
    saveAndBroadcastPreferences(theme, persianFont);
    set({ persianFont });
  },
  setPreferredEditor: (preferredEditor) => {
    saveSavedEditor(preferredEditor);
    set({ preferredEditor });
  },

  setErrorBanner: (msg) => set({ errorBanner: msg }),
  setDecisionBanner: (d) => set({ decisionBanner: d }),
  setMiniVisible: (visible) => set({ miniVisible: visible }),
  toggleMini: async () => {
    try {
      const visible = await api.toggleMiniWindow();
      set({ miniVisible: visible });
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },
  setSelectedAgent: (agent) => set({ selectedAgent: agent }),
  toggleSelectedFile: (path) =>
    set((s) => ({
      selectedFiles: s.selectedFiles.includes(path)
        ? s.selectedFiles.filter((f) => f !== path)
        : [...s.selectedFiles, path],
    })),
  clearSelectedFiles: () => set({ selectedFiles: [] }),
  setShowAgentSettings: (open) => {
    set({ showAgentSettings: open });
    if (open && Object.keys(get().agentModels).length === 0) {
      void get().loadAgentModels();
    }
  },
  setShowFilePicker: (open) => set({ showFilePicker: open }),
  setInspectedSnapshot: (snap) => set({ inspectedSnapshot: snap }),

  init: async () => {
    set({ loading: true, errorBanner: null });
    try {
      const boot = await api.bootstrapApp();
      const firstWs = boot.workspaces[0] ?? null;
      const filteredConvs = firstWs
        ? boot.conversations.filter((c) => c.workspaceId === firstWs.id)
        : boot.conversations;
      const firstConv = filteredConvs[0] ?? boot.conversations[0] ?? null;

      let detail: ConversationDetail | null = null;
      if (firstConv) {
        detail = await api.getConversationDetail(firstConv.id);
      }

      let workspaceFiles: string[] = [];
      if (firstWs) {
        workspaceFiles = await api.listWorkspaceFiles(firstWs.id).catch(() => []);
      }

      const firstAvailable =
        boot.agents.find((a) => a.enabled && a.status === "available")?.id ??
        boot.agents.find((a) => a.enabled)?.id ??
        "gemini";

      const liveStatus = await api.getLiveStatus().catch(() => null);
      const initialApprovals: Record<string, CommandApprovalRequest> = {};
      if (liveStatus) {
        for (const a of liveStatus.pendingCommandApprovals) {
          initialApprovals[a.id] = a;
        }
      }

      set({
        loading: false,
        workspaces: boot.workspaces,
        activeWorkspaceId: firstWs?.id ?? null,
        workspaceFiles,
        agents: boot.agents,
        conversations: filteredConvs,
        activeConversationId: firstConv?.id ?? null,
        detail,
        selectedAgent: firstAvailable,
        commandApprovals: initialApprovals,
      });
      void get().loadAgentModels();
    } catch (err) {
      set({
        loading: false,
        errorBanner: err instanceof Error ? err.message : String(err),
      });
    }
  },

  selectWorkspace: async (workspaceId) => {
    set({ activeWorkspaceId: workspaceId, selectedFiles: [], errorBanner: null });
    try {
      const [convs, files] = await Promise.all([
        api.listConversations(workspaceId),
        api.listWorkspaceFiles(workspaceId).catch(() => []),
      ]);
      const firstConv = convs[0] ?? null;
      const detail = firstConv ? await api.getConversationDetail(firstConv.id) : null;
      set({
        conversations: convs,
        workspaceFiles: files,
        activeConversationId: firstConv?.id ?? null,
        detail,
      });
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  addWorkspace: async (rootPath) => {
    set({ errorBanner: null });
    try {
      const ws = await api.createWorkspace(rootPath);
      const workspaces = [ws, ...get().workspaces.filter((w) => w.id !== ws.id)];
      set({ workspaces });
      await get().selectWorkspace(ws.id);
      if (get().conversations.length === 0) {
        await get().createConversation();
      }
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  removeWorkspace: async (workspaceId) => {
    try {
      await api.deleteWorkspace(workspaceId);
      const remaining = get().workspaces.filter((w) => w.id !== workspaceId);
      set({ workspaces: remaining });
      if (get().activeWorkspaceId === workspaceId) {
        if (remaining[0]) {
          await get().selectWorkspace(remaining[0].id);
        } else {
          const convs = await api.listConversations(null);
          const first = convs[0] ?? null;
          const detail = first ? await api.getConversationDetail(first.id) : null;
          set({
            activeWorkspaceId: null,
            workspaceFiles: [],
            conversations: convs,
            activeConversationId: first?.id ?? null,
            detail,
          });
        }
      }
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  selectConversation: async (conversationId) => {
    set({ errorBanner: null });
    try {
      const detail = await api.getConversationDetail(conversationId);
      set({ activeConversationId: conversationId, detail });
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  createConversation: async (title) => {
    set({ errorBanner: null });
    try {
      const wsId = get().activeWorkspaceId;
      const conv = await api.createConversation(wsId, title);
      const detail = await api.getConversationDetail(conv.id);
      set((s) => ({
        conversations: [conv, ...s.conversations],
        activeConversationId: conv.id,
        detail,
      }));
      return conv;
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
      return null;
    }
  },

  renameConversation: async (conversationId, title) => {
    try {
      await api.renameConversation(conversationId, title);
      set((s) => ({
        conversations: s.conversations.map((c) =>
          c.id === conversationId ? { ...c, title } : c
        ),
        detail:
          s.detail && s.detail.conversation.id === conversationId
            ? { ...s.detail, conversation: { ...s.detail.conversation, title } }
            : s.detail,
      }));
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  deleteConversation: async (conversationId) => {
    try {
      await api.deleteConversation(conversationId);
      const remaining = get().conversations.filter((c) => c.id !== conversationId);
      if (get().activeConversationId === conversationId) {
        const next = remaining[0] ?? null;
        const detail = next ? await api.getConversationDetail(next.id) : null;
        set({
          conversations: remaining,
          activeConversationId: next?.id ?? null,
          detail,
        });
      } else {
        set({ conversations: remaining });
      }
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  sendMessage: async (content, overrides) => {
    set({ errorBanner: null });
    let convId = get().activeConversationId;
    if (!convId) {
      const created = await get().createConversation();
      if (!created) return;
      convId = created.id;
    }

    const explicitAuto = /^\/auto(\s|$)/i.test(content.trim());
    const explicitOtherSlash =
      content.trimStart().startsWith("/") && !explicitAuto;
    const isAuto =
      overrides?.autoRoute ??
      (explicitAuto || (get().routingMode === "auto" && !explicitOtherSlash));

    if (isAuto) {
      set({
        autoRoutingState: {
          conversationId: convId,
          stage: "analyzing",
          startedAtMs: Date.now(),
        },
      });
    }

    try {
      await api.sendMessage({
        conversationId: convId,
        content,
        selectedAgent: overrides?.selectedAgentOverride ?? get().selectedAgent,
        selectedFiles: get().selectedFiles,
        executionScope: get().executionScope,
        autoRoute: isAuto,
        modelOverride: overrides?.modelOverride ?? null,
        useAiRouter: get().hybridAiRouter,
      });
    } catch (err) {
      set((s) => ({
        errorBanner: err instanceof Error ? err.message : String(err),
        autoRoutingState:
          s.autoRoutingState?.conversationId === convId ? null : s.autoRoutingState,
      }));
    }
  },

  cancelExecutions: async () => {
    const convId = get().activeConversationId;
    if (!convId) return;
    try {
      await api.cancelConversationExecutions(convId);
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  approveDelegation: async (delegationId) => {
    set({ errorBanner: null });
    try {
      await api.approveDelegation(delegationId);
      if (get().decisionBanner?.delegationId === delegationId) {
        set({ decisionBanner: null });
      }
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  rejectDelegation: async (delegationId) => {
    set({ errorBanner: null });
    try {
      await api.rejectDelegation(delegationId);
      if (get().decisionBanner?.delegationId === delegationId) {
        set({ decisionBanner: null });
      }
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  resolveCommandApproval: async (approvalId, decision) => {
    set({ errorBanner: null });
    try {
      await api.resolveCommandApproval(approvalId, decision);
    } catch (err) {
      set({ errorBanner: err instanceof Error ? err.message : String(err) });
    }
  },

  refreshAgents: async () => {
    set({ probingAgents: true });
    try {
      const agents = await api.probeAgents();
      set({ agents, probingAgents: false });
    } catch (err) {
      set({
        probingAgents: false,
        errorBanner: err instanceof Error ? err.message : String(err),
      });
    }
  },

  loadAgentModels: async (agentId) => {
    set({ loadingModels: true });
    try {
      if (agentId) {
        const models = await api.listAgentModels(agentId);
        set((s) => ({
          loadingModels: false,
          agentModels: { ...s.agentModels, [agentId]: models },
        }));
      } else {
        const all = await api.listAllAgentModels();
        set({ agentModels: all, loadingModels: false });
      }
    } catch {
      set({ loadingModels: false });
    }
  },

  saveAgentConfig: async (params) => {
    set({ probingAgents: true, errorBanner: null });
    try {
      const agents = await api.updateAgentConfig(params);
      const currentSelected = get().selectedAgent;
      const selectedStillEnabled = agents.some(
        (a) => a.id === currentSelected && a.enabled
      );
      const nextSelected = selectedStillEnabled
        ? currentSelected
        : agents.find((a) => a.enabled && a.status === "available")?.id ??
          agents.find((a) => a.enabled)?.id ??
          currentSelected;
      set({ agents, probingAgents: false, selectedAgent: nextSelected });
      void get().loadAgentModels(params.agentId);
    } catch (err) {
      set({
        probingAgents: false,
        errorBanner: err instanceof Error ? err.message : String(err),
      });
    }
  },

  handleCanonicalEvent: (ev) => {
    const { activeConversationId, activeWorkspaceId } = get();
    if (ev.conversationId === activeConversationId) {
      set((s) => {
        if (!s.detail || s.detail.conversation.id !== ev.conversationId) return s;
        if (s.detail.events.some((e) => e.id === ev.id)) return s;

        const nextEvents = [...s.detail.events, ev];
        const nextBuffers = { ...s.streamingBuffers };
        const nextApprovals = { ...s.commandApprovals };
        let nextAutoRouting = s.autoRoutingState;

        if (ev.eventType === "agent.command_approval.requested" && ev.payload.approval) {
          const appr = ev.payload.approval as CommandApprovalRequest;
          if (!nextApprovals[appr.id]) {
            nextApprovals[appr.id] = appr;
          }
        }
        if (ev.eventType === "agent.command_approval.resolved") {
          const approvalId = String(ev.payload.approvalId ?? "");
          const status = ev.payload.status as CommandApprovalStatus | undefined;
          if (approvalId && status && nextApprovals[approvalId]) {
            nextApprovals[approvalId] = {
              ...nextApprovals[approvalId],
              status,
            };
          }
        }

        if (ev.eventType === "agent.turn.started" && ev.executionId) {
          const meta = ev.payload.routingMeta as
            | {
                autoRouted?: boolean;
                modelDisplayName?: string;
                modelId?: string;
                reason?: string;
              }
            | null
            | undefined;
          const agentId = (ev.payload.agentId ?? ev.actorId) as AgentProvider;
          const existing = nextBuffers[ev.executionId] ?? {
            executionId: ev.executionId,
            agentId,
            text: "",
            tools: [],
            startedAtMs: Date.now(),
          };
          nextBuffers[ev.executionId] = {
            ...existing,
            autoRouted: meta?.autoRouted,
            modelDisplayName: meta?.modelDisplayName ?? meta?.modelId ?? null,
            routingReason: meta?.reason ?? null,
          };
          if (nextAutoRouting?.conversationId === ev.conversationId) {
            nextAutoRouting = null;
          }
        }

        if (
          ev.executionId &&
          (ev.eventType === "agent.message.completed" ||
            ev.eventType === "agent.execution.cancelled" ||
            ev.eventType === "agent.execution.failed")
        ) {
          delete nextBuffers[ev.executionId];
          if (nextAutoRouting?.conversationId === ev.conversationId) {
            nextAutoRouting = null;
          }
        }

        return {
          detail: {
            ...s.detail,
            events: nextEvents,
          },
          streamingBuffers: nextBuffers,
          commandApprovals: nextApprovals,
          autoRoutingState: nextAutoRouting,
        };
      });

      // Refresh full detail when structural records (delegations/sessions/title) change
      if (
        ev.eventType.startsWith("agent.delegation.") ||
        ev.eventType === "agent.message.completed" ||
        ev.eventType === "message.created"
      ) {
        api
          .getConversationDetail(ev.conversationId)
          .then((fresh) => {
            if (get().activeConversationId === ev.conversationId) {
              set({ detail: fresh });
            }
          })
          .catch(() => {});
      }
    }

    // Refresh sidebar conversation list metadata
    api
      .listConversations(activeWorkspaceId)
      .then((convs) => set({ conversations: convs }))
      .catch(() => {});
  },

  handleStreamDelta: (delta) => {
    if (delta.conversationId !== get().activeConversationId) return;
    set((s) => {
      const existing = s.streamingBuffers[delta.executionId] ?? {
        executionId: delta.executionId,
        agentId: delta.agentId,
        text: "",
        tools: [],
        startedAtMs: Date.now(),
      };
      return {
        streamingBuffers: {
          ...s.streamingBuffers,
          [delta.executionId]: {
            ...existing,
            text: existing.text + delta.delta,
          },
        },
      };
    });
  },

  handleToolActivity: (tool) => {
    if (tool.conversationId !== get().activeConversationId) return;
    set((s) => {
      const existing = s.streamingBuffers[tool.executionId] ?? {
        executionId: tool.executionId,
        agentId: tool.agentId,
        text: "",
        tools: [],
        startedAtMs: Date.now(),
      };
      return {
        streamingBuffers: {
          ...s.streamingBuffers,
          [tool.executionId]: {
            ...existing,
            tools: [...existing.tools, tool],
          },
        },
      };
    });
  },

  handleExecutionState: (execState) => {
    set((s) => {
      const nextAgents = s.agents.map((a) => {
        if (a.id !== execState.agentId) return a;
        if (execState.status === "running") {
          return { ...a, status: "running" as const };
        }
        if (a.status === "running") {
          return { ...a, status: "available" as const };
        }
        return a;
      });

      const nextBuffers = { ...s.streamingBuffers };
      if (execState.status === "running" && !nextBuffers[execState.executionId]) {
        nextBuffers[execState.executionId] = {
          executionId: execState.executionId,
          agentId: execState.agentId,
          text: "",
          tools: [],
          startedAtMs: Date.now(),
        };
      } else if (execState.status !== "running") {
        delete nextBuffers[execState.executionId];
      }

      return {
        agents: nextAgents,
        streamingBuffers: nextBuffers,
        autoRoutingState:
          execState.status === "running" &&
          s.autoRoutingState?.conversationId === execState.conversationId
            ? null
            : s.autoRoutingState,
      };
    });

    if (execState.status !== "running") {
      get().refreshAgents();
    }
  },

  handleCommandApproval: (approval) => {
    set((s) => ({
      commandApprovals: {
        ...s.commandApprovals,
        [approval.id]: approval,
      },
    }));
  },

  handleRoutingDecision: (decision) => {
    set((s) => ({
      autoRoutingState: {
        conversationId: decision.conversationId,
        stage: decision.stage,
        startedAtMs:
          s.autoRoutingState?.conversationId === decision.conversationId
            ? s.autoRoutingState.startedAtMs
            : Date.now(),
        agentId: decision.agentId,
        agentName: decision.agentName,
        modelDisplayName: decision.modelDisplayName ?? decision.modelId,
        reason: decision.reason,
        source: decision.source,
      },
    }));
  },

  handleSnapshot: (snap) => {
    if (snap.conversationId !== get().activeConversationId) return;
    set((s) => {
      if (!s.detail || s.detail.conversation.id !== snap.conversationId) return s;
      if (s.detail.snapshots.some((x) => x.id === snap.id)) return s;
      return {
        detail: {
          ...s.detail,
          snapshots: [snap, ...s.detail.snapshots],
        },
      };
    });
  },
}));
