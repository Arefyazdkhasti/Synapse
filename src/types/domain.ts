import { z } from "zod";

export const AgentProviderSchema = z.enum([
  "gemini",
  "codex",
  "claude",
  "opencode",
  "grok",
  "cursor",
]);
export type AgentProvider = z.infer<typeof AgentProviderSchema>;

export const AgentStatusSchema = z.enum([
  "available",
  "not_installed",
  "authentication_required",
  "configuration_error",
  "running",
  "unavailable",
]);
export type AgentStatus = z.infer<typeof AgentStatusSchema>;

export const AgentInfoSchema = z.object({
  id: AgentProviderSchema,
  displayName: z.string(),
  transportLabel: z.string(),
  status: AgentStatusSchema,
  executablePath: z.string().nullable(),
  customExecutablePath: z.string().nullable(),
  version: z.string().nullable(),
  authenticated: z.boolean().nullable(),
  statusMessage: z.string().nullable(),
  enabled: z.boolean(),
  defaultModel: z.string().nullable(),
});
export type AgentInfo = z.infer<typeof AgentInfoSchema>;

export const AgentModelOptionSchema = z.object({
  id: z.string(),
  displayName: z.string(),
  bestFor: z.string(),
  isDefault: z.boolean(),
});
export type AgentModelOption = z.infer<typeof AgentModelOptionSchema>;

export const RouteRecommendationSchema = z.object({
  agentId: AgentProviderSchema,
  agentName: z.string(),
  modelId: z.string(),
  modelDisplayName: z.string(),
  reason: z.string(),
  costComparison: z.string(),
  costTier: z.string(),
  source: z.string(),
  confidence: z.number(),
  isBetterThanCurrent: z.boolean(),
  currentAgentId: AgentProviderSchema.nullable(),
  currentModelId: z.string().nullable(),
});
export type RouteRecommendation = z.infer<typeof RouteRecommendationSchema>;

export type RoutingMode = "manual" | "auto";

export const WorkspaceSchema = z.object({
  id: z.string(),
  name: z.string(),
  rootPath: z.string(),
  projectTag: z.string().nullable(),
  createdAt: z.string(),
  updatedAt: z.string(),
});
export type Workspace = z.infer<typeof WorkspaceSchema>;

export const ConversationSummarySchema = z.object({
  id: z.string(),
  workspaceId: z.string().nullable(),
  title: z.string(),
  approvalPolicy: z.string(),
  activeAgentCount: z.number(),
  hasPendingApproval: z.boolean(),
  createdAt: z.string(),
  updatedAt: z.string(),
});
export type ConversationSummary = z.infer<typeof ConversationSummarySchema>;

export const CanonicalEventSchema = z.object({
  id: z.string(),
  conversationId: z.string(),
  seq: z.number(),
  eventType: z.string(),
  actorKind: z.enum(["user", "agent", "system"]),
  actorId: z.string(),
  executionId: z.string().nullable(),
  payload: z.record(z.any()),
  createdAt: z.string(),
});
export type CanonicalEvent = z.infer<typeof CanonicalEventSchema>;

export const DelegationStatusSchema = z.enum([
  "pending",
  "approved",
  "rejected",
  "running",
  "completed",
  "failed",
  "cancelled",
]);
export type DelegationStatus = z.infer<typeof DelegationStatusSchema>;

export const DelegationRequestSchema = z.object({
  id: z.string(),
  conversationId: z.string(),
  sourceExecutionId: z.string(),
  sourceAgent: AgentProviderSchema,
  targetAgent: AgentProviderSchema,
  taskDescription: z.string(),
  reason: z.string(),
  contextSnapshotId: z.string().nullable(),
  permissionScope: z.enum(["read-only", "workspace-write"]),
  status: DelegationStatusSchema,
  resultSummary: z.string().nullable(),
  createdAt: z.string(),
  updatedAt: z.string(),
});
export type DelegationRequest = z.infer<typeof DelegationRequestSchema>;

export const ContextSnapshotSchema = z.object({
  id: z.string(),
  conversationId: z.string(),
  targetAgent: AgentProviderSchema,
  byteSize: z.number(),
  summaryItems: z.array(z.string()),
  compiledPrompt: z.string(),
  selectedFiles: z.array(z.string()),
  createdAt: z.string(),
});
export type ContextSnapshot = z.infer<typeof ContextSnapshotSchema>;

