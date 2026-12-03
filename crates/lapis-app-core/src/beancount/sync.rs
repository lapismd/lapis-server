use super::{BankRecordStore, sync_model::*};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io, sync::Arc};
use uuid::Uuid;

/// A native-only provider port. Its host binds custody and network authority to
/// the connection; no renderer supplies an executor, module or credential value.
pub trait BankProvider: Send + Sync {
    fn execute(&self, request: &Value) -> Result<Value, String>;
}

pub struct BankSyncService {
    records: BankRecordStore,
    version: Option<String>,
    pub(super) state: State,
    provider: Arc<dyn BankProvider>,
}
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn identity(parts: &impl serde::Serialize) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(parts).expect("JSON tuple serializes"))
    )
}
impl BankSyncService {
    pub fn open(records: BankRecordStore, provider: Arc<dyn BankProvider>) -> io::Result<Self> {
        let snapshot = records.read()?;
        let state: State = match &snapshot {
            Some(snapshot) => serde_json::from_value(snapshot.value.clone())
                .map_err(|_| invalid("Unreadable bank sync records"))?,
            None => State::default(),
        };
        if state.version != 1
            || state
                .connections
                .iter()
                .any(|(id, c)| id != &c.id || !valid(c))
            || state.operations.len() > 1000
            || state.batches.len() > 1000
        {
            return Err(invalid("Unsupported or invalid bank sync records"));
        }
        let mut service = Self {
            records,
            version: snapshot.map(|s| s.version),
            state,
            provider,
        };
        let mut recovered = service.state.clone();
        let mut interrupted = false;
        for operation in &mut recovered.operations {
            if matches!(operation.status, Status::Running) {
                operation.status = Status::Interrupted;
                operation.finished_at =
                    Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
                interrupted = true;
            }
        }
        for batch in &mut recovered.batches {
            if matches!(batch.status, Status::Running) {
                batch.status = Status::Interrupted;
                batch.finished_at =
                    Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
                interrupted = true;
            }
        }
        if interrupted {
            service.commit(recovered)?;
        }
        Ok(service)
    }
    pub(super) fn current(&self) -> io::Result<()> {
        if self.records.read()?.map(|s| s.version) != self.version {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Bank records changed; reopen the project",
            ));
        }
        Ok(())
    }
    pub(super) fn commit(&mut self, state: State) -> io::Result<()> {
        let value =
            serde_json::to_value(&state).map_err(|_| invalid("Invalid bank sync records"))?;
        let snapshot = self.records.replace(value, self.version.as_deref())?;
        self.version = Some(snapshot.version);
        self.state = state;
        Ok(())
    }
    pub fn record_version(&self) -> Option<&str> {
        self.version.as_deref()
    }
    pub fn snapshot(&self) -> io::Result<Value> {
        self.current()?;
        serde_json::to_value(&self.state).map_err(|_| invalid("Invalid bank sync records"))
    }
    pub fn configure(&mut self, connection: BankConnection) -> io::Result<()> {
        self.current()?;
        if !valid(&connection)
            || (!self.state.connections.contains_key(&connection.id)
                && self.state.connections.len() >= 128)
        {
            return Err(invalid("Invalid bank connection configuration"));
        }
        let mut next = self.state.clone();
        next.connections.insert(connection.id.clone(), connection);
        self.commit(next)
    }
    /// Replace configuration only; removed sources retain their historical data.
    pub fn replace_connections(
        &mut self,
        connections: Vec<BankConnection>,
        expected: &str,
    ) -> io::Result<()> {
        self.current()?;
        if self.record_version().unwrap_or("empty") != expected {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Bank configuration changed; refresh before replacing",
            ));
        }
        if connections.len() > 128 || connections.iter().any(|connection| !valid(connection)) {
            return Err(invalid("Invalid bank connection configuration"));
        }
        let mut next = self.state.clone();
        next.connections.clear();
        for connection in connections {
            if next
                .connections
                .insert(connection.id.clone(), connection)
                .is_some()
            {
                return Err(invalid("Duplicate bank connection configuration"));
            }
        }
        self.commit(next)
    }
    /// Fetch only. Ledger acceptance is a distinct reviewed native write; this
    /// method cannot append entries or advance a checkpoint before persistence.
    pub fn sync(&mut self, source: &str, account: &str) -> io::Result<Uuid> {
        self.current()?;
        let connection = self
            .state
            .connections
            .get(source)
            .ok_or_else(|| invalid("Unknown bank connection"))?
            .clone();
        let linked = connection
            .accounts
            .iter()
            .find(|a| a.id == account)
            .ok_or_else(|| invalid("Unknown linked bank account"))?;
        if self.state.operations.len() >= 1000 {
            return Err(invalid("Bank operation history requires explicit archival"));
        }
        let key = identity(&(source, account));
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let request = json!({"action":"sync","sourceId":source,"accountId":account,
            "sourceAccount":linked.source_account,"defaultCurrency":linked.default_currency,
            "config":connection.config,"checkpoint":self.state.checkpoints.get(&key),"now":now});
        let id = Uuid::new_v4();
        let mut started = self.state.clone();
        started.operations.push(Operation {
            id,
            source: source.into(),
            account: account.into(),
            status: Status::Running,
            count: 0,
            started_at: Some(now.clone()),
            finished_at: None,
            transactions: None,
        });
        self.commit(started)?;
        let result = self
            .provider
            .execute(&request)
            .map_err(|_| invalid("Bank provider request failed"))
            .and_then(|result| self.apply(source, account, &key, &now, result));
        match result {
            Ok(next) => {
                self.commit(next)?;
                Ok(id)
            }
            Err(error) => {
                let mut failed = self.state.clone();
                failed
                    .operations
                    .last_mut()
                    .expect("Started operation")
                    .status = Status::Failed;
                failed
                    .operations
                    .last_mut()
                    .expect("Started operation")
                    .finished_at =
                    Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
                self.commit(failed)?;
                Err(error)
            }
        }
    }
    fn apply(
        &self,
        source: &str,
        account: &str,
        key: &str,
        now: &str,
        result: Value,
    ) -> io::Result<State> {
        let records = result["records"]
            .as_array()
            .ok_or_else(|| invalid("Invalid bank provider records"))?;
        let normalized = result["transactions"]
            .as_array()
            .ok_or_else(|| invalid("Invalid bank normalization"))?;
        let ids = result["importIds"]
            .as_array()
            .ok_or_else(|| invalid("Invalid bank import identities"))?;
        let checkpoint = &result["checkpoint"];
        if records.len() > 10000
            || records.len() != normalized.len()
            || records.len() != ids.len()
            || checkpoint["lastSyncedAt"].as_str() != Some(now)
            || !checkpoint.is_object()
        {
            return Err(invalid("Invalid bank sync result"));
        }
        let mut next = self.state.clone();
        let prefix = format!("{source}:{account}:");
        let mut observed = std::collections::BTreeMap::new();
        for ((record, normalization), id) in records.iter().zip(normalized).zip(ids) {
            let ok = normalization["ok"]
                .as_bool()
                .ok_or_else(|| invalid("Invalid bank normalization"))?;
            if !record.is_object()
                || (ok
                    && (!normalization["transaction"].is_object()
                        || !id
                            .as_str()
                            .is_some_and(|id| text(id, 1024) && id.starts_with(&prefix))))
                || (!ok && !id.is_null())
            {
                return Err(invalid("Invalid bank transaction identity"));
            }
            let stable = if ok {
                identity(&(source, account, id))
            } else {
                identity(&(source, account, "invalid", record))
            };
            let transaction = Transaction {
                source: source.into(),
                account: account.into(),
                import_id: id.as_str().map(String::from),
                record: record.clone(),
                normalization: normalization.clone(),
            };
            observed.insert(stable.clone(), transaction.clone());
            next.transactions.insert(stable, transaction);
        }
        next.checkpoints.insert(key.into(), checkpoint.clone());
        let operation = next.operations.last_mut().expect("Started operation");
        operation.status = Status::Completed;
        operation.count = records.len();
        operation.finished_at =
            Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
        operation.transactions = Some(observed);
        Ok(next)
    }
}
