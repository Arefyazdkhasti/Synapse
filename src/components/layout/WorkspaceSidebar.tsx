import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useAppStore } from "../../stores/useAppStore";

export function WorkspaceSidebar() {
  const workspaces = useAppStore((s) => s.workspaces);
  const activeWorkspaceId = useAppStore((s) => s.activeWorkspaceId);
  const agents = useAppStore((s) => s.agents);
  const conversations = useAppStore((s) => s.conversations);
  const activeConversationId = useAppStore((s) => s.activeConversationId);

  const selectWorkspace = useAppStore((s) => s.selectWorkspace);
  const addWorkspace = useAppStore((s) => s.addWorkspace);
  const selectConversation = useAppStore((s) => s.selectConversation);
  const createConversation = useAppStore((s) => s.createConversation);
  const renameConversation = useAppStore((s) => s.renameConversation);
  const deleteConversation = useAppStore((s) => s.deleteConversation);
  const setShowAgentSettings = useAppStore((s) => s.setShowAgentSettings);

  const [wsMenuOpen, setWsMenuOpen] = useState(false);
  const [editingConvId, setEditingConvId] = useState<string | null>(null);
  const [editingTitle, setEditingTitle] = useState("");

  const activeWorkspace = workspaces.find((w) => w.id === activeWorkspaceId) ?? null;
  const activeAgentCount = agents.filter(
    (a) => a.enabled && (a.status === "available" || a.status === "running")
  ).length;

  const handleAddWorkspace = async () => {
    setWsMenuOpen(false);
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
    <aside className="w-[236px] xl:w-[256px] shrink-0 min-w-0 bg-light-surface-container-low border-r border-light-outline-variant p-gutter-lg flex flex-col gap-gutter-xl overflow-y-auto">
      {/* Workspace Section */}
      <section className="flex flex-col gap-gutter-sm relative">
        <div className="flex items-center justify-between">
          <span className="font-label text-label-sm text-light-on-surface-variant">
            WORKSPACE
          </span>
          <span className="font-mono text-mono-sm text-light-on-surface-variant">
            {activeWorkspace?.projectTag ?? "Local"}
          </span>
        </div>

        <button
          type="button"
          onClick={() => setWsMenuOpen((o) => !o)}
          className="w-full text-left rounded bg-light-surface-container-lowest border border-light-outline-variant p-gutter-md flex items-center justify-between gap-gutter-sm hover:bg-light-surface-container transition-colors duration-state-change ease-state-change"
        >
          <div className="flex items-center gap-gutter-sm min-w-0">
            <span
              className="material-symbols-outlined text-[18px] text-light-primary shrink-0"
              aria-hidden="true"
            >
              deployed_code
            </span>
            <div className="flex flex-col min-w-0">
              <span className="font-headline text-headline-sm text-light-on-surface truncate">
                {activeWorkspace ? activeWorkspace.name : "Select Workspace"}
              </span>
              <span className="font-body text-body-sm text-light-on-surface-variant truncate">
                {activeWorkspace ? "Active local repository" : "Add a project directory"}
              </span>
            </div>
          </div>
          <span
            className="material-symbols-outlined text-[18px] text-light-on-surface-variant shrink-0"
            aria-hidden="true"
          >
            unfold_more
          </span>
        </button>

        {wsMenuOpen && (
          <div className="absolute top-full left-0 right-0 mt-gutter-xs z-20 rounded-md bg-light-surface-container-lowest border border-light-outline-variant shadow-md emerald-panel-shadow p-gutter-xs flex flex-col gap-gutter-xs">
            {workspaces.map((ws) => (
              <button
                key={ws.id}
                type="button"
                onClick={async () => {
                  setWsMenuOpen(false);
                  await selectWorkspace(ws.id);
                }}
                className={`w-full text-left px-gutter-sm py-gutter-sm rounded flex items-center justify-between gap-gutter-sm transition-colors duration-state-change ${
                  ws.id === activeWorkspaceId
                    ? "bg-light-surface-container font-semibold text-light-primary"
                    : "hover:bg-light-surface-container-low text-light-on-surface"
                }`}
              >
                <div className="flex flex-col min-w-0 text-left">
                  <span className="font-headline text-headline-sm truncate">{ws.name}</span>
                  <span className="font-mono text-mono-sm text-light-on-surface-variant truncate">
                    {ws.rootPath}
                  </span>
                </div>
                {ws.projectTag && (
                  <span className="font-mono text-mono-sm text-light-on-surface-variant shrink-0">
                    {ws.projectTag}
                  </span>
                )}
              </button>
            ))}
            <button
              type="button"
              onClick={handleAddWorkspace}
              className="w-full inline-flex items-center justify-center gap-gutter-xs px-gutter-sm py-gutter-sm rounded bg-light-surface-container-low hover:bg-light-surface-container text-light-primary font-label text-label-md transition-colors duration-state-change"
            >
              <span className="material-symbols-outlined text-[16px]">create_new_folder</span>
              <span>Add project folder...</span>
            </button>
          </div>
        )}
      </section>

      {/* Conversations Section */}
      <section className="flex flex-col gap-gutter-sm flex-1 min-h-0">
        <div className="flex items-center justify-between">
          <span className="font-label text-label-sm text-light-on-surface-variant">
            CONVERSATIONS
          </span>
          <span className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums">
            {conversations.length}
          </span>
        </div>

        <div className="flex flex-col gap-gutter-xs overflow-y-auto flex-1">
          {conversations.length === 0 ? (
            <div className="rounded bg-light-surface-container-low border border-dashed border-light-outline-variant p-gutter-md text-center">
              <p className="font-body text-body-sm text-light-on-surface-variant">
                No conversations created yet.
              </p>
            </div>
          ) : (
            conversations.map((conv) => {
              const isActive = conv.id === activeConversationId;
              const isEditing = editingConvId === conv.id;

              return (
                <div
                  key={conv.id}
                  onClick={() => {
                    if (!isEditing) selectConversation(conv.id);
                  }}
                  role="button"
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !isEditing) selectConversation(conv.id);
                  }}
                  className={`group rounded p-gutter-md flex flex-col gap-gutter-xs transition-colors duration-state-change ease-state-change cursor-pointer ${
                    isActive
                      ? "bg-light-surface-container-lowest border border-light-primary"
                      : "bg-light-surface-container-low border border-light-outline-variant hover:bg-light-surface-container"
                  }`}
                >
                  <header className="flex items-center justify-between gap-gutter-xs">
                    {isEditing ? (
                      <input
                        autoFocus
                        value={editingTitle}
                        onChange={(e) => setEditingTitle(e.target.value)}
                        onClick={(e) => e.stopPropagation()}
                        onKeyDown={async (e) => {
                          if (e.key === "Enter") {
                            await renameConversation(conv.id, editingTitle);
                            setEditingConvId(null);
                          } else if (e.key === "Escape") {
                            setEditingConvId(null);
                          }
                        }}
                        onBlur={async () => {
                          if (editingTitle.trim()) {
                            await renameConversation(conv.id, editingTitle);
                          }
                          setEditingConvId(null);
                        }}
                        className="w-full rounded-sm border border-light-primary bg-light-surface-container-lowest px-1.5 py-0.5 font-headline text-headline-sm text-light-on-surface focus:outline-none"
                      />
                    ) : (
                      <h3 className="font-headline text-headline-sm text-light-on-surface truncate">
                        {conv.title}
                      </h3>
                    )}

                    {!isEditing && (
                      <div
                        className="flex items-center gap-1 opacity-0 group-hover:opacity-100 transition-opacity shrink-0"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <button
                          type="button"
                          onClick={() => {
                            setEditingConvId(conv.id);
                            setEditingTitle(conv.title);
                          }}
                          className="p-0.5 rounded hover:bg-light-surface-container-high text-light-on-surface-variant"
                          title="Rename"
                        >
                          <span className="material-symbols-outlined text-[14px]">edit</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => deleteConversation(conv.id)}
                          className="p-0.5 rounded hover:bg-light-error-container text-light-on-surface-variant hover:text-light-error"
                          title="Delete conversation"
                        >
                          <span className="material-symbols-outlined text-[14px]">delete</span>
                        </button>
                      </div>
                    )}
                  </header>

                  <div className="flex items-center justify-between gap-gutter-xs">
                    <p className="font-body text-body-sm text-light-on-surface-variant truncate">
                      {conv.hasPendingApproval
                        ? "Awaiting delegation approval"
                        : isActive
                        ? "Shared session · Active"
                        : "Saved"}
                    </p>
                    <span
                      className={`font-label text-label-sm tabular-nums ${
                        isActive ? "text-light-primary" : "text-light-on-surface-variant"
                      }`}
                    >
                      {conv.activeAgentCount} {conv.activeAgentCount === 1 ? "Agent" : "Agents"}
                    </span>
                  </div>
                </div>
              );
            })
          )}
        </div>

        {/* Sidebar Footer: New Conversation + Settings */}
        <div className="pt-gutter-md flex flex-col gap-gutter-xs">
          <button
            type="button"
            onClick={() => createConversation()}
            className="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-light-surface-container-lowest text-light-on-surface border border-light-outline-variant font-label text-label-lg hover:bg-light-surface-container transition-colors duration-state-change ease-state-change focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
          >
            <span className="material-symbols-outlined text-[18px]" aria-hidden="true">
              add
            </span>
            <span>New Conversation</span>
          </button>

          <button
            type="button"
            onClick={() => setShowAgentSettings(true)}
            className="w-full inline-flex items-center justify-between px-gutter-md py-gutter-sm rounded bg-light-surface-container-low text-light-on-surface border border-light-outline-variant font-label text-label-md hover:bg-light-surface-container transition-colors duration-state-change ease-state-change focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
          >
            <span className="inline-flex items-center gap-gutter-sm">
              <span className="material-symbols-outlined text-[17px] text-light-on-surface-variant">
                settings
              </span>
              <span>Settings</span>
            </span>
            <span className="font-mono text-mono-sm text-light-on-surface-variant tabular-nums">
              {activeAgentCount} active {activeAgentCount === 1 ? "CLI" : "CLIs"}
            </span>
          </button>
        </div>
      </section>
    </aside>
  );
}