export const NativeSessionSchema = z.object({
  id: z.string(),
  conversationId: z.string(),
  agentId: AgentProviderSchema,
  nativeSessionId: z.string(),
  lastUsedAt: z.string(),
});
export type NativeSession = z.infer<typeof NativeSessionSchema>;

export const AgentExecutionSchema = z.object({
  id: z.string(),
  conversationId: z.string(),
  agentId: AgentProviderSchema,
  delegationId: z.string().nullable(),
  contextSnapshotId: z.string().nullable(),
  nativeSessionId: z.string().nullable(),
  status: z.string(),
  startedAt: z.string(),
  endedAt: z.string().nullable(),
  errorMessage: z.string().nullable(),
});
export type AgentExecution = z.infer<typeof AgentExecutionSchema>;

export const AgentUsageStatSchema = z.object({
  conversationId: z.string(),
  agentId: AgentProviderSchema,
  inputTokens: z.number(),
  outputTokens: z.number(),
  totalTokens: z.number(),
  lastTurnTokens: z.number(),
  contextWindow: z.number().nullable(),
  quotaUsedPercent: z.number().nullable(),
  turnsCount: z.number(),
  updatedAt: z.string(),
});
export type AgentUsageStat = z.infer<typeof AgentUsageStatSchema>;

export const ConversationDetailSchema = z.object({
  conversation: ConversationSummarySchema,
  events: z.array(CanonicalEventSchema),
  delegations: z.array(DelegationRequestSchema),
  snapshots: z.array(ContextSnapshotSchema),
  nativeSessions: z.array(NativeSessionSchema),
  activeExecutions: z.array(AgentExecutionSchema),
  usageStats: z.array(AgentUsageStatSchema).default([]),
});
export type ConversationDetail = z.infer<typeof ConversationDetailSchema>;

export const BootstrapPayloadSchema = z.object({
  workspaces: z.array(WorkspaceSchema),
  agents: z.array(AgentInfoSchema),
  conversations: z.array(ConversationSummarySchema),
});
export type BootstrapPayload = z.infer<typeof BootstrapPayloadSchema>;

export interface StreamDeltaEvent {
  conversationId: string;
  executionId: string;
  agentId: AgentProvider;
  delta: string;
}

export interface ToolActivityEvent {
  conversationId: string;
  executionId: string;
  agentId: AgentProvider;
  toolName: string;
  summary: string;
  status: "started" | "completed" | "failed";
}

export interface ExecutionStateChangedEvent {
  conversationId: string;
  executionId: string;
  agentId: AgentProvider;
  status: "running" | "completed" | "failed" | "cancelled";
}

export interface DecisionNeededEvent {
  delegationId: string;
  conversationId: string;
  sourceAgent: AgentProvider;
  targetAgent: AgentProvider;
  reason: string;
  taskDescription: string;
}

export interface LiveExecutionSummary {
  executionId: string;
  conversationId: string;
  agentId: AgentProvider;
}

export const CommandApprovalDecisionSchema = z.enum([
  "accept",
  "accept_for_session",
  "decline",
]);
export type CommandApprovalDecision = z.infer<typeof CommandApprovalDecisionSchema>;

export const CommandApprovalStatusSchema = z.enum([
  "pending",
  "approved",
  "approved_for_session",
  "rejected",
  "cancelled",
]);
export type CommandApprovalStatus = z.infer<typeof CommandApprovalStatusSchema>;

export const CommandApprovalRequestSchema = z.object({
  id: z.string(),
  conversationId: z.string(),
  executionId: z.string(),
  agentId: AgentProviderSchema,
  kind: z.string(),
  command: z.string().nullable(),
  cwd: z.string().nullable(),
  reason: z.string().nullable(),
  networkHost: z.string().nullable(),
  status: CommandApprovalStatusSchema,
  createdAt: z.string(),
});
export type CommandApprovalRequest = z.infer<typeof CommandApprovalRequestSchema>;

export interface LiveStatusPayload {
  runningExecutions: LiveExecutionSummary[];
  pendingDelegations: z.infer<typeof DelegationRequestSchema>[];
  pendingCommandApprovals: CommandApprovalRequest[];
  activeAgentCount: number;
}

export interface RoutingDecisionEvent {
  conversationId: string;
  stage: "analyzing" | "selected";
  agentId: AgentProvider | null;
  agentName: string | null;
  modelId: string | null;
  modelDisplayName: string | null;
  reason: string | null;
  source: string | null;
}
