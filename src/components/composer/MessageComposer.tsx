import { useEffect, useMemo, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { api } from "../../lib/tauri";
import { useAppStore } from "../../stores/useAppStore";
import { agentDisplayName, agentDotClass } from "../shared/agentMeta";
import type { AgentProvider, RouteRecommendation } from "../../types/domain";

interface SlashOption {
  key: string;
  cmd: string;
  label: string;
  subtitle: string;
  kind: "auto" | "suggest" | "agent" | "all";
  agentId: AgentProvider | null;
}

export function MessageComposer() {
  const selectedAgent = useAppStore((s) => s.selectedAgent);
  const routingMode = useAppStore((s) => s.routingMode);
  const advisorMode = useAppStore((s) => s.advisorMode);
  const hybridAiRouter = useAppStore((s) => s.hybridAiRouter);
  const executionScope = useAppStore((s) => s.executionScope);
  const selectedFiles = useAppStore((s) => s.selectedFiles);
  const activeWorkspaceId = useAppStore((s) => s.activeWorkspaceId);
  const agents = useAppStore((s) => s.agents);

  const setSelectedAgent = useAppStore((s) => s.setSelectedAgent);
  const setRoutingMode = useAppStore((s) => s.setRoutingMode);
  const setAdvisorMode = useAppStore((s) => s.setAdvisorMode);
  const setHybridAiRouter = useAppStore((s) => s.setHybridAiRouter);
  const toggleSelectedFile = useAppStore((s) => s.toggleSelectedFile);
  const setShowFilePicker = useAppStore((s) => s.setShowFilePicker);
  const setShowAgentSettings = useAppStore((s) => s.setShowAgentSettings);
  const sendMessage = useAppStore((s) => s.sendMessage);

  const [input, setInput] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [menuOpenManually, setMenuOpenManually] = useState(false);
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [highlightedIdx, setHighlightedIdx] = useState(0);

  const [suggestion, setSuggestion] = useState<RouteRecommendation | null>(null);
  const [advisorPrompt, setAdvisorPrompt] = useState<string | null>(null);
  const [loadingSuggestion, setLoadingSuggestion] = useState(false);
  const [dismissedText, setDismissedText] = useState<string | null>(null);
  const [pinnedModelOverride, setPinnedModelOverride] = useState<{
    agentId: AgentProvider;
    modelId: string;
  } | null>(null);

  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const optionsRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!optionsOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (optionsRef.current && !optionsRef.current.contains(e.target as Node)) {
        setOptionsOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    return () => window.removeEventListener("mousedown", onPointerDown);
  }, [optionsOpen]);

  const activeAgents = useMemo(
    () => agents.filter((a) => a.enabled && (a.status === "available" || a.status === "running")),
    [agents]
  );

  // Keep selectedAgent pointing to an active agent whenever available
  useEffect(() => {
    if (activeAgents.length > 0 && !activeAgents.some((a) => a.id === selectedAgent)) {
      setSelectedAgent(activeAgents[0].id);
    }
  }, [activeAgents, selectedAgent, setSelectedAgent]);

  // Clear pinned model override if user switches away from the pinned agent or toggles Auto
  useEffect(() => {
    if (
      pinnedModelOverride &&
      (routingMode === "auto" || pinnedModelOverride.agentId !== selectedAgent)
    ) {
      setPinnedModelOverride(null);
    }
  }, [pinnedModelOverride, routingMode, selectedAgent]);

  // Auto-resize textarea height cleanly as lines wrap or Shift+Enter adds newlines
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 144)}px`;
  }, [input]);

  const activeTarget = activeAgents.find((a) => a.id === selectedAgent) ?? activeAgents[0] ?? null;

  // Detect leading "/" token before whitespace, e.g. "/", "/g", "/cod", "/auto"
  const slashMatch = input.match(/^\/([a-zA-Z0-9_-]*)$/);
  const isTypingSlash = slashMatch !== null;
  const slashQuery = slashMatch ? slashMatch[1].toLowerCase() : "";
  const dropdownOpen = isTypingSlash || menuOpenManually;

  // Live debounced Advisor hint (local zero-token classifier only)
  useEffect(() => {
    const trimmed = input.trim();
    const startsWithCommand = trimmed.startsWith("/");
    if (
      !advisorMode ||
      routingMode !== "manual" ||
      activeAgents.length < 2 ||
      startsWithCommand ||
      trimmed.length < 14 ||
      dismissedText === trimmed ||
      advisorPrompt !== null
    ) {
      if (advisorPrompt === null && (!advisorMode || routingMode !== "manual" || trimmed.length < 14)) {
        setSuggestion(null);
      }
      return;
    }

    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const rec = await api.recommendRoute({
          prompt: trimmed,
          currentAgent: activeTarget?.id ?? selectedAgent,
          selectedFiles,
          executionScope,
          allowAiFallback: false,
        });
        if (!cancelled) {
          setSuggestion(rec.isBetterThanCurrent ? rec : null);
        }
      } catch {
        if (!cancelled) setSuggestion(null);
      }
    }, 350);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [
    input,
    advisorMode,
    routingMode,
    activeAgents.length,
    activeTarget?.id,
    selectedAgent,
    selectedFiles,
    executionScope,
    dismissedText,
    advisorPrompt,
  ]);

  const slashOptions: SlashOption[] = useMemo(() => {
    const items: SlashOption[] = [];

    if (activeAgents.length > 0) {
      items.push({
        key: "auto",
        cmd: "/auto",
        label: "Auto (Smart Router)",
        subtitle: "Synapse picks best active provider & model",
        kind: "auto",
        agentId: null,
      });
    }

    if (activeAgents.length > 1) {
      items.push({
        key: "suggest",
        cmd: "/suggest",
        label: "Suggest Best Model",
        subtitle: "Compare active models before sending",
        kind: "suggest",
        agentId: null,
      });
    }

    for (const a of activeAgents) {
      items.push({
        key: a.id,
        cmd: `/${a.id}`,
        label: a.displayName,
        subtitle: a.defaultModel ? `${a.defaultModel} · ${a.transportLabel}` : a.transportLabel,
        kind: "agent",
        agentId: a.id,
      });
    }

    if (activeAgents.length > 1) {
      items.push({
        key: "all",
        cmd: "/all",
        label: "All Active Agents",
        subtitle: `${activeAgents.length} active models`,
        kind: "all",
        agentId: null,
      });
    }

    if (!slashQuery) return items;
    return items.filter(
      (item) =>
        item.key.includes(slashQuery) ||
        item.cmd.toLowerCase().includes(slashQuery) ||
        item.label.toLowerCase().includes(slashQuery)
    );
  }, [activeAgents, slashQuery]);

  useEffect(() => {
    setHighlightedIdx(0);
  }, [slashQuery, dropdownOpen]);

  const stripLeadingSlash = (text: string) =>
    text.trimStart().replace(/^\/(gemini|codex|claude|opencode|grok|cursor|auto|suggest|all)\b\s*/i, "");

  const applySlashOption = (opt: SlashOption) => {
    if (opt.kind === "auto") {
      setRoutingMode("auto");
      setSuggestion(null);
      setAdvisorPrompt(null);
      setInput(isTypingSlash ? "" : stripLeadingSlash(input));
    } else if (opt.kind === "suggest") {
      const cleaned = isTypingSlash ? "" : stripLeadingSlash(input);
      setInput(`/suggest ${cleaned}`);
    } else if (opt.kind === "agent" && opt.agentId) {
      setRoutingMode("manual");
      setSelectedAgent(opt.agentId);
      if (isTypingSlash) {
        setInput(`${opt.cmd} `);
      } else {
        setInput(`${opt.cmd} ${stripLeadingSlash(input)}`);
      }
    } else {
      setRoutingMode("manual");
      if (isTypingSlash) {
        setInput(`${opt.cmd} `);
      } else {
        setInput(`${opt.cmd} ${stripLeadingSlash(input)}`);
      }
    }
    setMenuOpenManually(false);
    textareaRef.current?.focus();
  };

  const runExplicitSuggest = async (promptText: string, forceAi: boolean) => {
    const cleanPrompt = promptText.trim();
    if (!cleanPrompt || activeAgents.length === 0) return;
    setLoadingSuggestion(true);
    setAdvisorPrompt(cleanPrompt);
    try {
      const rec = await api.recommendRoute({
        prompt: cleanPrompt,
        currentAgent: routingMode === "manual" ? activeTarget?.id ?? selectedAgent : null,
        selectedFiles,
        executionScope,
        allowAiFallback: forceAi,
      });
      setSuggestion(rec);
    } catch {
      // ignore advisor errors cleanly
    } finally {
      setLoadingSuggestion(false);
    }
  };

  const sendWithChoice = async (
    rawPrompt: string,
    opts?: { autoRoute?: boolean; agentId?: AgentProvider; modelId?: string | null }
  ) => {
    const text = rawPrompt.trim();
    if (!text || submitting || activeAgents.length === 0) return;
    setSubmitting(true);
    setMenuOpenManually(false);
    setSuggestion(null);
    setAdvisorPrompt(null);
    setDismissedText(null);
    setPinnedModelOverride(null);
    setInput("");
    await sendMessage(text, {
      autoRoute: opts?.autoRoute,
      selectedAgentOverride: opts?.agentId,
      modelOverride: opts?.modelId ?? null,
    });
    setSubmitting(false);
  };

  const submitMessage = async () => {
    if (!input.trim() || submitting || activeAgents.length === 0) return;
    if (isTypingSlash) {
      const chosen = slashOptions[highlightedIdx] ?? slashOptions[0];
      if (chosen) applySlashOption(chosen);
      return;
    }

    // Intercept /suggest <prompt> into explicit Hybrid Advisor Card
    const suggestMatch = input.trim().match(/^\/suggest\s+([\s\S]+)$/i);
    if (suggestMatch) {
      await runExplicitSuggest(suggestMatch[1], hybridAiRouter);
      return;
    }

    const overrideToUse =
      routingMode === "manual" && pinnedModelOverride?.agentId === selectedAgent
        ? pinnedModelOverride.modelId
        : null;

    await sendWithChoice(input, { modelId: overrideToUse });
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing) return;

    if (dropdownOpen && slashOptions.length > 0) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setHighlightedIdx((idx) => (idx + 1) % slashOptions.length);
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        setHighlightedIdx((idx) => (idx - 1 + slashOptions.length) % slashOptions.length);
        return;
      }
      if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey && isTypingSlash)) {
        e.preventDefault();
        const chosen = slashOptions[highlightedIdx] ?? slashOptions[0];
        if (chosen) applySlashOption(chosen);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        setMenuOpenManually(false);
        if (isTypingSlash) setInput("");
        return;
      }
    }

    // Enter sends; Shift+Enter inserts a newline naturally
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void submitMessage();
    }
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    await submitMessage();
  };

  const showAdvisorCard = (loadingSuggestion || suggestion !== null) && activeAgents.length > 0;
  const activePromptForCard = advisorPrompt ?? stripLeadingSlash(input);

  return (
    <div className="shrink-0 px-gutter-xl py-gutter-lg bg-light-surface-container-lowest border-t border-light-outline-variant">
      <form onSubmit={handleSubmit} className="max-w-3xl mx-auto flex flex-col gap-gutter-sm relative">
        {/* Slash Dropdown Menu — shown when typing "/" or clicking active target selector */}
        {dropdownOpen && (
          <div
            role="listbox"
            aria-label="Select Routing Mode or Active Agent"
            className="absolute bottom-full left-0 right-0 mb-gutter-sm z-30 rounded-md bg-light-surface-container-lowest border border-light-outline-variant shadow-lg emerald-panel-shadow overflow-hidden"
          >
            <div className="px-gutter-md py-gutter-xs bg-light-surface-container-low border-b border-light-outline-variant flex items-center justify-between">
              <span className="font-label text-label-sm text-light-on-surface-variant">
                Smart Routing & Active Models
              </span>
              <span className="font-mono text-mono-sm text-light-on-surface-variant">
                ↑↓ · Enter · Esc
              </span>
            </div>

            {slashOptions.length === 0 ? (
              <div className="px-gutter-md py-gutter-md flex items-center justify-between gap-gutter-sm">
                <span className="font-body text-body-sm text-light-on-surface-variant">
                  {activeAgents.length === 0
                    ? "No active agents ready. Enable or connect a CLI in Settings."
                    : "No matching agent found."}
                </span>
                {activeAgents.length === 0 && (
                  <button
                    type="button"
                    onClick={() => {
                      setMenuOpenManually(false);
                      setShowAgentSettings(true);
                    }}
                    className="px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm"
                  >
                    Agent Settings
                  </button>
                )}
              </div>
            ) : (
              <div className="p-gutter-xs flex flex-col gap-0.5 max-h-64 overflow-y-auto">
                {slashOptions.map((opt, idx) => {
                  const active = idx === highlightedIdx;
                  return (
                    <button
                      key={opt.key}
                      type="button"
                      role="option"
                      aria-selected={active}
                      onMouseEnter={() => setHighlightedIdx(idx)}
                      onClick={() => applySlashOption(opt)}
                      className={`w-full px-gutter-md py-gutter-sm rounded flex items-center justify-between gap-gutter-md transition-colors duration-state-change ${
                        active
                          ? "bg-light-surface-container text-light-on-surface"
                          : "hover:bg-light-surface-container-low text-light-on-surface"
                      }`}
                    >
                      <div className="flex items-center gap-gutter-sm min-w-0">
                        {opt.agentId ? (
                          <span
                            className={`w-2.5 h-2.5 rounded-full shrink-0 ${agentDotClass(opt.agentId)}`}
                          />
                        ) : (
                          <span className="material-symbols-outlined text-[16px] text-light-primary shrink-0">
                            {opt.kind === "auto"
                              ? "auto_awesome"
                              : opt.kind === "suggest"
                              ? "tips_and_updates"
                              : "hub"}
                          </span>
                        )}
                        <span className="font-label text-label-lg text-light-on-surface truncate">
                          {opt.label}
                        </span>
                        <span
                          className="font-mono text-mono-sm text-light-on-surface-variant truncate"
                          dir="ltr"
                        >
                          {opt.subtitle}
                        </span>
                      </div>
                      <span
                        className="px-gutter-sm py-0.5 rounded-full bg-light-surface-container-low border border-light-outline-variant font-mono text-mono-sm text-light-primary shrink-0"
                        dir="ltr"
                      >
                        {opt.cmd}
                      </span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        )}

        {/* Route Advisor / Suggestion Card */}
        {showAdvisorCard && (
          <div className="rounded-md bg-light-surface-container-low border border-light-primary/35 px-gutter-md py-gutter-sm flex flex-col gap-gutter-xs shadow-sm">
            {loadingSuggestion ? (
              <div className="flex items-center gap-gutter-sm text-light-primary">
                <span className="material-symbols-outlined text-[16px] animate-pulse">
                  auto_awesome
                </span>
                <span className="font-label text-label-md">
                  Analyzing active models & cost/capability fit...
                </span>
              </div>
            ) : (
              suggestion && (
                <>
                  <div className="flex items-center justify-between gap-gutter-sm flex-wrap">
                    <div className="flex items-center gap-gutter-xs flex-wrap min-w-0">
                      <span className="material-symbols-outlined text-[16px] text-light-primary shrink-0">
                        tips_and_updates
                      </span>
                      <span className="font-label text-label-md text-light-on-surface">
                        Recommended:
                      </span>
                      <span className="inline-flex items-center gap-1 font-label text-label-md text-light-primary" dir="ltr">
                        <span className={`w-2 h-2 rounded-full ${agentDotClass(suggestion.agentId)}`} />
                        <span>{suggestion.agentName}</span>
                        <span className="font-mono text-mono-sm">
                          ({suggestion.modelDisplayName})
                        </span>
                      </span>
                      <span className="px-1.5 py-0.5 rounded-sm bg-light-surface-container font-mono text-[11px] text-light-on-surface-variant">
                        {suggestion.costTier} cost · {suggestion.costComparison}
                      </span>
                      <span className="px-1.5 py-0.5 rounded-sm bg-light-primary/10 font-mono text-[10px] text-light-primary">
                        {suggestion.source === "ai_router" ? "AI Router" : "Local"}
                      </span>
                    </div>
                    <button
                      type="button"
                      onClick={() => {
                        setDismissedText(input.trim());
                        setSuggestion(null);
                        setAdvisorPrompt(null);
                      }}
                      className="p-0.5 text-light-on-surface-variant hover:text-light-on-surface"
                      aria-label="Dismiss recommendation"
                    >
                      <span className="material-symbols-outlined text-[16px]">close</span>
                    </button>
                  </div>

                  <p className="font-body text-body-sm text-light-on-surface-variant">
                    {suggestion.reason}
                  </p>

                  <div className="flex items-center justify-between gap-gutter-sm flex-wrap pt-0.5">
                    <div className="flex items-center gap-gutter-xs flex-wrap">
                      <button
                        type="button"
                        disabled={submitting || !activePromptForCard.trim()}
                        onClick={() =>
                          void sendWithChoice(activePromptForCard, {
                            autoRoute: false,
                            agentId: suggestion.agentId,
                            modelId: suggestion.modelId,
                          })
                        }
                        className="px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm hover:bg-light-primary-container disabled:opacity-50"
                      >
                        Use {suggestion.agentName} & Send
                      </button>

                      {advisorPrompt === null && (
                        <button
                          type="button"
                          onClick={() => {
                            setRoutingMode("manual");
                            setSelectedAgent(suggestion.agentId);
                            setPinnedModelOverride({
                              agentId: suggestion.agentId,
                              modelId: suggestion.modelId,
                            });
                            setSuggestion(null);
                          }}
                          className="px-gutter-sm py-1 rounded bg-light-surface-container-lowest border border-light-outline-variant font-label text-label-sm text-light-on-surface hover:bg-light-surface-container"
                        >
                          Switch Target
                        </button>
                      )}

                      {advisorPrompt !== null &&
                        activeTarget &&
                        activeTarget.id !== suggestion.agentId && (
                          <button
                            type="button"
                            disabled={submitting}
                            onClick={() =>
                              void sendWithChoice(activePromptForCard, {
                                autoRoute: false,
                                agentId: activeTarget.id,
                              })
                            }
                            className="px-gutter-sm py-1 rounded bg-light-surface-container-lowest border border-light-outline-variant font-label text-label-sm text-light-on-surface hover:bg-light-surface-container"
                          >
                            Keep {activeTarget.displayName} & Send
                          </button>
                        )}
                    </div>

                    {hybridAiRouter && suggestion.source !== "ai_router" && activePromptForCard.trim().length >= 12 && (
                      <button
                        type="button"
                        onClick={() => void runExplicitSuggest(activePromptForCard, true)}
                        className="inline-flex items-center gap-1 font-label text-label-sm text-light-primary hover:underline"
                      >
                        <span className="material-symbols-outlined text-[14px]">auto_awesome</span>
                        <span>Ask AI Router</span>
                      </button>
                    )}
                  </div>
                </>
              )
            )}
          </div>
        )}

        {/* Selected Files & Pinned Advisor Model Chip */}
        {(selectedFiles.length > 0 || pinnedModelOverride) && (
          <div className="flex flex-wrap items-center gap-gutter-xs" dir="ltr">
            {pinnedModelOverride && (
              <button
                type="button"
                onClick={() => setPinnedModelOverride(null)}
                className="inline-flex items-center gap-1 px-gutter-sm py-0.5 rounded-sm bg-light-primary/10 border border-light-primary/30 font-mono text-mono-sm text-light-primary hover:bg-light-primary/15"
                title="Clear advisor-selected model override"
              >
                <span className="material-symbols-outlined text-[12px]">tips_and_updates</span>
                <span>{pinnedModelOverride.modelId}</span>
                <span className="material-symbols-outlined text-[12px]">close</span>
              </button>
            )}
            {selectedFiles.map((file) => (
              <button
                key={file}
                type="button"
                onClick={() => toggleSelectedFile(file)}
                className="inline-flex items-center gap-1 px-gutter-sm py-0.5 rounded-sm bg-light-surface-container border border-light-outline-variant font-mono text-mono-sm text-light-on-surface hover:bg-light-surface-variant"
                title="Remove file from context"
              >
                <span>{file}</span>
                <span className="material-symbols-outlined text-[12px]">close</span>
              </button>
            ))}
          </div>
        )}

        <div className="flex items-end gap-gutter-sm">
          {/* Compact Active Target Button (Auto or Selected Agent) */}
          {activeAgents.length > 0 ? (
            <button
              type="button"
              onClick={() => {
                setOptionsOpen(false);
                setMenuOpenManually((o) => !o);
              }}
              title="Switch routing mode or active agent (or type /)"
              className={`h-[38px] inline-flex items-center gap-1.5 px-gutter-md rounded border font-label text-label-md shrink-0 transition-colors duration-state-change ${
                routingMode === "auto"
                  ? "bg-light-primary/10 border-light-primary/40 text-light-primary hover:bg-light-primary/15"
                  : "bg-light-surface-container-low border-light-outline-variant text-light-on-surface hover:bg-light-surface-container"
              }`}
            >
              {routingMode === "auto" ? (
                <>
                  <span className="material-symbols-outlined text-[16px]">auto_awesome</span>
                  <span>Auto</span>
                </>
              ) : (
                activeTarget && (
                  <>
                    <span className={`w-2 h-2 rounded-full ${agentDotClass(activeTarget.id)}`} />
                    <span>{agentDisplayName(activeTarget.id)}</span>
                  </>
                )
              )}
              <span className="material-symbols-outlined text-[15px] text-light-on-surface-variant">
                unfold_more
              </span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => setShowAgentSettings(true)}
              className="h-[38px] inline-flex items-center gap-1 px-gutter-md rounded bg-light-surface-variant text-light-on-surface border border-light-outline-variant font-label text-label-sm shrink-0"
            >
              <span>No active agents</span>
            </button>
          )}

          {/* Compact Composer Options / Settings Popover Button */}
          <div ref={optionsRef} className="relative shrink-0">
            <button
              type="button"
              onClick={() => {
                setMenuOpenManually(false);
                setOptionsOpen((o) => !o);
              }}
              title="Composer options (Attach files, Advisor, Smart Auto, Hybrid AI)"
              aria-label="Composer options"
              aria-expanded={optionsOpen}
              className={`relative inline-flex items-center justify-center gap-1 h-[38px] px-gutter-sm rounded border transition-colors duration-state-change ${
                optionsOpen || selectedFiles.length > 0
                  ? "bg-light-surface-variant/60 border-light-primary/50 text-light-primary"
                  : "bg-light-surface-container-low border-light-outline-variant text-light-on-surface-variant hover:bg-light-surface-container hover:text-light-on-surface"
              }`}
            >
              <span className="material-symbols-outlined text-[18px]">tune</span>
              {selectedFiles.length > 0 && (
                <span className="font-mono text-mono-sm tabular-nums">{selectedFiles.length}</span>
              )}
            </button>

            {optionsOpen && (
              <div className="absolute bottom-full left-0 mb-gutter-sm z-30 w-64 rounded-md bg-light-surface-container-lowest border border-light-outline-variant shadow-lg emerald-panel-shadow p-gutter-xs flex flex-col gap-0.5">
                {activeWorkspaceId && (
                  <button
                    type="button"
                    onClick={() => {
                      setOptionsOpen(false);
                      setShowFilePicker(true);
                    }}
                    className="w-full px-gutter-sm py-2 rounded flex items-center justify-between gap-gutter-sm hover:bg-light-surface-container text-left transition-colors"
                  >
                    <div className="flex items-center gap-gutter-xs text-light-on-surface">
                      <span className="material-symbols-outlined text-[17px] text-light-on-surface-variant">
                        attach_file
                      </span>
                      <span className="font-label text-label-md">Attach Files</span>
                    </div>
                    {selectedFiles.length > 0 && (
                      <span className="px-1.5 py-0.5 rounded-sm bg-light-primary/10 font-mono text-[11px] text-light-primary tabular-nums">
                        {selectedFiles.length}
                      </span>
                    )}
                  </button>
                )}

                {activeAgents.length > 1 && (
                  <button
                    type="button"
                    disabled={input.trim().length < 8 || input.trim().startsWith("/")}
                    onClick={() => {
                      setOptionsOpen(false);
                      void runExplicitSuggest(input, hybridAiRouter);
                    }}
                    className="w-full px-gutter-sm py-2 rounded flex items-center justify-between gap-gutter-sm hover:bg-light-surface-container disabled:opacity-45 text-left transition-colors"
                  >
                    <div className="flex items-center gap-gutter-xs text-light-on-surface">
                      <span className="material-symbols-outlined text-[17px] text-light-primary">
                        tips_and_updates
                      </span>
                      <span className="font-label text-label-md">Suggest Best Model</span>
                    </div>
                    <span className="font-mono text-[11px] text-light-on-surface-variant">/suggest</span>
                  </button>
                )}

                <div className="my-0.5 border-t border-light-outline-variant" />

                {activeAgents.length > 0 && (
                  <button
                    type="button"
                    onClick={() => setRoutingMode(routingMode === "auto" ? "manual" : "auto")}
                    className="w-full px-gutter-sm py-2 rounded flex items-center justify-between gap-gutter-sm hover:bg-light-surface-container text-left transition-colors"
                  >
                    <div className="flex items-center gap-gutter-xs text-light-on-surface">
                      <span className="material-symbols-outlined text-[17px] text-light-primary">
                        auto_awesome
                      </span>
                      <span className="font-label text-label-md">Smart Auto Route</span>
                    </div>
                    <span
                      className={`px-1.5 py-0.5 rounded-sm font-mono text-[10px] ${
                        routingMode === "auto"
                          ? "bg-light-primary text-light-on-primary"
                          : "bg-light-surface-container text-light-on-surface-variant"
                      }`}
                    >
                      {routingMode === "auto" ? "ON" : "OFF"}
                    </span>
                  </button>
                )}

                {activeAgents.length > 1 && (
                  <button
                    type="button"
                    onClick={() => setAdvisorMode(!advisorMode)}
                    className="w-full px-gutter-sm py-2 rounded flex items-center justify-between gap-gutter-sm hover:bg-light-surface-container text-left transition-colors"
                  >
                    <div className="flex items-center gap-gutter-xs text-light-on-surface">
                      <span className="material-symbols-outlined text-[17px] text-light-on-surface-variant">
                        lightbulb
                      </span>
                      <span className="font-label text-label-md">Live Advisor Hints</span>
                    </div>
                    <span
                      className={`px-1.5 py-0.5 rounded-sm font-mono text-[10px] ${
                        advisorMode
                          ? "bg-light-primary text-light-on-primary"
                          : "bg-light-surface-container text-light-on-surface-variant"
                      }`}
                    >
                      {advisorMode ? "ON" : "OFF"}
                    </span>
                  </button>
                )}

                <button
                  type="button"
                  onClick={() => setHybridAiRouter(!hybridAiRouter)}
                  className="w-full px-gutter-sm py-2 rounded flex items-center justify-between gap-gutter-sm hover:bg-light-surface-container text-left transition-colors"
                >
                  <div className="flex items-center gap-gutter-xs text-light-on-surface">
                    <span className="material-symbols-outlined text-[17px] text-light-on-surface-variant">
                      psychology
                    </span>
                    <span className="font-label text-label-md">Hybrid AI Judge</span>
                  </div>
                  <span
                    className={`px-1.5 py-0.5 rounded-sm font-mono text-[10px] ${
                      hybridAiRouter
                        ? "bg-light-primary text-light-on-primary"
                        : "bg-light-surface-container text-light-on-surface-variant"
                    }`}
                  >
                    {hybridAiRouter ? "ON" : "OFF"}
                  </span>
                </button>
              </div>
            )}
          </div>

          <label className="flex-1 flex">
            <span className="sr-only">New message</span>
            <textarea
              ref={textareaRef}
              rows={1}
              dir="auto"
              value={input}
              onChange={(e) => {
                setInput(e.target.value);
                setAdvisorPrompt(null);
                if (!e.target.value.startsWith("/")) {
                  setMenuOpenManually(false);
                }
              }}
              onKeyDown={handleKeyDown}
              disabled={activeAgents.length === 0}
              placeholder={
                activeAgents.length === 0
                  ? "Enable and connect an agent in Settings..."
                  : routingMode === "auto"
                  ? "Auto mode: write a prompt..."
                  : "Message... (Shift+Enter for newline · /)"
              }
              className="w-full min-h-[38px] max-h-36 resize-none overflow-y-auto rounded bg-light-surface-container-low border border-light-outline-variant px-gutter-md py-2 font-body text-body-md text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:ring-1 focus:ring-light-primary focus:outline-none emerald-focus-ring disabled:opacity-60"
            />
          </label>

          <button
            type="submit"
            disabled={!input.trim() || submitting || activeAgents.length === 0}
            className="h-[38px] inline-flex items-center justify-center gap-gutter-xs px-gutter-lg rounded bg-light-primary text-light-on-primary font-label text-label-lg font-semibold hover:bg-light-primary-container active:-translate-y-px disabled:opacity-50 transition-all duration-state-change ease-state-change shrink-0"
          >
            <span className="material-symbols-outlined text-[18px]" aria-hidden="true">
              send
            </span>
            <span>Send</span>
          </button>
        </div>
      </form>
    </div>
  );
}
