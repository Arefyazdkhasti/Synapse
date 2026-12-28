import { useEffect, useMemo, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { useAppStore } from "../../stores/useAppStore";
import { agentDisplayName, agentDotClass } from "../shared/agentMeta";
import type { AgentProvider } from "../../types/domain";

interface SlashOption {
  key: string;
  cmd: string;
  label: string;
  subtitle: string;
  agentId: AgentProvider | null;
}

export function MessageComposer() {
  const selectedAgent = useAppStore((s) => s.selectedAgent);
  const selectedFiles = useAppStore((s) => s.selectedFiles);
  const activeWorkspaceId = useAppStore((s) => s.activeWorkspaceId);
  const agents = useAppStore((s) => s.agents);
  const setSelectedAgent = useAppStore((s) => s.setSelectedAgent);
  const toggleSelectedFile = useAppStore((s) => s.toggleSelectedFile);
  const setShowFilePicker = useAppStore((s) => s.setShowFilePicker);
  const setShowAgentSettings = useAppStore((s) => s.setShowAgentSettings);
  const sendMessage = useAppStore((s) => s.sendMessage);

  const [input, setInput] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [menuOpenManually, setMenuOpenManually] = useState(false);
  const [highlightedIdx, setHighlightedIdx] = useState(0);
  const textareaRef = useRef<HTMLTextAreaElement>(null);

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

  // Auto-resize textarea height cleanly as lines wrap or Shift+Enter adds newlines
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 144)}px`;
  }, [input]);

  const activeTarget = activeAgents.find((a) => a.id === selectedAgent) ?? activeAgents[0] ?? null;

  // Detect leading "/" token before whitespace, e.g. "/", "/g", "/cod"
  const slashMatch = input.match(/^\/([a-zA-Z0-9_-]*)$/);
  const isTypingSlash = slashMatch !== null;
  const slashQuery = slashMatch ? slashMatch[1].toLowerCase() : "";
  const dropdownOpen = isTypingSlash || menuOpenManually;

  const slashOptions: SlashOption[] = useMemo(() => {
    const items: SlashOption[] = activeAgents.map((a) => ({
      key: a.id,
      cmd: `/${a.id}`,
      label: a.displayName,
      subtitle: a.defaultModel ? `${a.defaultModel} · ${a.transportLabel}` : a.transportLabel,
      agentId: a.id,
    }));

    if (activeAgents.length > 1) {
      items.push({
        key: "all",
        cmd: "/all",
        label: "همه Agentهای فعال",
        subtitle: `${activeAgents.length} active models`,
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

  const applySlashOption = (opt: SlashOption) => {
    if (opt.agentId) {
      setSelectedAgent(opt.agentId);
    }
    if (isTypingSlash) {
      setInput(`${opt.cmd} `);
    } else {
      const stripped = input
        .trimStart()
        .replace(/^\/(gemini|codex|claude|opencode|grok|cursor|all)\b\s*/i, "");
      setInput(`${opt.cmd} ${stripped}`);
    }
    setMenuOpenManually(false);
    textareaRef.current?.focus();
  };

  const submitMessage = async () => {
    if (!input.trim() || submitting || activeAgents.length === 0) return;
    if (isTypingSlash) {
      const chosen = slashOptions[highlightedIdx] ?? slashOptions[0];
      if (chosen) applySlashOption(chosen);
      return;
    }
    const text = input;
    setSubmitting(true);
    setMenuOpenManually(false);
    setInput("");
    await sendMessage(text);
    setSubmitting(false);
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

  return (
    <div className="shrink-0 px-gutter-xl py-gutter-lg bg-light-surface-container-lowest border-t border-light-outline-variant">
      <form onSubmit={handleSubmit} className="max-w-3xl mx-auto flex flex-col gap-gutter-sm relative">
        {/* Slash Dropdown Menu — shown when typing "/" or clicking active model selector */}
        {dropdownOpen && (
          <div
            role="listbox"
            aria-label="انتخاب Agent فعال"
            className="absolute bottom-full left-0 right-0 mb-gutter-sm z-30 rounded-md bg-light-surface-container-lowest border border-light-outline-variant shadow-lg emerald-panel-shadow overflow-hidden"
          >
            <div className="px-gutter-md py-gutter-xs bg-light-surface-container-low border-b border-light-outline-variant flex items-center justify-between">
              <span className="font-label text-label-sm text-light-on-surface-variant">
                مدل‌ها و Agentهای فعال
              </span>
              <span className="font-mono text-mono-sm text-light-on-surface-variant" dir="ltr">
                ↑↓ · Enter · Esc
              </span>
            </div>

            {slashOptions.length === 0 ? (
              <div className="px-gutter-md py-gutter-md flex items-center justify-between gap-gutter-sm">
                <span className="font-body text-body-sm text-light-on-surface-variant">
                  {activeAgents.length === 0
                    ? "هیچ Agent فعالی آماده نیست. از تنظیمات یک CLI را فعال یا متصل کنید."
                    : "موردی با این عبارت یافت نشد."}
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
                    تنظیمات Agentها
                  </button>
                )}
              </div>
            ) : (
              <div className="p-gutter-xs flex flex-col gap-0.5 max-h-60 overflow-y-auto">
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
                            hub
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

        {selectedFiles.length > 0 && (
          <div className="flex flex-wrap items-center gap-gutter-xs" dir="ltr">
            {selectedFiles.map((file) => (
              <button
                key={file}
                type="button"
                onClick={() => toggleSelectedFile(file)}
                className="inline-flex items-center gap-1 px-gutter-sm py-0.5 rounded-sm bg-light-surface-container border border-light-outline-variant font-mono text-mono-sm text-light-on-surface hover:bg-light-surface-variant"
                title="حذف فایل از Context"
              >
                <span>{file}</span>
                <span className="material-symbols-outlined text-[12px]">close</span>
              </button>
            ))}
          </div>
        )}

        <div className="flex items-end gap-gutter-sm">
          {/* Compact Active Target Button (toggles active-models dropdown) */}
          {activeTarget ? (
            <button
              type="button"
              onClick={() => setMenuOpenManually((o) => !o)}
              title="تغییر Agent فعال (یا تایپ /)"
              className="h-[38px] inline-flex items-center gap-1.5 px-gutter-md rounded bg-light-surface-container-low border border-light-outline-variant hover:bg-light-surface-container font-label text-label-md text-light-on-surface shrink-0 transition-colors duration-state-change"
              dir="ltr"
            >
              <span className={`w-2 h-2 rounded-full ${agentDotClass(activeTarget.id)}`} />
              <span>{agentDisplayName(activeTarget.id)}</span>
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
              <span>هیچ Agent فعالی نیست</span>
            </button>
          )}

          {activeWorkspaceId && (
            <button
              type="button"
              onClick={() => setShowFilePicker(true)}
              title="پیوست فایل‌های Workspace به Context"
              className={`inline-flex items-center justify-center gap-1 h-[38px] px-gutter-sm rounded border transition-colors duration-state-change shrink-0 ${
                selectedFiles.length > 0
                  ? "bg-light-surface-variant/60 border-light-primary text-light-primary"
                  : "bg-light-surface-container-low border-light-outline-variant text-light-on-surface-variant hover:bg-light-surface-container"
              }`}
            >
              <span className="material-symbols-outlined text-[18px]">attach_file</span>
              {selectedFiles.length > 0 && (
                <span className="font-mono text-mono-sm tabular-nums">{selectedFiles.length}</span>
              )}
            </button>
          )}

          <label className="flex-1 flex">
            <span className="sr-only">پیام جدید</span>
            <textarea
              ref={textareaRef}
              rows={1}
              value={input}
              onChange={(e) => {
                setInput(e.target.value);
                if (!e.target.value.startsWith("/")) {
                  setMenuOpenManually(false);
                }
              }}
              onKeyDown={handleKeyDown}
              disabled={activeAgents.length === 0}
              placeholder={
                activeAgents.length > 0
                  ? "پیام خود را بنویسید (Shift+Enter خط جدید · / انتخاب مدل فعال)..."
                  : "ابتدا از تنظیمات حداقل یک Agent را فعال و متصل کنید..."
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
            <span>ارسال</span>
          </button>
        </div>
      </form>
    </div>
  );
}
