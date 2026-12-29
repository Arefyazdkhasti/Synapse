import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useAppStore } from "../../stores/useAppStore";
import {
  agentDisplayName,
  agentDotClass,
  commandApprovalStatusBadge,
  delegationStatusBadge,
  formatShortTime,
} from "../shared/agentMeta";
import { MessageContent } from "./MessageContent";
import type {
  AgentProvider,
  CommandApprovalRequest,
  CommandApprovalStatus,
} from "../../types/domain";

function CopyButton({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.focus();
      ta.select();
      document.execCommand("copy");
      document.body.removeChild(ta);
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  return (
    <button
      type="button"
      onClick={handleCopy}
      title={copied ? "Copied" : "Copy message"}
      aria-label={copied ? "Copied" : "Copy message"}
      className={`inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-label-sm transition-colors duration-state-change ${
        copied
          ? "text-success bg-light-surface-container"
          : "text-light-on-surface-variant hover:text-light-on-surface hover:bg-light-surface-container"
      }`}
    >
      <span className="material-symbols-outlined text-[14px]">
        {copied ? "check" : "content_copy"}
      </span>
      {copied && <span className="font-label text-label-sm">Copied</span>}
    </button>
  );
}

function UserBubble({
  content,
  createdAt,
  files,
}: {
  content: string;
  createdAt: string;
  files: string[];
}) {
  const lines = content.split("\n");
  const isLong = lines.length > 10 || content.length > 750;
  const [expanded, setExpanded] = useState(!isLong);

  const visibleLines = expanded ? lines : lines.slice(0, 8);

  return (
    <article className="group flex flex-col gap-gutter-xs items-start">
      <div className="flex items-center gap-gutter-sm">
        <span className="font-label text-label-md text-light-on-surface">You</span>
        <span className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums" dir="ltr">
          {formatShortTime(createdAt)}
        </span>
        <CopyButton text={content} />
      </div>
      <div className="w-full max-w-2xl rounded-md bg-light-surface-container border border-light-outline-variant px-gutter-lg py-gutter-md flex flex-col gap-gutter-xs overflow-hidden">
        <div className="flex flex-col gap-1">
          {visibleLines.map((line, i) => (
            <p
              key={i}
              dir="auto"
              style={{ unicodeBidi: "plaintext" }}
              className="font-body text-body-md text-light-on-surface text-start break-words min-h-[1.25em]"
            >
              {line}
            </p>
          ))}
        </div>

        {isLong && (
          <button
            type="button"
            onClick={() => setExpanded((e) => !e)}
            className="self-start mt-gutter-xs px-gutter-sm py-0.5 rounded bg-light-surface-container-lowest border border-light-outline-variant font-label text-label-sm text-light-primary hover:bg-light-surface-container-high transition-colors"
          >
            {expanded ? "Collapse text" : `Show all (${lines.length} lines)`}
          </button>
        )}

        {files.length > 0 && (
          <div className="flex flex-wrap gap-gutter-xs pt-gutter-xs" dir="ltr">
            {files.map((f) => (
              <span
                key={f}
                className="px-gutter-sm py-0.5 rounded-sm bg-light-surface-container-lowest border border-light-outline-variant font-mono text-mono-sm text-light-on-surface-variant"
              >
                {f}
              </span>
            ))}
          </div>
        )}
      </div>
    </article>
  );
}

function ElapsedSeconds({ startedAtMs }: { startedAtMs: number }) {
  const [secs, setSecs] = useState(() => Math.max(0, Math.floor((Date.now() - startedAtMs) / 1000)));

  useEffect(() => {
    const id = window.setInterval(() => {
      setSecs(Math.max(0, Math.floor((Date.now() - startedAtMs) / 1000)));
    }, 1000);
    return () => window.clearInterval(id);
  }, [startedAtMs]);

  const mins = Math.floor(secs / 60);
  const rem = secs % 60;
  return (
    <span className="tabular-nums">
      {mins > 0 ? `${mins}:${String(rem).padStart(2, "0")}` : `${secs}s`}
    </span>
  );
}

export function ConversationTimeline() {
  const detail = useAppStore((s) => s.detail);
  const streamingBuffers = useAppStore((s) => s.streamingBuffers);
  const autoRoutingState = useAppStore((s) => s.autoRoutingState);
  const commandApprovals = useAppStore((s) => s.commandApprovals);
  const agents = useAppStore((s) => s.agents);
  const workspaces = useAppStore((s) => s.workspaces);
  const errorBanner = useAppStore((s) => s.errorBanner);
  const decisionBanner = useAppStore((s) => s.decisionBanner);
  const executionScope = useAppStore((s) => s.executionScope);

  const setErrorBanner = useAppStore((s) => s.setErrorBanner);
  const setDecisionBanner = useAppStore((s) => s.setDecisionBanner);
  const setExecutionScope = useAppStore((s) => s.setExecutionScope);
  const selectConversation = useAppStore((s) => s.selectConversation);
  const cancelExecutions = useAppStore((s) => s.cancelExecutions);
  const approveDelegation = useAppStore((s) => s.approveDelegation);
  const rejectDelegation = useAppStore((s) => s.rejectDelegation);
  const resolveCommandApproval = useAppStore((s) => s.resolveCommandApproval);
  const setInspectedSnapshot = useAppStore((s) => s.setInspectedSnapshot);
  const setShowAgentSettings = useAppStore((s) => s.setShowAgentSettings);
  const addWorkspace = useAppStore((s) => s.addWorkspace);
  const createConversation = useAppStore((s) => s.createConversation);

  const bottomRef = useRef<HTMLDivElement>(null);
  const activeBuffers = Object.values(streamingBuffers);
  const pendingCommandApprovals = Object.values(commandApprovals).filter(
    (a) => a.status === "pending"
  );
  const focusCommandApproval = pendingCommandApprovals[0] ?? null;
  const showAutoRoutingCard =
    autoRoutingState !== null &&
    (!detail || autoRoutingState.conversationId === detail.conversation.id);
  const isRunning =
    activeBuffers.length > 0 ||
    showAutoRoutingCard ||
    (detail?.activeExecutions.length ?? 0) > 0;

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [
    detail?.events.length,
    activeBuffers.map((b) => b.text.length).join(","),
    autoRoutingState?.stage,
  ]);

  const handlePickWorkspace = async () => {
    const chosen = await open({
      directory: true,
      multiple: false,
      title: "Select Local Project Folder",
    });
    if (typeof chosen === "string" && chosen.trim()) {
      await addWorkspace(chosen);
    }
  };

  return (
    <div className="flex-1 flex flex-col min-h-0">
      {/* Conversation Header */}
      <div className="shrink-0 px-gutter-xl py-gutter-lg border-b border-light-outline-variant bg-light-surface-container-lowest flex items-center justify-between gap-gutter-lg">
        <div className="flex flex-col gap-gutter-xs min-w-0">
          <div className="flex items-center gap-gutter-sm">
            <h1 className="font-headline text-headline-lg text-light-on-surface truncate">
              {detail ? detail.conversation.title : "Synapse"}
            </h1>
            <span
              className="px-gutter-sm py-0.5 rounded-full bg-light-surface-container text-light-on-surface-variant font-label text-label-sm shrink-0 whitespace-nowrap"
              dir="ltr"
            >
              Shared Session
            </span>
          </div>
          <p className="font-body text-body-sm text-light-on-surface-variant truncate">
            Shared timeline across Gemini, Codex, Claude, OpenCode, Grok Build, and Cursor with independent sessions
          </p>
        </div>

        <div className="flex items-center gap-gutter-sm shrink-0">
          <button
            type="button"
            onClick={() =>
              setExecutionScope(executionScope === "workspace-write" ? "read-only" : "workspace-write")
            }
            title="Toggle direct agent execution access level"
            className="px-gutter-md py-gutter-xs rounded bg-light-surface-container-low border border-light-outline-variant hover:bg-light-surface-container font-label text-label-md text-light-on-surface whitespace-nowrap transition-colors"
          >
            {executionScope === "workspace-write" ? "Access: Edit" : "Access: Read-Only"}
          </button>

          <span className="px-gutter-md py-gutter-xs rounded bg-light-surface-container-low border border-light-outline-variant font-label text-label-md text-light-on-surface whitespace-nowrap">
            Policy: Manual
          </span>

          <button
            type="button"
            disabled={!isRunning}
            onClick={() => cancelExecutions()}
            aria-label="Stop active execution"
            title={isRunning ? "Stop active execution" : "No active execution"}
            className={`inline-flex items-center justify-center w-8 h-8 rounded border transition-colors duration-state-change ease-state-change ${
              isRunning
                ? "border-light-primary bg-light-surface-variant text-light-primary hover:bg-light-primary hover:text-light-on-primary"
                : "border-light-outline-variant bg-light-surface-container-lowest text-light-on-surface-variant opacity-50 cursor-not-allowed"
            }`}
          >
            <span className="material-symbols-outlined text-[18px]">stop_circle</span>
          </button>
        </div>
      </div>

      {/* Pending Command / Shell Approval Attention Banner */}
      {focusCommandApproval && (
        <div className="shrink-0 mx-gutter-xl mt-gutter-md rounded bg-light-surface-variant border border-warning/60 px-gutter-md py-gutter-sm flex items-center justify-between gap-gutter-md shadow-sm">
          <div className="flex items-center gap-gutter-sm min-w-0">
            <span className="material-symbols-outlined text-[18px] text-warning shrink-0">
              terminal
            </span>
            <div className="flex flex-col min-w-0">
              <span className="font-label text-label-md text-light-on-surface">
                Command approval needed:{" "}
                <span dir="ltr">{agentDisplayName(focusCommandApproval.agentId)}</span>
                {focusCommandApproval.networkHost ? ` · ${focusCommandApproval.networkHost}` : ""}
              </span>
              <span className="font-mono text-mono-sm text-light-on-surface-variant truncate" dir="ltr">
                {focusCommandApproval.command ?? focusCommandApproval.reason ?? "Elevated execution requested"}
              </span>
            </div>
          </div>
          <div className="flex items-center gap-gutter-xs shrink-0">
            {detail?.conversation.id !== focusCommandApproval.conversationId && (
              <button
                type="button"
                onClick={() => void selectConversation(focusCommandApproval.conversationId)}
                className="px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm"
              >
                View
              </button>
            )}
            <button
              type="button"
              onClick={() => void resolveCommandApproval(focusCommandApproval.id, "accept")}
              className="px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm hover:bg-light-primary-container"
            >
              Approve & Run
            </button>
            <button
              type="button"
              onClick={() => void resolveCommandApproval(focusCommandApproval.id, "accept_for_session")}
              className="px-gutter-sm py-1 rounded bg-light-surface-container-lowest border border-light-outline-variant font-label text-label-sm text-light-on-surface hover:bg-light-surface-container"
            >
              Allow Session
            </button>
            <button
              type="button"
              onClick={() => void resolveCommandApproval(focusCommandApproval.id, "decline")}
              className="px-gutter-sm py-1 rounded bg-light-surface-container-lowest border border-light-outline-variant font-label text-label-sm text-light-on-surface"
            >
              Reject
            </button>
          </div>
        </div>
      )}

      {/* Decision Needed Attention Banner */}
      {decisionBanner && (
        <div className="shrink-0 mx-gutter-xl mt-gutter-md rounded bg-light-surface-variant border border-light-primary/50 px-gutter-md py-gutter-sm flex items-center justify-between gap-gutter-md shadow-sm">
          <div className="flex items-center gap-gutter-sm min-w-0">
            <span className="material-symbols-outlined text-[18px] text-light-primary shrink-0">
              notifications_active
            </span>
            <div className="flex flex-col min-w-0">
              <span className="font-label text-label-md text-light-on-surface">
                Decision needed:{" "}
                <span dir="ltr">
                  {agentDisplayName(decisionBanner.sourceAgent)} →{" "}
                  {agentDisplayName(decisionBanner.targetAgent)}
                </span>
              </span>
              <span className="font-body text-body-sm text-light-on-surface-variant truncate">
                {decisionBanner.reason}
              </span>
            </div>
          </div>
          <div className="flex items-center gap-gutter-xs shrink-0">
            {detail?.conversation.id !== decisionBanner.conversationId && (
              <button
                type="button"
                onClick={async () => {
                  await selectConversation(decisionBanner.conversationId);
                  setDecisionBanner(null);
                }}
                className="px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm"
              >
                View
              </button>
            )}
            <button
              type="button"
              onClick={() => approveDelegation(decisionBanner.delegationId)}
              className="px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm hover:bg-light-primary-container"
            >
              Approve & Run
            </button>
            <button
              type="button"
              onClick={() => rejectDelegation(decisionBanner.delegationId)}
              className="px-gutter-sm py-1 rounded bg-light-surface-container-lowest border border-light-outline-variant font-label text-label-sm text-light-on-surface"
            >
              Reject
            </button>
            <button
              type="button"
              onClick={() => setDecisionBanner(null)}
              className="p-0.5 text-light-on-surface-variant hover:text-light-on-surface"
              aria-label="Dismiss notification"
            >
              <span className="material-symbols-outlined text-[16px]">close</span>
            </button>
          </div>
        </div>
      )}

      {/* Error / Warning Banner */}
      {errorBanner && (
        <div className="shrink-0 mx-gutter-xl mt-gutter-md rounded bg-light-error-container border border-light-error/30 px-gutter-md py-gutter-sm flex items-center justify-between gap-gutter-md">
          <div className="flex items-center gap-gutter-sm min-w-0">
            <span className="material-symbols-outlined text-[18px] text-light-on-error-container shrink-0">
              error
            </span>
            <p className="font-body text-body-sm text-light-on-error-container truncate">
              {errorBanner}
            </p>
          </div>
          <button
            type="button"
            onClick={() => setErrorBanner(null)}
            className="text-light-on-error-container hover:opacity-70"
            aria-label="Dismiss error"
          >
            <span className="material-symbols-outlined text-[16px]">close</span>
          </button>
        </div>
      )}

      {/* Timeline Stream */}
      <div className="flex-1 overflow-y-auto px-gutter-xl py-gutter-xl">
        <div className="max-w-3xl mx-auto flex flex-col gap-gutter-xl">
          {!detail ? (
            <div className="rounded-md bg-light-surface-container-lowest border border-light-outline-variant p-gutter-xl flex flex-col items-start gap-gutter-md">
              <h2 className="font-headline text-headline-md text-light-on-surface">
                Welcome to Synapse
              </h2>
              <p className="font-body text-body-md text-light-on-surface-variant text-pretty">
                Select a local project workspace or start a new conversation to collaborate with local AI agents.
              </p>
              <div className="flex flex-wrap items-center gap-gutter-sm">
                {workspaces.length === 0 && (
                  <button
                    type="button"
                    onClick={handlePickWorkspace}
                    className="inline-flex items-center gap-gutter-xs px-gutter-lg py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors duration-state-change"
                  >
                    <span className="material-symbols-outlined text-[18px]">create_new_folder</span>
                    <span>Select Workspace Folder</span>
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => createConversation()}
                  className="inline-flex items-center gap-gutter-xs px-gutter-lg py-gutter-sm rounded bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant font-label text-label-lg hover:bg-light-surface-container transition-colors duration-state-change"
                >
                  <span className="material-symbols-outlined text-[18px]">add</span>
                  <span>New Conversation</span>
                </button>
                <button
                  type="button"
                  onClick={() => setShowAgentSettings(true)}
                  className="inline-flex items-center gap-gutter-xs px-gutter-lg py-gutter-sm rounded bg-light-surface-container-low text-light-on-surface border border-light-outline-variant font-label text-label-md hover:bg-light-surface-container transition-colors duration-state-change"
                >
                  <span className="material-symbols-outlined text-[18px]">tune</span>
                  <span>
                    Settings & CLIs (
                    {agents.filter((a) => a.enabled && a.status === "available").length}/
                    {agents.filter((a) => a.enabled).length} ready)
                  </span>
                </button>
              </div>
            </div>
          ) : (
            <>
              {detail.events.filter((e) => e.eventType !== "conversation.created").length === 0 &&
                activeBuffers.length === 0 && (
                  <div className="rounded-md bg-light-surface-container-lowest border border-light-outline-variant p-gutter-xl flex flex-col gap-gutter-sm">
                    <h2 className="font-headline text-headline-md text-light-on-surface">
                      Shared Conversation Ready
                    </h2>
                    <p className="font-body text-body-md text-light-on-surface-variant">
                      Type <code dir="ltr" className="font-mono text-mono-sm bg-light-surface-container px-1.5 py-0.5 rounded-sm">/</code> to select an active agent or send your message directly.
                    </p>
                  </div>
                )}

              {detail.events.map((ev) => {
                if (ev.eventType === "message.created") {
                  const content = String(ev.payload.content ?? "");
                  const files = Array.isArray(ev.payload.selectedFiles)
                    ? (ev.payload.selectedFiles as string[])
                    : [];
                  return (
                    <UserBubble
                      key={ev.id}
                      content={content}
                      createdAt={ev.createdAt}
                      files={files}
                    />
                  );
                }

                if (ev.eventType === "agent.message.completed") {
                  const agentId = (ev.payload.agentId ?? ev.actorId) as AgentProvider;
                  const content = String(ev.payload.content ?? "");
                  const transport = String(ev.payload.transport ?? "cli");
                  const routingMeta = ev.payload.routingMeta as
                    | {
                        autoRouted?: boolean;
                        modelId?: string;
                        modelDisplayName?: string;
                        reason?: string;
                        source?: string;
                      }
                    | null
                    | undefined;
                  return (
                    <article
                      key={ev.id}
                      className="rounded-md bg-light-surface-container-lowest border border-light-outline-variant p-gutter-lg flex flex-col gap-gutter-md"
                    >
                      <header className="flex items-center justify-between gap-gutter-sm">
                        <div className="flex items-center gap-gutter-sm flex-wrap">
                          <span
                            className={`w-2.5 h-2.5 rounded-full ${agentDotClass(agentId)}`}
                            aria-hidden="true"
                          />
                          <h3 className="font-headline text-headline-sm text-light-on-surface" dir="ltr">
                            {agentDisplayName(agentId)}
                          </h3>
                          <span
                            role="status"
                            className="inline-flex items-center gap-gutter-xs px-gutter-sm py-0.5 rounded-full bg-light-tertiary-container text-light-on-tertiary-container font-label text-label-sm whitespace-nowrap"
                          >
                            <span>Completed</span>
                          </span>
                          {routingMeta?.modelId && (
                            <span
                              title={routingMeta.reason ?? ""}
                              className="inline-flex items-center gap-1 px-gutter-sm py-0.5 rounded-full bg-light-primary/10 border border-light-primary/25 text-light-primary font-mono text-[11px] whitespace-nowrap"
                              dir="ltr"
                            >
                              <span className="material-symbols-outlined text-[12px]">
                                {routingMeta.autoRouted ? "auto_awesome" : "tips_and_updates"}
                              </span>
                              <span>
                                {routingMeta.autoRouted ? "Auto · " : ""}
                                {routingMeta.modelDisplayName ?? routingMeta.modelId}
                              </span>
                            </span>
                          )}
                        </div>
                        <div className="flex items-center gap-gutter-sm">
                          <CopyButton text={content} />
                          <span
                            className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums"
                            dir="ltr"
                          >
                            {formatShortTime(ev.createdAt)} · {transport}
                          </span>
                        </div>
                      </header>

                      <MessageContent text={content} />
                    </article>
                  );
                }

                if (ev.eventType === "agent.delegation.requested") {
                  const rawDel = ev.payload.delegation;
                  const del =
                    detail.delegations.find((d) => d.id === rawDel?.id) ?? rawDel;
                  if (!del) return null;

                  const badge = delegationStatusBadge(del.status);
                  const snapshot = detail.snapshots.find(
                    (s) => s.id === del.contextSnapshotId
                  );

                  return (
                    <article
                      key={ev.id}
                      className={`rounded-md bg-light-surface-container-lowest border p-gutter-lg flex flex-col gap-gutter-md ${
                        del.status === "pending"
                          ? "border-light-primary shadow-sm"
                          : "border-light-outline-variant"
                      }`}
                    >
                      <header className="flex items-center justify-between gap-gutter-sm">
                        <div className="flex items-center gap-gutter-sm">
                          <span
                            className="material-symbols-outlined text-[18px] text-light-primary"
                            aria-hidden="true"
                          >
                            alt_route
                          </span>
                          <h3 className="font-headline text-headline-sm text-light-on-surface" dir="ltr">
                            Agent Delegation · {agentDisplayName(del.sourceAgent)} →{" "}
                            {agentDisplayName(del.targetAgent)}
                          </h3>
                        </div>
                        <span
                          role="status"
                          className={`inline-flex items-center gap-gutter-xs px-gutter-sm py-0.5 rounded-full font-label text-label-sm whitespace-nowrap ${badge.className}`}
                        >
                          <span>{badge.text}</span>
                        </span>
                      </header>

                      <div className="flex flex-col gap-gutter-sm">
                        <p dir="auto" style={{ unicodeBidi: "plaintext" }} className="font-body text-body-md text-light-on-surface text-pretty">
                          {del.reason}
                        </p>
                        <div className="rounded bg-light-surface-container-low border border-light-outline-variant px-gutter-md py-gutter-sm">
                          <p dir="auto" style={{ unicodeBidi: "plaintext" }} className="font-body text-body-sm text-light-on-surface text-pretty">
                            {del.taskDescription}
                          </p>
                        </div>
                        <div className="flex flex-wrap items-center gap-gutter-xs" dir="ltr">
                          <span className="font-label text-label-sm text-light-on-surface-variant">
                            Context:
                          </span>
                          {(snapshot?.summaryItems ?? ["conversation_summary", del.permissionScope]).map(
                            (chip: string, cIdx: number) => (
                              <button
                                key={cIdx}
                                type="button"
                                onClick={() => snapshot && setInspectedSnapshot(snapshot)}
                                className="px-gutter-sm py-0.5 rounded-sm bg-light-surface-container font-mono text-mono-sm text-light-on-surface hover:bg-light-surface-container-high transition-colors"
                              >
                                {chip}
                              </button>
                            )
                          )}
                        </div>
                      </div>

                      {del.status === "pending" && (
                        <footer className="flex items-center justify-end gap-gutter-sm pt-gutter-sm border-t border-light-outline-variant">
                          <button
                            type="button"
                            onClick={() => rejectDelegation(del.id)}
                            className="inline-flex items-center justify-center gap-gutter-sm px-gutter-lg py-gutter-sm rounded bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant font-label text-label-lg hover:bg-light-surface-container-low transition-colors duration-state-change ease-state-change"
                          >
                            <span>Reject</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => approveDelegation(del.id)}
                            className="inline-flex items-center justify-center gap-gutter-sm px-gutter-lg py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors duration-state-change ease-state-change"
                          >
                            <span>Approve & Run {agentDisplayName(del.targetAgent)}</span>
                          </button>
                        </footer>
                      )}
                    </article>
                  );
                }

                if (ev.eventType === "agent.command_approval.requested") {
                  const rawAppr = ev.payload.approval as CommandApprovalRequest | undefined;
                  if (!rawAppr) return null;

                  const resolvedEv = [...detail.events]
                    .reverse()
                    .find(
                      (e) =>
                        e.eventType === "agent.command_approval.resolved" &&
                        e.payload.approvalId === rawAppr.id
                    );
                  const liveStatus = commandApprovals[rawAppr.id]?.status;
                  const resolvedStatus = resolvedEv?.payload.status as
                    | CommandApprovalStatus
                    | undefined;
                  const execStillActive =
                    detail.activeExecutions.some((ex) => ex.id === rawAppr.executionId) ||
                    Object.prototype.hasOwnProperty.call(streamingBuffers, rawAppr.executionId);
                  const effectiveStatus: CommandApprovalStatus =
                    liveStatus ??
                    resolvedStatus ??
                    (rawAppr.status === "pending" && !execStillActive
                      ? "cancelled"
                      : rawAppr.status);

                  const badge = commandApprovalStatusBadge(effectiveStatus);
                  const kindTitle =
                    rawAppr.kind === "file_change"
                      ? "File Write Approval"
                      : rawAppr.kind === "permissions"
                      ? "Sandbox Permission Approval"
                      : "Shell Command Approval";
                  const iconName =
                    rawAppr.networkHost
                      ? "public"
                      : rawAppr.kind === "file_change"
                      ? "edit_document"
                      : "terminal";

                  return (
                    <article
                      key={ev.id}
                      className={`rounded-md bg-light-surface-container-lowest border p-gutter-lg flex flex-col gap-gutter-md ${
                        effectiveStatus === "pending"
                          ? "border-warning shadow-sm"
                          : "border-light-outline-variant"
                      }`}
                    >
                      <header className="flex items-center justify-between gap-gutter-sm">
                        <div className="flex items-center gap-gutter-sm">
                          <span
                            className={`material-symbols-outlined text-[18px] ${
                              effectiveStatus === "pending" ? "text-warning" : "text-light-primary"
                            }`}
                            aria-hidden="true"
                          >
                            {iconName}
                          </span>
                          <h3 className="font-headline text-headline-sm text-light-on-surface" dir="ltr">
                            {kindTitle} · {agentDisplayName(rawAppr.agentId)}
                          </h3>
                        </div>
                        <span
                          role="status"
                          className={`inline-flex items-center gap-gutter-xs px-gutter-sm py-0.5 rounded-full font-label text-label-sm whitespace-nowrap ${badge.className}`}
                        >
                          <span>{badge.text}</span>
                        </span>
                      </header>

                      <div className="flex flex-col gap-gutter-sm">
                        {rawAppr.reason && (
                          <p dir="auto" style={{ unicodeBidi: "plaintext" }} className="font-body text-body-md text-light-on-surface text-pretty">
                            {rawAppr.reason}
                          </p>
                        )}

                        {rawAppr.command && (
                          <div
                            dir="ltr"
                            className="rounded bg-light-surface-container-low border border-light-outline-variant px-gutter-md py-gutter-sm flex items-center justify-between gap-gutter-sm"
                          >
                            <code className="font-mono text-mono-sm text-light-on-surface break-all">
                              {rawAppr.command}
                            </code>
                            <CopyButton text={rawAppr.command} />
                          </div>
                        )}

                        {(rawAppr.cwd || rawAppr.networkHost) && (
                          <div className="flex flex-wrap items-center gap-gutter-xs" dir="ltr">
                            {rawAppr.cwd && (
                              <span className="px-gutter-sm py-0.5 rounded-sm bg-light-surface-container font-mono text-mono-sm text-light-on-surface-variant">
                                cwd: {rawAppr.cwd}
                              </span>
                            )}
                            {rawAppr.networkHost && (
                              <span className="px-gutter-sm py-0.5 rounded-sm bg-light-surface-variant font-mono text-mono-sm text-light-on-surface">
                                host: {rawAppr.networkHost}
                              </span>
                            )}
                          </div>
                        )}
                      </div>

                      {effectiveStatus === "pending" && (
                        <footer className="flex items-center justify-end gap-gutter-sm pt-gutter-sm border-t border-light-outline-variant flex-wrap">
                          <button
                            type="button"
                            onClick={() => void resolveCommandApproval(rawAppr.id, "decline")}
                            className="inline-flex items-center justify-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant font-label text-label-md hover:bg-light-surface-container-low transition-colors duration-state-change ease-state-change"
                          >
                            <span>Reject</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => void resolveCommandApproval(rawAppr.id, "accept_for_session")}
                            className="inline-flex items-center justify-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-light-surface-container-low text-light-on-surface border border-light-outline-variant font-label text-label-md hover:bg-light-surface-container transition-colors duration-state-change ease-state-change"
                          >
                            <span>Allow for Session</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => void resolveCommandApproval(rawAppr.id, "accept")}
                            className="inline-flex items-center justify-center gap-gutter-sm px-gutter-lg py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container transition-colors duration-state-change ease-state-change"
                          >
                            <span>Approve & Run</span>
                          </button>
                        </footer>
                      )}
                    </article>
                  );
                }

                if (ev.eventType === "agent.execution.cancelled") {
                  const agentId = (ev.payload.agentId ?? ev.actorId) as AgentProvider;
                  const partial = String(ev.payload.partialContent ?? "");
                  return (
                    <article
                      key={ev.id}
                      className="rounded-md bg-light-surface-container-lowest border border-light-outline-variant p-gutter-lg flex flex-col gap-gutter-sm"
                    >
                      <header className="flex items-center justify-between gap-gutter-sm">
                        <div className="flex items-center gap-gutter-sm">
                          <span className={`w-2.5 h-2.5 rounded-full ${agentDotClass(agentId)}`} />
                          <h3 className="font-headline text-headline-sm text-light-on-surface" dir="ltr">
                            {agentDisplayName(agentId)}
                          </h3>
                          <span className="px-gutter-sm py-0.5 rounded-full bg-light-surface-container text-light-on-surface-variant font-label text-label-sm whitespace-nowrap">
                            Cancelled
                          </span>
                        </div>
                        <div className="flex items-center gap-gutter-sm">
                          {partial && <CopyButton text={partial} />}
                          <span className="font-mono text-mono-sm text-light-on-surface-variant" dir="ltr">
                            {formatShortTime(ev.createdAt)}
                          </span>
                        </div>
                      </header>
                      {partial ? (
                        <MessageContent text={partial} />
                      ) : (
                        <p className="font-body text-body-sm text-light-on-surface-variant">
                          Execution stopped by user.
                        </p>
                      )}
                    </article>
                  );
                }

                if (ev.eventType === "agent.execution.failed") {
                  const agentId = (ev.payload.agentId ?? ev.actorId) as AgentProvider;
                  const message = String(ev.payload.message ?? "Execution error");
                  return (
                    <article
                      key={ev.id}
                      className="rounded-md bg-light-error-container border border-light-error/20 p-gutter-lg flex flex-col gap-gutter-sm"
                    >
                      <header className="flex items-center justify-between gap-gutter-sm">
                        <div className="flex items-center gap-gutter-sm">
                          <span className={`w-2.5 h-2.5 rounded-full ${agentDotClass(agentId)}`} />
                          <h3 className="font-headline text-headline-sm text-light-on-surface" dir="ltr">
                            {agentDisplayName(agentId)}
                          </h3>
                          <span className="px-gutter-sm py-0.5 rounded-full bg-light-error/15 text-light-error font-label text-label-sm whitespace-nowrap">
                            Error
                          </span>
                        </div>
                        <div className="flex items-center gap-gutter-sm">
                          <CopyButton text={message} />
                          <span className="font-mono text-mono-sm text-light-on-surface-variant" dir="ltr">
                            {formatShortTime(ev.createdAt)}
                          </span>
                        </div>
                      </header>
                      <p dir="auto" style={{ unicodeBidi: "plaintext" }} className="font-body text-body-sm text-light-on-error-container whitespace-pre-wrap leading-relaxed">
                        {message}
                      </p>
                    </article>
                  );
                }

                return null;
              })}

              {/* Synapse Auto-Routing Decision Card */}
              {showAutoRoutingCard && autoRoutingState && (
                <article className="rounded-md bg-light-surface-container-lowest border border-light-primary/40 shadow-[0_8px_28px_rgba(52,211,153,0.08)] p-gutter-lg flex flex-col gap-gutter-sm">
                  <header className="flex items-center justify-between gap-gutter-sm">
                    <div className="flex items-center gap-gutter-sm">
                      <span className="material-symbols-outlined text-[18px] text-light-primary animate-pulse">
                        auto_awesome
                      </span>
                      <h3 className="font-headline text-headline-sm text-light-on-surface">
                        Synapse Smart Router
                      </h3>
                      <span
                        role="status"
                        className="inline-flex items-center gap-gutter-xs px-gutter-sm py-0.5 rounded-full bg-light-primary/15 text-light-primary font-label text-label-sm whitespace-nowrap"
                      >
                        <span>
                          {autoRoutingState.stage === "selected" && autoRoutingState.agentName
                            ? `Selected · ${autoRoutingState.agentName}`
                            : "Deciding..."}
                        </span>
                      </span>
                    </div>
                    <div className="flex items-center gap-gutter-sm font-mono text-mono-sm text-light-on-surface-variant" dir="ltr">
                      <ElapsedSeconds startedAtMs={autoRoutingState.startedAtMs} />
                      <span>· auto-route</span>
                    </div>
                  </header>

                  <div className="flex flex-col gap-gutter-xs">
                    <p className="font-body text-body-sm text-light-on-surface-variant">
                      {autoRoutingState.stage === "selected" && autoRoutingState.agentName
                        ? `Selected ${autoRoutingState.agentName}${
                            autoRoutingState.modelDisplayName
                              ? ` (${autoRoutingState.modelDisplayName})`
                              : ""
                          }${autoRoutingState.reason ? ` — ${autoRoutingState.reason}` : ""} Starting execution...`
                        : "Message received. Synapse is evaluating active agents, capabilities, and cost to pick the best model..."}
                    </p>
                    <div className="h-1.5 w-52 rounded-full bg-light-surface-container terminal-shimmer-bar" />
                  </div>
                </article>
              )}

              {/* Active Streaming Turn Cards */}
              {activeBuffers.map((buf) => (
                <article
                  key={buf.executionId}
                  className="rounded-md bg-light-surface-container-lowest border border-light-primary/35 shadow-[0_8px_28px_rgba(52,211,153,0.08)] p-gutter-lg flex flex-col gap-gutter-md"
                >
                  <header className="flex items-center justify-between gap-gutter-sm">
                    <div className="flex items-center gap-gutter-sm flex-wrap">
                      <span
                        className={`w-2.5 h-2.5 rounded-full emerald-signal-glow ${agentDotClass(buf.agentId)} animate-pulse`}
                        aria-hidden="true"
                      />
                      <h3 className="font-headline text-headline-sm text-light-on-surface" dir="ltr">
                        {agentDisplayName(buf.agentId)}
                      </h3>
                      <span
                        role="status"
                        className="inline-flex items-center gap-gutter-xs px-gutter-sm py-0.5 rounded-full bg-light-secondary text-light-on-secondary font-label text-label-sm whitespace-nowrap"
                      >
                        <span>Responding...</span>
                      </span>
                      {buf.modelDisplayName && (
                        <span
                          title={buf.routingReason ?? ""}
                          className="inline-flex items-center gap-1 px-gutter-sm py-0.5 rounded-full bg-light-primary/10 border border-light-primary/25 text-light-primary font-mono text-[11px] whitespace-nowrap"
                          dir="ltr"
                        >
                          <span className="material-symbols-outlined text-[12px]">
                            {buf.autoRouted ? "auto_awesome" : "tips_and_updates"}
                          </span>
                          <span>
                            {buf.autoRouted ? "Auto · " : ""}
                            {buf.modelDisplayName}
                          </span>
                        </span>
                      )}
                    </div>
                    <div className="flex items-center gap-gutter-sm font-mono text-mono-sm text-light-on-surface-variant" dir="ltr">
                      <ElapsedSeconds startedAtMs={buf.startedAtMs} />
                      <span>· streaming</span>
                    </div>
                  </header>

                  {buf.tools.length > 0 && (
                    <div className="flex flex-wrap gap-gutter-xs" dir="ltr">
                      {buf.tools.slice(-4).map((t, idx) => (
                        <span
                          key={idx}
                          className="px-gutter-sm py-0.5 rounded-sm bg-light-surface-container font-mono text-mono-sm text-light-on-surface-variant"
                        >
                          {t.summary}
                        </span>
                      ))}
                    </div>
                  )}

                  {buf.text ? (
                    <MessageContent text={buf.text} />
                  ) : (
                    <div className="flex flex-col gap-gutter-xs">
                      <p className="font-body text-body-sm text-light-on-surface-variant">
                        {buf.tools.length > 0
                          ? `Running tool (${buf.tools[buf.tools.length - 1].summary})...`
                          : "Processing request and analyzing workspace..."}
                      </p>
                      <div className="h-1.5 w-48 rounded-full bg-light-surface-container terminal-shimmer-bar" />
                    </div>
                  )}
                </article>
              ))}
            </>
          )}
          <div ref={bottomRef} />
        </div>
      </div>
    </div>
  );
}
