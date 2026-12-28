import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  EDITOR_OPTIONS,
  PERSIAN_FONT_OPTIONS,
  type PersianFont,
  type PreferredEditor,
} from "../../lib/preferences";
import { api } from "../../lib/tauri";
import { useAppStore } from "../../stores/useAppStore";
import { agentDotClass, agentStatusLabel } from "../shared/agentMeta";
import type { AgentInfo, AgentModelOption } from "../../types/domain";

export function AgentSettingsModal() {
  const show = useAppStore((s) => s.showAgentSettings);
  const agents = useAppStore((s) => s.agents);
  const agentModels = useAppStore((s) => s.agentModels);
  const loadingModels = useAppStore((s) => s.loadingModels);
  const probingAgents = useAppStore((s) => s.probingAgents);
  const theme = useAppStore((s) => s.theme);
  const persianFont = useAppStore((s) => s.persianFont);
  const preferredEditor = useAppStore((s) => s.preferredEditor);
  const hybridAiRouter = useAppStore((s) => s.hybridAiRouter);

  const setShowAgentSettings = useAppStore((s) => s.setShowAgentSettings);
  const refreshAgents = useAppStore((s) => s.refreshAgents);
  const loadAgentModels = useAppStore((s) => s.loadAgentModels);
  const saveAgentConfig = useAppStore((s) => s.saveAgentConfig);
  const setTheme = useAppStore((s) => s.setTheme);
  const setPersianFont = useAppStore((s) => s.setPersianFont);
  const setPreferredEditor = useAppStore((s) => s.setPreferredEditor);
  const setHybridAiRouter = useAppStore((s) => s.setHybridAiRouter);

  const [notifStatus, setNotifStatus] = useState<string | null>(null);
  const [testingNotif, setTestingNotif] = useState(false);

  if (!show) return null;

  const isDark = theme === "dark";

  return (
    <div className="fixed inset-0 z-50 bg-black/45 backdrop-blur-[2px] flex items-center justify-center p-gutter-lg">
      <div className="w-full max-w-2xl rounded-md bg-light-surface-container-lowest border border-light-outline-variant shadow-lg emerald-panel-shadow flex flex-col max-h-[88vh]">
        <header className="px-gutter-xl py-gutter-lg border-b border-light-outline-variant flex items-center justify-between">
          <div className="flex flex-col gap-0.5">
            <h2 className="font-headline text-headline-md text-light-on-surface">
              Synapse Settings
            </h2>
            <p className="font-body text-body-sm text-light-on-surface-variant">
              Appearance, font preferences, default editor, notifications, and local AI CLIs
            </p>
          </div>
          <div className="flex items-center gap-gutter-sm">
            <button
              type="button"
              disabled={probingAgents || loadingModels}
              onClick={() => {
                void refreshAgents();
                void loadAgentModels();
              }}
              className="inline-flex items-center gap-1 px-gutter-md py-gutter-xs rounded bg-light-surface-container-low border border-light-outline-variant font-label text-label-md text-light-on-surface hover:bg-light-surface-container disabled:opacity-50"
            >
              <span className="material-symbols-outlined text-[16px]">refresh</span>
              <span>{probingAgents || loadingModels ? "Checking..." : "Recheck CLIs & Models"}</span>
            </button>
            <button
              type="button"
              onClick={() => setShowAgentSettings(false)}
              className="w-8 h-8 inline-flex items-center justify-center rounded hover:bg-light-surface-container text-light-on-surface"
              aria-label="Close"
            >
              <span className="material-symbols-outlined text-[18px]">close</span>
            </button>
          </div>
        </header>

        <div className="p-gutter-xl overflow-y-auto flex flex-col gap-gutter-xl">
          {/* Appearance & Fonts Section */}
          <section className="flex flex-col gap-gutter-sm">
            <span className="font-label text-label-sm text-light-on-surface-variant" dir="ltr">
              APPEARANCE & TYPOGRAPHY
            </span>
            <div className="rounded-md bg-light-surface-container-low border border-light-outline-variant p-gutter-lg flex flex-col gap-gutter-md">
              {/* Dark Mode Toggle */}
              <div className="flex items-center justify-between gap-gutter-md">
                <div className="flex items-center gap-gutter-sm">
                  <span className="material-symbols-outlined text-[20px] text-light-primary">
                    {isDark ? "dark_mode" : "light_mode"}
                  </span>
                  <div className="flex flex-col">
                    <span className="font-headline text-headline-sm text-light-on-surface">
                      Dark Mode (Soft Obsidian Emerald)
                    </span>
                    <span className="font-body text-body-sm text-light-on-surface-variant">
                      Soft obsidian surface with calm Emerald accents across main & Mini windows
                    </span>
                  </div>
                </div>

                <button
                  type="button"
                  role="switch"
                  aria-checked={isDark}
                  aria-label="Toggle dark and light theme"
                  onClick={() => setTheme(isDark ? "light" : "dark")}
                  dir="ltr"
                  className={`relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border transition-colors duration-state-change ease-state-change focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                    isDark
                      ? "bg-light-primary border-light-primary"
                      : "bg-light-surface-dim border-light-outline-variant"
                  }`}
                >
                  <span
                    className={`pointer-events-none inline-block h-3.5 w-3.5 transform rounded-full bg-light-on-primary shadow-sm transition-transform duration-state-change ease-state-change ${
                      isDark ? "translate-x-4" : "translate-x-0.5"
                    }`}
                  />
                </button>
              </div>

              {/* Font Selection */}
              <div className="pt-gutter-sm border-t border-light-outline-variant flex flex-col sm:flex-row sm:items-center justify-between gap-gutter-sm">
                <div className="flex flex-col">
                  <span className="font-headline text-headline-sm text-light-on-surface">
                    Multilingual Text Font
                  </span>
                  <span className="font-body text-body-sm text-light-on-surface-variant" dir="ltr">
                    Primary: Inter · Multilingual fallback: bundled SIL fonts · Code: JetBrains Mono
                  </span>
                </div>

                <select
                  value={persianFont}
                  onChange={(e) => setPersianFont(e.target.value as PersianFont)}
                  className="rounded bg-light-surface-container-lowest border border-light-outline-variant px-gutter-md py-1.5 font-body text-body-md text-light-on-surface focus:border-light-primary focus:outline-none"
                >
                  {PERSIAN_FONT_OPTIONS.map((f) => (
                    <option key={f.id} value={f.id}>
                      {f.label}
                    </option>
                  ))}
                </select>
              </div>

              {/* Preferred Code Editor */}
              <div className="pt-gutter-sm border-t border-light-outline-variant flex flex-col sm:flex-row sm:items-center justify-between gap-gutter-sm">
                <div className="flex flex-col">
                  <span className="font-headline text-headline-sm text-light-on-surface">
                    Default Code Editor
                  </span>
                  <span className="font-body text-body-sm text-light-on-surface-variant">
                    Open referenced files and line numbers directly from agent responses
                  </span>
                </div>

                <select
                  value={preferredEditor}
                  onChange={(e) => setPreferredEditor(e.target.value as PreferredEditor)}
                  className="rounded bg-light-surface-container-lowest border border-light-outline-variant px-gutter-md py-1.5 font-body text-body-md text-light-on-surface focus:border-light-primary focus:outline-none"
                >
                  {EDITOR_OPTIONS.map((ed) => (
                    <option key={ed.id} value={ed.id}>
                      {ed.label}
                    </option>
                  ))}
                </select>
              </div>

              {/* Desktop Notification Test */}
              <div className="pt-gutter-sm border-t border-light-outline-variant flex flex-col sm:flex-row sm:items-center justify-between gap-gutter-sm">
                <div className="flex flex-col">
                  <span className="font-headline text-headline-sm text-light-on-surface">
                    macOS Desktop Notifications
                  </span>
                  <span className="font-body text-body-sm text-light-on-surface-variant">
                    {notifStatus ?? "Notify when an agent needs your decision or finishes in the background"}
                  </span>
                </div>
                <button
                  type="button"
                  disabled={testingNotif}
                  onClick={async () => {
                    setTestingNotif(true);
                    setNotifStatus("Sending test notification...");
                    try {
                      const via = await api.sendTestNotification();
                      setNotifStatus(`Notification sent (${via})`);
                    } catch (err) {
                      setNotifStatus(
                        err instanceof Error ? err.message : String(err)
                      );
                    } finally {
                      setTestingNotif(false);
                    }
                  }}
                  className="px-gutter-md py-1.5 rounded bg-light-surface-container-lowest border border-light-outline-variant font-label text-label-md text-light-on-surface hover:bg-light-surface-container disabled:opacity-50 shrink-0"
                >
                  {testingNotif ? "Sending..." : "Test Notification"}
                </button>
              </div>

              {/* Hybrid AI Router Fallback */}
              <div className="pt-gutter-sm border-t border-light-outline-variant flex items-center justify-between gap-gutter-md">
                <div className="flex flex-col">
                  <span className="font-headline text-headline-sm text-light-on-surface">
                    Hybrid AI Router Fallback
                  </span>
                  <span className="font-body text-body-sm text-light-on-surface-variant">
                    Uses instant local scoring by default; consults a fast active CLI when a prompt is ambiguous
                  </span>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={hybridAiRouter}
                  aria-label="Toggle Hybrid AI Router Fallback"
                  onClick={() => setHybridAiRouter(!hybridAiRouter)}
                  dir="ltr"
                  className={`relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border transition-colors duration-state-change ease-state-change focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary ${
                    hybridAiRouter
                      ? "bg-light-primary border-light-primary"
                      : "bg-light-surface-dim border-light-outline-variant"
                  }`}
                >
                  <span
                    className={`pointer-events-none inline-block h-3.5 w-3.5 transform rounded-full bg-light-on-primary shadow-sm transition-transform duration-state-change ease-state-change ${
                      hybridAiRouter ? "translate-x-4" : "translate-x-0.5"
                    }`}
                  />
                </button>
              </div>
            </div>
          </section>

          {/* Agents Section (moved from Sidebar) */}
          <section className="flex flex-col gap-gutter-sm">
            <div className="flex items-center justify-between">
              <span className="font-label text-label-sm text-light-on-surface-variant" dir="ltr">
                AGENTS & CLI PROVIDERS
              </span>
              <span className="font-label text-label-sm text-light-on-surface-variant">
                Independent Sessions
              </span>
            </div>

            <div className="flex flex-col gap-gutter-md">
              {agents.map((agent) => (
                <AgentConfigRow
                  key={agent.id}
                  agent={agent}
                  models={agentModels[agent.id] ?? []}
                  loadingModels={loadingModels}
                  onRefreshModels={() => loadAgentModels(agent.id)}
                  onSave={(cfg) => saveAgentConfig(cfg)}
                />
              ))}
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}

function AgentConfigRow({
  agent,
  models,
  loadingModels,
  onRefreshModels,
  onSave,
}: {
  agent: AgentInfo;
  models: AgentModelOption[];
  loadingModels: boolean;
  onRefreshModels: () => Promise<void>;
  onSave: (cfg: {
    agentId: AgentInfo["id"];
    customExecutablePath: string | null;
    defaultModel: string | null;
    enabled: boolean;
  }) => Promise<void>;
}) {
  const [customPath, setCustomPath] = useState(agent.customExecutablePath ?? "");
  const [model, setModel] = useState(agent.defaultModel ?? "");
  const [enabled, setEnabled] = useState(agent.enabled);
  const [saving, setSaving] = useState(false);
  const [modelsOpen, setModelsOpen] = useState(false);

  useEffect(() => {
    setModel(agent.defaultModel ?? "");
  }, [agent.defaultModel]);

  useEffect(() => {
    setEnabled(agent.enabled);
    if (!agent.enabled) {
      setModelsOpen(false);
    }
  }, [agent.enabled]);

  const activeOption =
    models.find((m) => m.id === model.trim()) ??
    (!model.trim() ? models.find((m) => m.isDefault) : undefined);

  const selectAndSaveModel = async (nextModel: string) => {
    setModel(nextModel);
    setModelsOpen(false);
    setSaving(true);
    await onSave({
      agentId: agent.id,
      customExecutablePath: customPath.trim() || null,
      defaultModel: nextModel.trim() || null,
      enabled,
    });
    setSaving(false);
  };

  const label = agentStatusLabel(agent.status, false, enabled);

  const handleBrowse = async () => {
    const selected = await open({
      multiple: false,
      directory: false,
      title: `Select ${agent.displayName} Executable`,
    });
    if (typeof selected === "string") {
      setCustomPath(selected);
    }
  };

  const handleToggleEnabled = async () => {
    const next = !enabled;
    setEnabled(next);
    if (!next) {
      setModelsOpen(false);
    }
    setSaving(true);
    await onSave({
      agentId: agent.id,
      customExecutablePath: customPath.trim() || null,
      defaultModel: model.trim() || null,
      enabled: next,
    });
    setSaving(false);
  };

  return (
    <div
      className={`rounded-md bg-light-surface-container-low border border-light-outline-variant px-gutter-lg flex flex-col transition-all duration-state-change ${
        enabled ? "py-gutter-lg gap-gutter-md" : "py-gutter-md opacity-75"
      }`}
    >
      <div className="flex items-center justify-between gap-gutter-sm">
        <div className="flex items-center gap-gutter-sm">
          <span className={`w-2.5 h-2.5 rounded-full ${agentDotClass(agent.id)}`} />
          <span className="font-headline text-headline-sm text-light-on-surface" dir="ltr">
            {agent.displayName}
          </span>
          <span className="font-mono text-mono-sm text-light-on-surface-variant" dir="ltr">
            {agent.transportLabel}
          </span>
          {agent.version && (
            <span
              className="px-gutter-sm py-0.5 rounded-sm bg-light-surface-container font-mono text-mono-sm text-light-on-surface-variant"
              dir="ltr"
            >
              {agent.version}
            </span>
          )}
        </div>
        <div className="flex items-center gap-gutter-md">
          <span className={`font-label text-label-md ${label.colorClass}`}>{label.text}</span>
          <div className="flex items-center gap-gutter-xs">
            <span className="font-label text-label-sm text-light-on-surface-variant">
              {enabled ? "Active" : "Disabled"}
            </span>
            <button
              type="button"
              role="switch"
              aria-checked={enabled}
              aria-label={`Toggle ${agent.displayName}`}
              disabled={saving}
              onClick={handleToggleEnabled}
              dir="ltr"
              className={`relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border transition-colors duration-state-change ease-state-change focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary disabled:opacity-50 ${
                enabled
                  ? "bg-light-primary border-light-primary"
                  : "bg-light-surface-dim border-light-outline-variant"
              }`}
            >
              <span
                className={`pointer-events-none inline-block h-3.5 w-3.5 transform rounded-full bg-light-on-primary shadow-sm transition-transform duration-state-change ease-state-change ${
                  enabled ? "translate-x-4" : "translate-x-0.5"
                }`}
              />
            </button>
          </div>
        </div>
      </div>

      {enabled && (
        <>
          {agent.statusMessage && (
        <p className="font-body text-body-sm text-light-on-surface-variant">
          {agent.statusMessage}
        </p>
      )}

      {agent.enabled && agent.status === "authentication_required" && (
        <div
          dir="ltr"
          className="rounded bg-light-surface-container-lowest border border-warning/30 px-gutter-sm py-1.5 flex items-center justify-between gap-gutter-sm"
        >
          <span className="font-mono text-mono-sm text-light-on-surface">
            {authLoginHint(agent.id)}
          </span>
          <span className="font-label text-label-sm text-warning shrink-0">Terminal</span>
        </div>
      )}

      <div className="flex flex-col gap-gutter-md">
        <label className="flex flex-col gap-1">
          <span className="font-label text-label-sm text-light-on-surface-variant">
            Executable Path (Optional)
          </span>
          <div className="flex items-center gap-gutter-xs">
            <input
              type="text"
              dir="ltr"
              value={customPath}
              onChange={(e) => setCustomPath(e.target.value)}
              placeholder={agent.executablePath ?? `/usr/local/bin/${agent.id}`}
              className="flex-1 rounded bg-light-surface-container-lowest border border-light-outline-variant px-gutter-sm py-1.5 font-mono text-mono-sm text-light-on-surface focus:border-light-primary focus:outline-none"
            />
            <button
              type="button"
              onClick={handleBrowse}
              className="px-gutter-sm py-1.5 rounded bg-light-surface-container-lowest border border-light-outline-variant font-label text-label-sm text-light-on-surface hover:bg-light-surface-container"
            >
              Browse
            </button>
          </div>
        </label>

        {/* Model Catalog Selector with Capability Summaries */}
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between gap-gutter-sm">
            <span className="font-label text-label-sm text-light-on-surface-variant">
              Active Model & Capabilities
            </span>
            <button
              type="button"
              disabled={loadingModels}
              onClick={() => void onRefreshModels()}
              className="inline-flex items-center gap-1 font-label text-label-sm text-light-primary hover:underline disabled:opacity-50"
            >
              <span className="material-symbols-outlined text-[14px]">sync</span>
              <span>Refresh Model List</span>
            </button>
          </div>

          <button
            type="button"
            onClick={() => setModelsOpen((v) => !v)}
            className="w-full rounded bg-light-surface-container-lowest border border-light-outline-variant px-gutter-md py-2 flex items-center justify-between gap-gutter-md text-left hover:border-light-primary/60 transition-colors"
          >
            <div className="flex flex-col gap-0.5 min-w-0">
              <div className="flex items-center gap-gutter-xs flex-wrap">
                {model.trim() ? (
                  <>
                    <span className="font-mono text-mono-sm text-light-on-surface font-medium" dir="ltr">
                      {activeOption?.displayName ?? model.trim()}
                    </span>
                    {activeOption && activeOption.displayName !== model.trim() && (
                      <span
                        className="px-1.5 py-0.5 rounded-sm bg-light-surface-container font-mono text-[11px] text-light-on-surface-variant"
                        dir="ltr"
                      >
                        {model.trim()}
                      </span>
                    )}
                  </>
                ) : (
                  <>
                    <span className="font-label text-label-md text-light-on-surface font-medium">
                      CLI Default
                    </span>
                    {activeOption && (
                      <span
                        className="px-1.5 py-0.5 rounded-sm bg-light-surface-container font-mono text-[11px] text-light-on-surface-variant"
                        dir="ltr"
                      >
                        {activeOption.id}
                      </span>
                    )}
                  </>
                )}
              </div>
              <span className="font-body text-body-sm text-light-on-surface-variant line-clamp-2">
                {activeOption?.bestFor ??
                  (model.trim()
                    ? "Custom model selected by user"
                    : "Uses the default model configured for this CLI")}
              </span>
            </div>
            <div className="flex items-center gap-1 shrink-0 text-light-primary">
              <span className="font-label text-label-sm">
                {modelsOpen
                  ? "Hide List"
                  : loadingModels && models.length === 0
                  ? "Loading..."
                  : models.length > 0
                  ? `Choose from ${models.length} models`
                  : "Select Model"}
              </span>
              <span className="material-symbols-outlined text-[18px]">
                {modelsOpen ? "expand_less" : "expand_more"}
              </span>
            </div>
          </button>

          {modelsOpen && (
            <div className="rounded bg-light-surface-container-lowest border border-light-outline-variant p-gutter-sm flex flex-col gap-1.5">
              <div className="max-h-60 overflow-y-auto flex flex-col gap-1 pr-0.5">
                <button
                  type="button"
                  onClick={() => void selectAndSaveModel("")}
                  className={`w-full rounded px-gutter-sm py-2 text-left border transition-colors flex items-start justify-between gap-gutter-sm ${
                    !model.trim()
                      ? "bg-light-primary/10 border-light-primary"
                      : "bg-light-surface-container-low/50 border-transparent hover:bg-light-surface-container"
                  }`}
                >
                  <div className="flex flex-col gap-0.5">
                    <span className="font-label text-label-md text-light-on-surface">
                      CLI Default (Auto)
                    </span>
                    <span className="font-body text-body-sm text-light-on-surface-variant">
                      Lets {agent.displayName} choose the default model configured on your account.
                    </span>
                  </div>
                  {!model.trim() && (
                    <span className="material-symbols-outlined text-[18px] text-light-primary shrink-0">
                      check_circle
                    </span>
                  )}
                </button>

                {models.map((opt) => {
                  const selected = model.trim() === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => void selectAndSaveModel(opt.id)}
                      className={`w-full rounded px-gutter-sm py-2 text-left border transition-colors flex items-start justify-between gap-gutter-sm ${
                        selected
                          ? "bg-light-primary/10 border-light-primary"
                          : "bg-light-surface-container-low/50 border-transparent hover:bg-light-surface-container"
                      }`}
                    >
                      <div className="flex flex-col gap-0.5 min-w-0">
                        <div className="flex items-center gap-gutter-xs flex-wrap" dir="ltr">
                          <span className="font-mono text-mono-sm text-light-on-surface font-medium">
                            {opt.displayName}
                          </span>
                          {opt.displayName !== opt.id && (
                            <span className="text-[11px] font-mono text-light-on-surface-variant">
                              ({opt.id})
                            </span>
                          )}
                          {opt.isDefault && (
                            <span className="px-1.5 py-0.5 rounded-sm bg-light-surface-container text-[10px] font-label text-light-primary">
                              CLI Recommended
                            </span>
                          )}
                        </div>
                        <span className="font-body text-body-sm text-light-on-surface-variant">
                          {opt.bestFor}
                        </span>
                      </div>
                      {selected && (
                        <span className="material-symbols-outlined text-[18px] text-light-primary shrink-0">
                          check_circle
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>

              <div className="pt-1.5 border-t border-light-outline-variant flex items-center gap-gutter-xs">
                <input
                  type="text"
                  dir="ltr"
                  value={model}
                  onChange={(e) => setModel(e.target.value)}
                  placeholder="Or enter a custom model ID..."
                  className="flex-1 rounded bg-light-surface-container-low border border-light-outline-variant px-gutter-sm py-1 font-mono text-mono-sm text-light-on-surface focus:border-light-primary focus:outline-none"
                />
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => void selectAndSaveModel(model)}
                  className="px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm hover:bg-light-primary-container disabled:opacity-50"
                >
                  Apply
                </button>
              </div>
            </div>
          )}
        </div>
      </div>

      <div className="flex items-center justify-between pt-gutter-xs border-t border-light-outline-variant">
        <span className="font-mono text-mono-sm text-light-on-surface-variant truncate max-w-sm" dir="ltr">
          {agent.executablePath ?? "Not detected"}
        </span>
        <button
          type="button"
          disabled={saving}
          onClick={async () => {
            setSaving(true);
            await onSave({
              agentId: agent.id,
              customExecutablePath: customPath.trim() || null,
              defaultModel: model.trim() || null,
              enabled,
            });
            setSaving(false);
          }}
          className="px-gutter-md py-1.5 rounded bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container disabled:opacity-50"
        >
          {saving ? "Saving..." : "Save & Check"}
        </button>
      </div>
        </>
      )}
    </div>
  );
}

function authLoginHint(id: AgentInfo["id"]): string {
  switch (id) {
    case "gemini":
      return "agy  # Antigravity CLI (or set GEMINI_API_KEY)";
    case "codex":
      return "codex login";
    case "claude":
      return "claude auth login";
    case "opencode":
      return "opencode auth login";
    case "grok":
      return "grok login";
    case "cursor":
      return "cursor-agent login";
  }
}
