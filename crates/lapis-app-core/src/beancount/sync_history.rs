use super::{
    BankSyncService,
    sync_model::{Batch, Status},
};
use std::io;
use uuid::Uuid;

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
impl BankSyncService {
    /// One native accepted source operation owns the complete account batch.
    /// Observer retirement never moves this loop into the renderer or replays IO.
    pub fn sync_source(&mut self, source: &str) -> io::Result<Uuid> {
        self.current()?;
        let connection = self
            .state
            .connections
            .get(source)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Unknown bank connection"))?
            .clone();
        if connection.accounts.is_empty()
            || self.state.batches.len() >= 1000
            || self.state.operations.len() + connection.accounts.len() > 1000
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Bank batch is empty or history requires archival",
            ));
        }
        let id = Uuid::new_v4();
        let first = self.state.operations.len();
        let mut started = self.state.clone();
        started.batches.push(Batch {
            id,
            source: source.into(),
            status: Status::Running,
            started_at: now(),
            finished_at: None,
            operations: vec![],
            count: 0,
        });
        self.commit(started)?;
        for account in connection.accounts {
            let result = self.sync(source, &account.id);
            let mut next = self.state.clone();
            let operations = &next.operations[first..];
            let batch = next.batches.last_mut().expect("Started batch");
            batch.operations = operations.iter().map(|operation| operation.id).collect();
            batch.count = operations.iter().map(|operation| operation.count).sum();
            if result.is_err() {
                batch.status = if operations
                    .iter()
                    .any(|operation| matches!(operation.status, Status::Running))
                {
                    Status::Interrupted
                } else {
                    Status::Failed
                };
                batch.finished_at = Some(now());
                self.commit(next)?;
                return Ok(id);
            }
            self.commit(next)?;
        }
        let mut next = self.state.clone();
        let batch = next.batches.last_mut().expect("Started batch");
        batch.status = Status::Completed;
        batch.finished_at = Some(now());
        self.commit(next)?;
        Ok(id)
    }
}
