import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  AgentInfoSchema,
  AgentModelOptionSchema,
  BootstrapPayloadSchema,
  CanonicalEventSchema,
  ContextSnapshotSchema,
  ConversationDetailSchema,
  ConversationSummarySchema,
  RouteRecommendationSchema,
  WorkspaceSchema,
  type AgentInfo,
  type AgentModelOption,
  type AgentProvider,
  type BootstrapPayload,
  type CanonicalEvent,
  type CommandApprovalDecision,
  type CommandApprovalRequest,
  type ContextSnapshot,
  type ConversationDetail,
  type ConversationSummary,
  type DecisionNeededEvent,
  type ExecutionStateChangedEvent,
  type LiveStatusPayload,
  type RouteRecommendation,
  type RoutingDecisionEvent,
  type StreamDeltaEvent,
  type ToolActivityEvent,
  type Workspace,
} from "../types/domain";
import { z } from "zod";

export const api = {
  async bootstrapApp(): Promise<BootstrapPayload> {
    const raw = await invoke("bootstrap_app");
    return BootstrapPayloadSchema.parse(raw);
  },

  async createWorkspace(rootPath: string): Promise<Workspace> {
    const raw = await invoke("create_workspace", { rootPath });
    return WorkspaceSchema.parse(raw);
  },

  async deleteWorkspace(workspaceId: string): Promise<void> {
    await invoke("delete_workspace", { workspaceId });
  },

  async listWorkspaceFiles(workspaceId: string): Promise<string[]> {
    const raw = await invoke("list_workspace_files", { workspaceId });
    return z.array(z.string()).parse(raw);
  },

  async probeAgents(): Promise<AgentInfo[]> {
    const raw = await invoke("probe_agents");
    return z.array(AgentInfoSchema).parse(raw);
  },

  async listAgentModels(agentId: AgentProvider): Promise<AgentModelOption[]> {
    const raw = await invoke("list_agent_models", { agentId });
    return z.array(AgentModelOptionSchema).parse(raw);
  },

  async listAllAgentModels(): Promise<Partial<Record<AgentProvider, AgentModelOption[]>>> {
    const raw = await invoke("list_all_agent_models");
    return z
      .record(z.string(), z.array(AgentModelOptionSchema))
      .parse(raw) as Partial<Record<AgentProvider, AgentModelOption[]>>;
  },

  async updateAgentConfig(params: {
    agentId: AgentProvider;
    customExecutablePath: string | null;
    defaultModel: string | null;
    enabled: boolean;
  }): Promise<AgentInfo[]> {
    const raw = await invoke("update_agent_config", params);
    return z.array(AgentInfoSchema).parse(raw);
  },

  async listConversations(workspaceId: string | null): Promise<ConversationSummary[]> {
    const raw = await invoke("list_conversations", { workspaceId });
    return z.array(ConversationSummarySchema).parse(raw);
  },

  async createConversation(
    workspaceId: string | null,
    title?: string
  ): Promise<ConversationSummary> {
    const raw = await invoke("create_conversation", { workspaceId, title });
    return ConversationSummarySchema.parse(raw);
  },

  async renameConversation(conversationId: string, title: string): Promise<void> {
    await invoke("rename_conversation", { conversationId, title });
  },

  async deleteConversation(conversationId: string): Promise<void> {
    await invoke("delete_conversation", { conversationId });
  },

  async getConversationDetail(conversationId: string): Promise<ConversationDetail> {
    const raw = await invoke("get_conversation_detail", { conversationId });
    return ConversationDetailSchema.parse(raw);
  },

  async sendMessage(params: {
    conversationId: string;
    content: string;
    selectedAgent: AgentProvider | null;
    selectedFiles: string[];
    executionScope?: "read-only" | "workspace-write";
    autoRoute?: boolean;
    modelOverride?: string | null;
    useAiRouter?: boolean;
  }): Promise<void> {
    await invoke("send_message", params);
  },

  async recommendRoute(params: {
    prompt: string;
    currentAgent: AgentProvider | null;
    selectedFiles: string[];
    executionScope?: "read-only" | "workspace-write";
    allowAiFallback?: boolean;
  }): Promise<RouteRecommendation> {
    const raw = await invoke("recommend_route", params);
    return RouteRecommendationSchema.parse(raw);
  },

  async cancelConversationExecutions(conversationId: string): Promise<number> {
    return await invoke<number>("cancel_conversation_executions", { conversationId });
  },

  async approveDelegation(delegationId: string): Promise<void> {
    await invoke("approve_delegation", { delegationId });
  },

  async rejectDelegation(delegationId: string): Promise<void> {
    await invoke("reject_delegation", { delegationId });
  },

  async resolveCommandApproval(
    approvalId: string,
    decision: CommandApprovalDecision
  ): Promise<void> {
    await invoke("resolve_command_approval", { approvalId, decision });
  },

  async getLiveStatus(): Promise<LiveStatusPayload> {
    return await invoke<LiveStatusPayload>("get_live_status");
  },

  async toggleMiniWindow(): Promise<boolean> {
    return await invoke<boolean>("toggle_mini_window");
  },

  async hideMiniWindow(): Promise<void> {
    await invoke("hide_mini_window");
  },

  async focusMainWindow(): Promise<void> {
    await invoke("focus_main_window");
  },

  async sendTestNotification(): Promise<string> {
    return await invoke<string>("send_test_notification");
  },

  async openInEditor(params: {
    path: string;
    line?: number | null;
    column?: number | null;
    workspaceRoot?: string | null;
    preferredEditor?: string | null;
  }): Promise<string> {
    return await invoke<string>("open_in_editor", {
      path: params.path,
      line: params.line ?? null,
      column: params.column ?? null,
      workspaceRoot: params.workspaceRoot ?? null,
      preferredEditor: params.preferredEditor ?? null,
    });
  },
};

