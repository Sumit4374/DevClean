use super::CleanupOperation;
use crate::storage::Store;
use rusqlite::Connection;
#[cfg(test)]
use rusqlite::params;
use serde::de::DeserializeOwned;

type Result<T> = std::result::Result<T, String>;

fn read_rows<T: DeserializeOwned>(db: &Connection, sql: &str, id: &str) -> Result<Vec<T>> {
    let mut stmt = db.prepare(sql).map_err(|e| e.to_string())?;
    stmt.query_map([id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .map(|row| {
            serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect()
}

fn load(db: &Connection, id: &str) -> Result<CleanupOperation> {
    let data: String = db
        .query_row(
            "SELECT data FROM cleanup_operations WHERE id=?",
            [id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let mut op: CleanupOperation = serde_json::from_str(&data).map_err(|e| e.to_string())?;
    op.items = read_rows(
        db,
        "SELECT data FROM cleanup_items WHERE operation_id=? ORDER BY ordinal",
        id,
    )?;
    op.restores = read_rows(
        db,
        "SELECT data FROM restore_operations WHERE operation_id=? ORDER BY created_at,id",
        id,
    )?;
    if op.id != id
        || !op
            .items
            .iter()
            .map(|item| item.candidate_id)
            .eq(op.candidate_ids.iter().copied())
    {
        return Err("Incomplete operation history. Manual review required.".into());
    }
    Ok(op)
}

impl Store {
    /// Read one consistent snapshot. The desktop has no journal write commands.
    pub fn cleanup_history(&self) -> Result<Vec<CleanupOperation>> {
        let tx = self.0.unchecked_transaction().map_err(|e| e.to_string())?;
        let ids = {
            let mut stmt = tx
                .prepare(
                    "SELECT id FROM cleanup_operations ORDER BY created_at DESC,id DESC LIMIT 50",
                )
                .map_err(|e| e.to_string())?;
            stmt.query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| e.to_string())?
        };
        let history = ids
            .iter()
            .map(|id| load(&tx, id))
            .collect::<Result<Vec<_>>>()?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(history)
    }
}

#[cfg(test)]
impl Store {
    pub(super) fn operation(&self, id: &str) -> Result<CleanupOperation> {
        let tx = self.0.unchecked_transaction().map_err(|e| e.to_string())?;
        let op = load(&tx, id)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(op)
    }

    pub(super) fn record(&mut self, op: &CleanupOperation) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let mut header = op.clone();
        header.items.clear();
        header.restores.clear();
        let data = serde_json::to_string(&header).map_err(|e| e.to_string())?;
        let status = serde_json::to_string(&op.status).map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO cleanup_operations VALUES (?1,?2,?3,?4)
            ON CONFLICT(id) DO UPDATE SET status=excluded.status,data=excluded.data",
            params![op.id, op.created_at as i64, status, data],
        )
        .map_err(|e| e.to_string())?;
        for (ordinal, item) in op.items.iter().enumerate() {
            let data = serde_json::to_string(item).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO cleanup_items VALUES (?1,?2,?3,?4)
                ON CONFLICT(operation_id,candidate_id) DO UPDATE SET data=excluded.data
                WHERE data<>excluded.data",
                params![op.id, item.candidate_id as i64, ordinal as i64, data],
            )
            .map_err(|e| e.to_string())?;
        }
        for restore in &op.restores {
            let data = serde_json::to_string(restore).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO restore_operations VALUES (?1,?2,?3,?4,?5)
                ON CONFLICT(id) DO UPDATE SET data=excluded.data WHERE data<>excluded.data",
                params![
                    restore.id,
                    op.id,
                    restore.candidate_id as i64,
                    restore.created_at as i64,
                    data
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    pub(super) fn reconcile(&mut self, scope: &super::recovery::Scope) -> Result<()> {
        use super::{
            CleanupOperationStatus as Status, ItemExecutionStatus as Item, OperationFailure,
        };
        // A committed intent may have crossed the rename boundary. Never replay it.
        let ids = {
            let mut stmt = self.0.prepare("SELECT id FROM cleanup_operations WHERE json_extract(data,'$.completedAt') IS NULL
                OR EXISTS(SELECT 1 FROM restore_operations WHERE operation_id=cleanup_operations.id
                    AND json_extract(data,'$.completedAt') IS NULL)").map_err(|e|e.to_string())?;
            stmt.query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| e.to_string())?
        };
        for id in ids {
            let mut op = self.operation(&id)?;
            let mut uncertain = false;
            for item in &mut op.items {
                if item.status == Item::IntentRecorded {
                    item.status = Item::Uncertain;
                    item.failure = Some(OperationFailure::Interrupted);
                    uncertain = true;
                } else if matches!(item.status, Item::Pending | Item::Validating) {
                    item.status = Item::Cancelled;
                }
            }
            for restore in op.restores.iter_mut().filter(|r| r.completed_at.is_none()) {
                restore.completed_at = Some(super::now());
                if restore.status == Item::Restored {
                    continue;
                }
                restore.failure = Some(OperationFailure::Interrupted);
                if restore.status == Item::IntentRecorded {
                    restore.status = Item::Uncertain;
                    uncertain = true;
                    let item = op
                        .items
                        .iter_mut()
                        .find(|i| i.candidate_id == restore.candidate_id)
                        .ok_or("Unknown recovery item")?;
                    item.status = Item::Uncertain;
                    item.failure = Some(OperationFailure::Interrupted);
                } else {
                    restore.status = Item::Cancelled;
                }
            }
            if uncertain {
                op.status = Status::RequiresReview;
                let config = self.config()?;
                for item in &mut op.items {
                    if item.status == Item::Uncertain {
                        item.warnings.push(scope.observation(&config, &op.id, item));
                    }
                }
                op.warnings.push(
                    "Interrupted after recording an intention. Inspect both paths manually.".into(),
                );
            } else if op.completed_at.is_none() {
                super::executor::finish(&mut op);
            }
            op.completed_at.get_or_insert_with(super::now);
            self.record(&op)?;
        }
        Ok(())
    }
}
