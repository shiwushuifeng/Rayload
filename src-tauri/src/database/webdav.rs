//! SQLite persistence for WebDAV target metadata and task upload bindings.
//! Passwords are never persisted here; they live exclusively in the OS secret vault.

use super::Database;
use crate::error::AppError;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WebDavTargetRecord {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub remote_dir: String,
    pub username: String,
    pub verify_tls: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TaskWebDavUpload {
    pub gid: String,
    pub target_id: String,
    pub target_name: String,
    pub remote_dir: String,
    pub remote_filename: Option<String>,
    pub staging_path: String,
    pub local_size: u64,
    pub uploaded_bytes: u64,
    pub state: String,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub updated_at: String,
}

impl Database {
    pub async fn list_webdav_targets(&self) -> Result<Vec<WebDavTargetRecord>, AppError> {
        let conn = self.connection().await?;
        let mut stmt = conn.prepare(
            "SELECT id, name, base_url, remote_dir, username, verify_tls, created_at, updated_at
             FROM webdav_targets
             ORDER BY created_at ASC, name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(WebDavTargetRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                base_url: row.get(2)?,
                remote_dir: row.get(3)?,
                username: row.get(4)?,
                verify_tls: row.get::<_, i64>(5)? != 0,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        })?;
        let mut targets = Vec::new();
        for row in rows {
            targets.push(row?);
        }
        Ok(targets)
    }

    pub async fn get_webdav_target(&self, id: &str) -> Result<Option<WebDavTargetRecord>, AppError> {
        let conn = self.connection().await?;
        Ok(conn
            .query_row(
                "SELECT id, name, base_url, remote_dir, username, verify_tls, created_at, updated_at
                 FROM webdav_targets WHERE id = ?1",
                params![id],
                |row| {
                    Ok(WebDavTargetRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        base_url: row.get(2)?,
                        remote_dir: row.get(3)?,
                        username: row.get(4)?,
                        verify_tls: row.get::<_, i64>(5)? != 0,
                        created_at: row.get(6)?,
                        updated_at: row.get(7)?,
                    })
                },
            )
            .optional()?)
    }

    pub async fn upsert_webdav_target(&self, target: &WebDavTargetRecord) -> Result<(), AppError> {
        let conn = self.connection().await?;
        conn.execute(
            "INSERT INTO webdav_targets (id, name, base_url, remote_dir, username, verify_tls, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               base_url = excluded.base_url,
               remote_dir = excluded.remote_dir,
               username = excluded.username,
               verify_tls = excluded.verify_tls,
               updated_at = excluded.updated_at",
            params![
                target.id,
                target.name,
                target.base_url,
                target.remote_dir,
                target.username,
                i64::from(target.verify_tls),
                target.created_at,
                target.updated_at,
            ],
        )?;
        Ok(())
    }

    pub async fn delete_webdav_target(&self, id: &str) -> Result<bool, AppError> {
        let conn = self.connection().await?;
        let affected = conn.execute("DELETE FROM webdav_targets WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    pub async fn upsert_task_webdav_upload(
        &self,
        upload: &TaskWebDavUpload,
    ) -> Result<(), AppError> {
        let conn = self.connection().await?;
        conn.execute(
            "INSERT INTO task_webdav_uploads (
               gid, target_id, target_name, remote_dir, remote_filename,
               staging_path, local_size, uploaded_bytes, state,
               error_code, error_message, updated_at
             )
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(gid) DO UPDATE SET
               target_id = excluded.target_id,
               target_name = excluded.target_name,
               remote_dir = excluded.remote_dir,
               remote_filename = excluded.remote_filename,
               staging_path = excluded.staging_path,
               local_size = excluded.local_size,
               uploaded_bytes = excluded.uploaded_bytes,
               state = excluded.state,
               error_code = excluded.error_code,
               error_message = excluded.error_message,
               updated_at = excluded.updated_at",
            params![
                upload.gid,
                upload.target_id,
                upload.target_name,
                upload.remote_dir,
                upload.remote_filename,
                upload.staging_path,
                upload.local_size as i64,
                upload.uploaded_bytes as i64,
                upload.state,
                upload.error_code,
                upload.error_message,
                upload.updated_at,
            ],
        )?;
        Ok(())
    }

    pub async fn get_task_webdav_upload(
        &self,
        gid: &str,
    ) -> Result<Option<TaskWebDavUpload>, AppError> {
        let conn = self.connection().await?;
        Ok(conn
            .query_row(
                "SELECT gid, target_id, target_name, remote_dir, remote_filename,
                        staging_path, local_size, uploaded_bytes, state,
                        error_code, error_message, updated_at
                 FROM task_webdav_uploads WHERE gid = ?1",
                params![gid],
                |row| {
                    Ok(TaskWebDavUpload {
                        gid: row.get(0)?,
                        target_id: row.get(1)?,
                        target_name: row.get(2)?,
                        remote_dir: row.get(3)?,
                        remote_filename: row.get(4)?,
                        staging_path: row.get(5)?,
                        local_size: row.get::<_, i64>(6)?.max(0) as u64,
                        uploaded_bytes: row.get::<_, i64>(7)?.max(0) as u64,
                        state: row.get(8)?,
                        error_code: row.get(9)?,
                        error_message: row.get(10)?,
                        updated_at: row.get(11)?,
                    })
                },
            )
            .optional()?)
    }

    pub async fn list_task_webdav_uploads(&self) -> Result<Vec<TaskWebDavUpload>, AppError> {
        let conn = self.connection().await?;
        let mut stmt = conn.prepare(
            "SELECT gid, target_id, target_name, remote_dir, remote_filename,
                    staging_path, local_size, uploaded_bytes, state,
                    error_code, error_message, updated_at
             FROM task_webdav_uploads
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TaskWebDavUpload {
                gid: row.get(0)?,
                target_id: row.get(1)?,
                target_name: row.get(2)?,
                remote_dir: row.get(3)?,
                remote_filename: row.get(4)?,
                staging_path: row.get(5)?,
                local_size: row.get::<_, i64>(6)?.max(0) as u64,
                uploaded_bytes: row.get::<_, i64>(7)?.max(0) as u64,
                state: row.get(8)?,
                error_code: row.get(9)?,
                error_message: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })?;
        let mut uploads = Vec::new();
        for row in rows {
            uploads.push(row?);
        }
        Ok(uploads)
    }

    pub async fn delete_task_webdav_upload(&self, gid: &str) -> Result<bool, AppError> {
        let conn = self.connection().await?;
        let affected = conn.execute(
            "DELETE FROM task_webdav_uploads WHERE gid = ?1",
            params![gid],
        )?;
        Ok(affected > 0)
    }

    /// Transitions in-flight uploads left behind by a previous process crash/restart
    /// into retryable `failed` state without discarding their staging files.
    pub async fn recover_interrupted_webdav_uploads(&self) -> Result<usize, AppError> {
        let conn = self.connection().await?;
        let now = chrono::Utc::now().to_rfc3339();
        let affected = conn.execute(
            "UPDATE task_webdav_uploads
             SET state = 'failed',
                 error_code = 'interrupted',
                 error_message = 'Upload was interrupted when the app closed; retry to resume.',
                 updated_at = ?1
             WHERE state IN ('uploading', 'verifying')",
            params![now],
        )?;
        Ok(affected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn webdav_target_and_upload_crud_and_recovery() {
        let db = Database::open_in_memory().expect("in-memory db");
        let now = chrono::Utc::now().to_rfc3339();
        let target = WebDavTargetRecord {
            id: "t-1".into(),
            name: "Home NAS".into(),
            base_url: "https://nas.local:5006/dav".into(),
            remote_dir: "/downloads".into(),
            username: "alice".into(),
            verify_tls: true,
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        db.upsert_webdav_target(&target).await.expect("upsert");
        assert_eq!(db.list_webdav_targets().await.expect("list").len(), 1);

        let upload = TaskWebDavUpload {
            gid: "gid-1".into(),
            target_id: "t-1".into(),
            target_name: "Home NAS".into(),
            remote_dir: "/downloads".into(),
            remote_filename: None,
            staging_path: "/tmp/staging/gid-1".into(),
            local_size: 1024,
            uploaded_bytes: 512,
            state: "uploading".into(),
            error_code: None,
            error_message: None,
            updated_at: now,
        };
        db.upsert_task_webdav_upload(&upload)
            .await
            .expect("upsert upload");

        let recovered = db
            .recover_interrupted_webdav_uploads()
            .await
            .expect("recover");
        assert_eq!(recovered, 1);

        let after = db
            .get_task_webdav_upload("gid-1")
            .await
            .expect("get")
            .expect("present");
        assert_eq!(after.state, "failed");
        assert_eq!(after.error_code.as_deref(), Some("interrupted"));

        assert!(db.delete_task_webdav_upload("gid-1").await.expect("delete"));
        assert!(db.delete_webdav_target("t-1").await.expect("delete target"));
    }
}
