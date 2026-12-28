use crate::domain::{
    ActorKind, AgentExecution, AgentProvider, AgentUsageStat, CanonicalEvent, ContextSnapshot,
    ConversationDetail, ConversationSummary, DelegationRequest, DelegationStatus, ExecutionScope,
    NativeSession, Workspace,
};
use chrono::Utc;
use serde_json::Value;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AgentConfigRow {
    pub agent_id: String,
    pub custom_executable_path: Option<String>,
    pub default_model: Option<String>,
    pub enabled: bool,
}

#[derive(Clone)]
pub struct Repository {
    pool: SqlitePool,
}

impl Repository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    // ── Startup Recovery ────────────────────────────────────────────────────

    /// Marks any executions or delegations left in `running` from a previous
    /// ungraceful termination as `failed` / `cancelled` so the UI never shows phantom active runs.
    pub async fn recover_stale_executions(&self) -> Result<(), sqlx::Error> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE agent_executions
             SET status = 'failed', ended_at = ?, error_message = COALESCE(error_message, 'Process interrupted by application restart')
             WHERE status = 'running'",
        )
        .bind(&now)
        .execute(&self.pool)
        .await?;

        sqlx::query(
            "UPDATE delegation_requests
             SET status = 'failed', updated_at = ?
             WHERE status = 'running'",
        )
        .bind(&now)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    // ── Workspaces ──────────────────────────────────────────────────────────

    pub async fn list_workspaces(&self) -> Result<Vec<Workspace>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT id, name, root_path, project_tag, created_at, updated_at
             FROM workspaces ORDER BY updated_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| Workspace {
                id: r.get("id"),
                name: r.get("name"),
                root_path: r.get("root_path"),
                project_tag: r.get("project_tag"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect())
    }

    pub async fn get_workspace(&self, id: &str) -> Result<Option<Workspace>, sqlx::Error> {
        let row = sqlx::query(
            "SELECT id, name, root_path, project_tag, created_at, updated_at
             FROM workspaces WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| Workspace {
            id: r.get("id"),
            name: r.get("name"),
            root_path: r.get("root_path"),
            project_tag: r.get("project_tag"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }))
    }

    pub async fn create_or_get_workspace(
        &self,
        name: &str,
        root_path: &str,
        project_tag: Option<&str>,
    ) -> Result<Workspace, sqlx::Error> {
        if let Some(existing) = sqlx::query(
            "SELECT id, name, root_path, project_tag, created_at, updated_at FROM workspaces WHERE root_path = ?",
        )
        .bind(root_path)
        .fetch_optional(&self.pool)
        .await?
        {
            return Ok(Workspace {
                id: existing.get("id"),
                name: existing.get("name"),
                root_path: existing.get("root_path"),
                project_tag: existing.get("project_tag"),
                created_at: existing.get("created_at"),
                updated_at: existing.get("updated_at"),
            });
        }

        let id = format!("ws_{}", Uuid::new_v4().simple());
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO workspaces (id, name, root_path, project_tag, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(name)
        .bind(root_path)
        .bind(project_tag)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        Ok(Workspace {
            id,
            name: name.to_string(),
            root_path: root_path.to_string(),
            project_tag: project_tag.map(|s| s.to_string()),
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub async fn delete_workspace(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM workspaces WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ── Agent Configs ───────────────────────────────────────────────────────

    pub async fn list_agent_configs(&self) -> Result<Vec<AgentConfigRow>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT agent_id, custom_executable_path, default_model, enabled
             FROM agent_configs",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| AgentConfigRow {
                agent_id: r.get("agent_id"),
                custom_executable_path: r.get("custom_executable_path"),
                default_model: r.get("default_model"),
                enabled: r.get::<i64, _>("enabled") != 0,
            })
            .collect())
    }

    pub async fn upsert_agent_config(
        &self,
        agent_id: &str,
        custom_executable_path: Option<&str>,
        default_model: Option<&str>,
        enabled: bool,
    ) -> Result<(), sqlx::Error> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO agent_configs (agent_id, custom_executable_path, default_model, enabled, updated_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(agent_id) DO UPDATE SET
               custom_executable_path = excluded.custom_executable_path,
               default_model = excluded.default_model,
               enabled = excluded.enabled,
               updated_at = excluded.updated_at",
        )
        .bind(agent_id)
        .bind(custom_executable_path)
        .bind(default_model)
        .bind(if enabled { 1 } else { 0 })
        .bind(&now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn update_agent_probe_cache(
        &self,
        agent_id: &str,
        status: &str,
        version: Option<&str>,
        auth_ok: Option<bool>,
        message: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO agent_configs (agent_id, enabled, last_probe_status, last_probe_version, last_probe_auth_ok, last_probe_message, updated_at)
             VALUES (?, 1, ?, ?, ?, ?, ?)
             ON CONFLICT(agent_id) DO UPDATE SET
               last_probe_status = excluded.last_probe_status,
               last_probe_version = excluded.last_probe_version,
               last_probe_auth_ok = excluded.last_probe_auth_ok,
               last_probe_message = excluded.last_probe_message,
               updated_at = excluded.updated_at",
        )
        .bind(agent_id)
        .bind(status)
        .bind(version)
        .bind(auth_ok.map(|b| if b { 1 } else { 0 }))
        .bind(message)
        .bind(&now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ── Conversations ───────────────────────────────────────────────────────

    pub async fn list_conversations(
        &self,
        workspace_id: Option<&str>,
    ) -> Result<Vec<ConversationSummary>, sqlx::Error> {
        let query_str = if workspace_id.is_some() {
            "SELECT c.id, c.workspace_id, c.title, c.approval_policy, c.created_at, c.updated_at,
                    (SELECT COUNT(DISTINCT agent_id) FROM native_sessions ns WHERE ns.conversation_id = c.id) AS active_agent_count,
                    EXISTS(SELECT 1 FROM delegation_requests dr WHERE dr.conversation_id = c.id AND dr.status = 'pending') AS has_pending_approval
             FROM conversations c
             WHERE c.workspace_id = ?
             ORDER BY c.updated_at DESC"
        } else {
            "SELECT c.id, c.workspace_id, c.title, c.approval_policy, c.created_at, c.updated_at,
                    (SELECT COUNT(DISTINCT agent_id) FROM native_sessions ns WHERE ns.conversation_id = c.id) AS active_agent_count,
                    EXISTS(SELECT 1 FROM delegation_requests dr WHERE dr.conversation_id = c.id AND dr.status = 'pending') AS has_pending_approval
             FROM conversations c
             ORDER BY c.updated_at DESC"
        };

        let mut q = sqlx::query(query_str);
        if let Some(ws_id) = workspace_id {
            q = q.bind(ws_id);
        }

        let rows = q.fetch_all(&self.pool).await?;
        Ok(rows
            .into_iter()
            .map(|r| ConversationSummary {
                id: r.get("id"),
                workspace_id: r.get("workspace_id"),
                title: r.get("title"),
                approval_policy: r.get("approval_policy"),
                active_agent_count: r.get("active_agent_count"),
                has_pending_approval: r.get::<i64, _>("has_pending_approval") != 0,
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect())
    }

    pub async fn get_conversation_summary(
        &self,
        conversation_id: &str,
    ) -> Result<Option<ConversationSummary>, sqlx::Error> {
        let row = sqlx::query(
            "SELECT c.id, c.workspace_id, c.title, c.approval_policy, c.created_at, c.updated_at,
                    (SELECT COUNT(DISTINCT agent_id) FROM native_sessions ns WHERE ns.conversation_id = c.id) AS active_agent_count,
                    EXISTS(SELECT 1 FROM delegation_requests dr WHERE dr.conversation_id = c.id AND dr.status = 'pending') AS has_pending_approval
             FROM conversations c
             WHERE c.id = ?",
        )
        .bind(conversation_id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| ConversationSummary {
            id: r.get("id"),
            workspace_id: r.get("workspace_id"),
            title: r.get("title"),
            approval_policy: r.get("approval_policy"),
            active_agent_count: r.get("active_agent_count"),
            has_pending_approval: r.get::<i64, _>("has_pending_approval") != 0,
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }))
    }

    pub async fn create_conversation(
        &self,
        workspace_id: Option<&str>,
        title: &str,
    ) -> Result<ConversationSummary, sqlx::Error> {
        let id = format!("conv_{}", Uuid::new_v4().simple());
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO conversations (id, workspace_id, title, approval_policy, created_at, updated_at)
             VALUES (?, ?, ?, 'manual', ?, ?)",
        )
        .bind(&id)
        .bind(workspace_id)
        .bind(title)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        Ok(ConversationSummary {
            id,
            workspace_id: workspace_id.map(|s| s.to_string()),
            title: title.to_string(),
            approval_policy: "manual".to_string(),
            active_agent_count: 0,
            has_pending_approval: false,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub async fn rename_conversation(&self, id: &str, title: &str) -> Result<(), sqlx::Error> {
        let now = Utc::now().to_rfc3339();
        sqlx::query("UPDATE conversations SET title = ?, updated_at = ? WHERE id = ?")
            .bind(title)
            .bind(&now)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_conversation(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM conversations WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ── Canonical Events ────────────────────────────────────────────────────

    pub async fn append_event(
        &self,
        conversation_id: &str,
        event_type: &str,
        actor_kind: ActorKind,
        actor_id: &str,
        execution_id: Option<&str>,
        payload: Value,
    ) -> Result<CanonicalEvent, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let next_seq_row = sqlx::query(
            "SELECT COALESCE(MAX(seq), 0) + 1 AS next_seq FROM conversation_events WHERE conversation_id = ?",
        )
        .bind(conversation_id)
        .fetch_one(&mut *tx)
        .await?;
        let seq: i64 = next_seq_row.get("next_seq");

        let id = format!("evt_{}", Uuid::new_v4().simple());
        let now = Utc::now().to_rfc3339();
        let actor_kind_str = match actor_kind {
            ActorKind::User => "user",
            ActorKind::Agent => "agent",
            ActorKind::System => "system",
        };
        let payload_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());

        sqlx::query(
            "INSERT INTO conversation_events (id, conversation_id, seq, event_type, actor_kind, actor_id, execution_id, payload_json, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(conversation_id)
        .bind(seq)
        .bind(event_type)
        .bind(actor_kind_str)
        .bind(actor_id)
        .bind(execution_id)
        .bind(&payload_json)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        sqlx::query("UPDATE conversations SET updated_at = ? WHERE id = ?")
            .bind(&now)
            .bind(conversation_id)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;

        Ok(CanonicalEvent {
            id,
            conversation_id: conversation_id.to_string(),
            seq,
            event_type: event_type.to_string(),
            actor_kind,
            actor_id: actor_id.to_string(),
            execution_id: execution_id.map(|s| s.to_string()),
            payload,
            created_at: now,
        })
    }

    pub async fn list_events(&self, conversation_id: &str) -> Result<Vec<CanonicalEvent>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT id, conversation_id, seq, event_type, actor_kind, actor_id, execution_id, payload_json, created_at
             FROM conversation_events WHERE conversation_id = ? ORDER BY seq ASC",
        )
        .bind(conversation_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| {
                let kind_str: String = r.get("actor_kind");
                let actor_kind = match kind_str.as_str() {
                    "user" => ActorKind::User,
                    "agent" => ActorKind::Agent,
                    _ => ActorKind::System,
                };
                let payload_raw: String = r.get("payload_json");
                let payload = serde_json::from_str(&payload_raw).unwrap_or(Value::Null);
                CanonicalEvent {
                    id: r.get("id"),
                    conversation_id: r.get("conversation_id"),
                    seq: r.get("seq"),
                    event_type: r.get("event_type"),
                    actor_kind,
                    actor_id: r.get("actor_id"),
                    execution_id: r.get("execution_id"),
                    payload,
                    created_at: r.get("created_at"),
                }
            })
            .collect())
    }

    // ── Native Sessions ─────────────────────────────────────────────────────

    pub async fn get_native_session(
        &self,
        conversation_id: &str,
        agent_id: AgentProvider,
    ) -> Result<Option<NativeSession>, sqlx::Error> {
        let row = sqlx::query(
            "SELECT id, conversation_id, agent_id, native_session_id, last_used_at
             FROM native_sessions WHERE conversation_id = ? AND agent_id = ?",
        )
        .bind(conversation_id)
        .bind(agent_id.as_str())
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.and_then(|r| {
            let aid_str: String = r.get("agent_id");
            AgentProvider::from_str(&aid_str).map(|agent| NativeSession {
                id: r.get("id"),
                conversation_id: r.get("conversation_id"),
                agent_id: agent,
                native_session_id: r.get("native_session_id"),
                last_used_at: r.get("last_used_at"),
            })
        }))
    }

    pub async fn upsert_native_session(
        &self,
        conversation_id: &str,
        agent_id: AgentProvider,
        native_session_id: &str,
    ) -> Result<NativeSession, sqlx::Error> {
        let id = format!("ns_{}", Uuid::new_v4().simple());
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO native_sessions (id, conversation_id, agent_id, native_session_id, last_used_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(conversation_id, agent_id) DO UPDATE SET
               native_session_id = excluded.native_session_id,
               last_used_at = excluded.last_used_at",
        )
        .bind(&id)
        .bind(conversation_id)
        .bind(agent_id.as_str())
        .bind(native_session_id)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        Ok(NativeSession {
            id,
            conversation_id: conversation_id.to_string(),
            agent_id,
            native_session_id: native_session_id.to_string(),
            last_used_at: now,
        })
    }

    pub async fn list_native_sessions(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<NativeSession>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT id, conversation_id, agent_id, native_session_id, last_used_at
             FROM native_sessions WHERE conversation_id = ? ORDER BY last_used_at DESC",
        )
        .bind(conversation_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|r| {
                let aid_str: String = r.get("agent_id");
                AgentProvider::from_str(&aid_str).map(|agent| NativeSession {
                    id: r.get("id"),
                    conversation_id: r.get("conversation_id"),
                    agent_id: agent,
                    native_session_id: r.get("native_session_id"),
                    last_used_at: r.get("last_used_at"),
                })
            })
            .collect())
    }

    // ── Context Snapshots ───────────────────────────────────────────────────

    pub async fn create_context_snapshot(
        &self,
        conversation_id: &str,
        target_agent: AgentProvider,
        summary_items: &[String],
        compiled_prompt: &str,
        selected_files: &[String],
    ) -> Result<ContextSnapshot, sqlx::Error> {
        let id = format!("ctx_{}", &Uuid::new_v4().simple().to_string()[..6]);
        let now = Utc::now().to_rfc3339();
        let byte_size = compiled_prompt.len() as i64;
        let summary_json = serde_json::to_string(summary_items).unwrap_or_else(|_| "[]".to_string());
        let files_json = serde_json::to_string(selected_files).unwrap_or_else(|_| "[]".to_string());

        sqlx::query(
            "INSERT INTO context_snapshots (id, conversation_id, target_agent, byte_size, summary_items_json, compiled_prompt, selected_files_json, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(conversation_id)
        .bind(target_agent.as_str())
        .bind(byte_size)
        .bind(&summary_json)
        .bind(compiled_prompt)
        .bind(&files_json)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        Ok(ContextSnapshot {
            id,
            conversation_id: conversation_id.to_string(),
            target_agent,
            byte_size,
            summary_items: summary_items.to_vec(),
            compiled_prompt: compiled_prompt.to_string(),
            selected_files: selected_files.to_vec(),
            created_at: now,
        })
    }

    pub async fn list_snapshots(&self, conversation_id: &str) -> Result<Vec<ContextSnapshot>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT id, conversation_id, target_agent, byte_size, summary_items_json, compiled_prompt, selected_files_json, created_at
             FROM context_snapshots WHERE conversation_id = ? ORDER BY created_at DESC LIMIT 30",
        )
        .bind(conversation_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|r| {
                let target_str: String = r.get("target_agent");
                AgentProvider::from_str(&target_str).map(|target_agent| {
                    let summary_raw: String = r.get("summary_items_json");
                    let files_raw: String = r.get("selected_files_json");
                    ContextSnapshot {
                        id: r.get("id"),
                        conversation_id: r.get("conversation_id"),
                        target_agent,
                        byte_size: r.get("byte_size"),
                        summary_items: serde_json::from_str(&summary_raw).unwrap_or_default(),
                        compiled_prompt: r.get("compiled_prompt"),
                        selected_files: serde_json::from_str(&files_raw).unwrap_or_default(),
                        created_at: r.get("created_at"),
                    }
                })
            })
            .collect())
    }

    // ── Agent Executions ────────────────────────────────────────────────────

    pub async fn create_execution(
        &self,
        execution_id: &str,
        conversation_id: &str,
        agent_id: AgentProvider,
        delegation_id: Option<&str>,
        context_snapshot_id: Option<&str>,
        native_session_id: Option<&str>,
    ) -> Result<AgentExecution, sqlx::Error> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO agent_executions (id, conversation_id, agent_id, delegation_id, context_snapshot_id, native_session_id, status, started_at)
             VALUES (?, ?, ?, ?, ?, ?, 'running', ?)",
        )
        .bind(execution_id)
        .bind(conversation_id)
        .bind(agent_id.as_str())
        .bind(delegation_id)
        .bind(context_snapshot_id)
        .bind(native_session_id)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        Ok(AgentExecution {
            id: execution_id.to_string(),
            conversation_id: conversation_id.to_string(),
            agent_id,
            delegation_id: delegation_id.map(|s| s.to_string()),
            context_snapshot_id: context_snapshot_id.map(|s| s.to_string()),
            native_session_id: native_session_id.map(|s| s.to_string()),
            status: "running".to_string(),
            started_at: now,
            ended_at: None,
            error_message: None,
        })
    }

    pub async fn finish_execution(
        &self,
        execution_id: &str,
        status: &str,
        native_session_id: Option<&str>,
        error_message: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE agent_executions
             SET status = ?, ended_at = ?, native_session_id = COALESCE(?, native_session_id), error_message = ?
             WHERE id = ?",
        )
        .bind(status)
        .bind(&now)
        .bind(native_session_id)
        .bind(error_message)
        .bind(execution_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_active_executions(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<AgentExecution>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT id, conversation_id, agent_id, delegation_id, context_snapshot_id, native_session_id, status, started_at, ended_at, error_message
             FROM agent_executions WHERE conversation_id = ? AND status = 'running' ORDER BY started_at ASC",
        )
        .bind(conversation_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|r| {
                let aid_str: String = r.get("agent_id");
                AgentProvider::from_str(&aid_str).map(|agent_id| AgentExecution {
                    id: r.get("id"),
                    conversation_id: r.get("conversation_id"),
                    agent_id,
                    delegation_id: r.get("delegation_id"),
                    context_snapshot_id: r.get("context_snapshot_id"),
                    native_session_id: r.get("native_session_id"),
                    status: r.get("status"),
                    started_at: r.get("started_at"),
                    ended_at: r.get("ended_at"),
                    error_message: r.get("error_message"),
                })
            })
            .collect())
    }

    // ── Delegations ─────────────────────────────────────────────────────────

    pub async fn create_delegation(
        &self,
        conversation_id: &str,
        source_execution_id: &str,
        source_agent: AgentProvider,
        target_agent: AgentProvider,
        task_description: &str,
        reason: &str,
        context_snapshot_id: Option<&str>,
        permission_scope: ExecutionScope,
    ) -> Result<DelegationRequest, sqlx::Error> {
        let id = format!("del_{}", Uuid::new_v4().simple());
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO delegation_requests
             (id, conversation_id, source_execution_id, source_agent, target_agent, task_description, reason, context_snapshot_id, permission_scope, status, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?)",
        )
        .bind(&id)
        .bind(conversation_id)
        .bind(source_execution_id)
        .bind(source_agent.as_str())
        .bind(target_agent.as_str())
        .bind(task_description)
        .bind(reason)
        .bind(context_snapshot_id)
        .bind(permission_scope.as_str())
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        Ok(DelegationRequest {
            id,
            conversation_id: conversation_id.to_string(),
            source_execution_id: source_execution_id.to_string(),
            source_agent,
            target_agent,
            task_description: task_description.to_string(),
            reason: reason.to_string(),
            context_snapshot_id: context_snapshot_id.map(|s| s.to_string()),
            permission_scope,
            status: DelegationStatus::Pending,
            result_summary: None,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub async fn get_delegation(&self, id: &str) -> Result<Option<DelegationRequest>, sqlx::Error> {
        let row = sqlx::query(
            "SELECT id, conversation_id, source_execution_id, source_agent, target_agent, task_description, reason, context_snapshot_id, permission_scope, status, result_summary, created_at, updated_at
             FROM delegation_requests WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.and_then(Self::map_delegation_row))
    }

    pub async fn update_delegation_status(
        &self,
        id: &str,
        status: DelegationStatus,
        result_summary: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE delegation_requests
             SET status = ?, result_summary = COALESCE(?, result_summary), updated_at = ?
             WHERE id = ?",
        )
        .bind(status.as_str())
        .bind(result_summary)
        .bind(&now)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_delegations(&self, conversation_id: &str) -> Result<Vec<DelegationRequest>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT id, conversation_id, source_execution_id, source_agent, target_agent, task_description, reason, context_snapshot_id, permission_scope, status, result_summary, created_at, updated_at
             FROM delegation_requests WHERE conversation_id = ? ORDER BY created_at ASC",
        )
        .bind(conversation_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().filter_map(Self::map_delegation_row).collect())
    }

    pub async fn list_all_pending_delegations(&self) -> Result<Vec<DelegationRequest>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT id, conversation_id, source_execution_id, source_agent, target_agent, task_description, reason, context_snapshot_id, permission_scope, status, result_summary, created_at, updated_at
             FROM delegation_requests WHERE status = 'pending' ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().filter_map(Self::map_delegation_row).collect())
    }

    fn map_delegation_row(r: sqlx::sqlite::SqliteRow) -> Option<DelegationRequest> {
        let src_str: String = r.get("source_agent");
        let tgt_str: String = r.get("target_agent");
        let scope_str: String = r.get("permission_scope");
        let status_str: String = r.get("status");

        Some(DelegationRequest {
            id: r.get("id"),
            conversation_id: r.get("conversation_id"),
            source_execution_id: r.get("source_execution_id"),
            source_agent: AgentProvider::from_str(&src_str)?,
            target_agent: AgentProvider::from_str(&tgt_str)?,
            task_description: r.get("task_description"),
            reason: r.get("reason"),
            context_snapshot_id: r.get("context_snapshot_id"),
            permission_scope: ExecutionScope::from_str(&scope_str),
            status: DelegationStatus::from_str(&status_str),
            result_summary: r.get("result_summary"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        })
    }

    // ── Agent Usage ─────────────────────────────────────────────────────────

    pub async fn record_agent_usage(
        &self,
        conversation_id: &str,
        agent_id: AgentProvider,
        input_tokens: i64,
        output_tokens: i64,
        total_tokens: i64,
        context_window: Option<i64>,
        quota_used_percent: Option<f64>,
    ) -> Result<(), sqlx::Error> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO agent_usage (conversation_id, agent_id, input_tokens, output_tokens, total_tokens, last_turn_tokens, context_window, quota_used_percent, turns_count, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?)
             ON CONFLICT(conversation_id, agent_id) DO UPDATE SET
               input_tokens = agent_usage.input_tokens + excluded.input_tokens,
               output_tokens = agent_usage.output_tokens + excluded.output_tokens,
               total_tokens = agent_usage.total_tokens + excluded.total_tokens,
               last_turn_tokens = CASE WHEN excluded.total_tokens > 0 THEN excluded.total_tokens ELSE agent_usage.last_turn_tokens END,
               context_window = COALESCE(excluded.context_window, agent_usage.context_window),
               quota_used_percent = COALESCE(excluded.quota_used_percent, agent_usage.quota_used_percent),
               turns_count = agent_usage.turns_count + 1,
               updated_at = excluded.updated_at",
        )
        .bind(conversation_id)
        .bind(agent_id.as_str())
        .bind(input_tokens)
        .bind(output_tokens)
        .bind(total_tokens)
        .bind(total_tokens)
        .bind(context_window)
        .bind(quota_used_percent)
        .bind(&now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_agent_usage(&self, conversation_id: &str) -> Result<Vec<AgentUsageStat>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT conversation_id, agent_id, input_tokens, output_tokens, total_tokens, last_turn_tokens, context_window, quota_used_percent, turns_count, updated_at
             FROM agent_usage WHERE conversation_id = ? ORDER BY total_tokens DESC",
        )
        .bind(conversation_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|r| {
                let aid_str: String = r.get("agent_id");
                AgentProvider::from_str(&aid_str).map(|agent_id| AgentUsageStat {
                    conversation_id: r.get("conversation_id"),
                    agent_id,
                    input_tokens: r.get("input_tokens"),
                    output_tokens: r.get("output_tokens"),
                    total_tokens: r.get("total_tokens"),
                    last_turn_tokens: r.get("last_turn_tokens"),
                    context_window: r.get("context_window"),
                    quota_used_percent: r.get("quota_used_percent"),
                    turns_count: r.get("turns_count"),
                    updated_at: r.get("updated_at"),
                })
            })
            .collect())
    }

    // ── Full Conversation Detail ────────────────────────────────────────────

    pub async fn get_conversation_detail(
        &self,
        conversation_id: &str,
    ) -> Result<Option<ConversationDetail>, sqlx::Error> {
        let Some(conversation) = self.get_conversation_summary(conversation_id).await? else {
            return Ok(None);
        };
        let events = self.list_events(conversation_id).await?;
        let delegations = self.list_delegations(conversation_id).await?;
        let snapshots = self.list_snapshots(conversation_id).await?;
        let native_sessions = self.list_native_sessions(conversation_id).await?;
        let active_executions = self.list_active_executions(conversation_id).await?;
        let usage_stats = self.list_agent_usage(conversation_id).await?;

        Ok(Some(ConversationDetail {
            conversation,
            events,
            delegations,
            snapshots,
            native_sessions,
            active_executions,
            usage_stats,
        }))
    }
}