import type { AppTheme, PersianFont } from "./preferences";

export async function subscribeWorkspaceEvents(handlers: {
  onEvent?: (event: CanonicalEvent) => void;
  onStreamDelta?: (delta: StreamDeltaEvent) => void;
  onToolActivity?: (tool: ToolActivityEvent) => void;
  onExecutionState?: (state: ExecutionStateChangedEvent) => void;
  onSnapshot?: (snapshot: ContextSnapshot) => void;
  onDecisionNeeded?: (decision: DecisionNeededEvent) => void;
  onCommandApproval?: (approval: CommandApprovalRequest) => void;
  onRoutingDecision?: (decision: RoutingDecisionEvent) => void;
  onMiniVisibility?: (visible: boolean) => void;
  onPreferencesChanged?: (prefs: { theme: AppTheme; persianFont: PersianFont }) => void;
}): Promise<UnlistenFn> {
  const unlisteners = await Promise.all([
    listen("conversation://event", (e) => {
      const parsed = CanonicalEventSchema.safeParse(e.payload);
      if (parsed.success) handlers.onEvent?.(parsed.data);
    }),
    listen<StreamDeltaEvent>("conversation://stream-delta", (e) => {
      handlers.onStreamDelta?.(e.payload);
    }),
    listen<ToolActivityEvent>("conversation://tool-activity", (e) => {
      handlers.onToolActivity?.(e.payload);
    }),
    listen<ExecutionStateChangedEvent>("conversation://execution-state", (e) => {
      handlers.onExecutionState?.(e.payload);
    }),
    listen("conversation://snapshot", (e) => {
      const parsed = ContextSnapshotSchema.safeParse(e.payload);
      if (parsed.success) handlers.onSnapshot?.(parsed.data);
    }),
    listen<DecisionNeededEvent>("synapse://decision-needed", (e) => {
      handlers.onDecisionNeeded?.(e.payload);
    }),
    listen<CommandApprovalRequest>("synapse://command-approval", (e) => {
      handlers.onCommandApproval?.(e.payload);
    }),
    listen<RoutingDecisionEvent>("synapse://routing-decision", (e) => {
      handlers.onRoutingDecision?.(e.payload);
    }),
    listen<boolean>("synapse://mini-visibility", (e) => {
      handlers.onMiniVisibility?.(e.payload);
    }),
    listen<{ theme: AppTheme; persianFont: PersianFont }>(
      "synapse://preferences-changed",
      (e) => {
        handlers.onPreferencesChanged?.(e.payload);
      }
    ),
  ]);

  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}
