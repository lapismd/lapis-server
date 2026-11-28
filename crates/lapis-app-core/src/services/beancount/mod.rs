mod records;
mod storage;

use self::records::{MAX_RECORDS, RequestRecord};
use super::{Error, Result, Work};
use lapis_app_protocol::{
    ErrorCode,
    beancount::{BeancountServiceReply, BeancountServiceRequest},
};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeancountExecutionError {
    Unavailable,
    Failed,
}

pub trait BeancountExecutor: Send + Sync {
    fn execute(
        &self,
        request: &BeancountServiceRequest,
    ) -> std::result::Result<BeancountServiceReply, BeancountExecutionError>;
}

impl<F> BeancountExecutor for F
where
    F: for<'request> Fn(
            &'request BeancountServiceRequest,
        )
            -> std::result::Result<BeancountServiceReply, BeancountExecutionError>
        + Send
        + Sync,
{
    fn execute(
        &self,
        request: &BeancountServiceRequest,
    ) -> std::result::Result<BeancountServiceReply, BeancountExecutionError> {
        self(request)
    }
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorCode::InvalidRequest, message)
}

fn fingerprint(request: &BeancountServiceRequest) -> Result<String> {
    let bytes = serde_json::to_vec(request).map_err(|_| invalid("Invalid Beancount request"))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

fn ledger_identity(path: &str) -> String {
    format!("{:x}", Sha256::digest(path.as_bytes()))
}

pub(super) fn execute(
    work: &Work,
    request: BeancountServiceRequest,
    executor: &dyn BeancountExecutor,
) -> Result<BeancountServiceReply> {
    request
        .validate()
        .map_err(|_| invalid("Invalid Beancount request"))?;
    let fingerprint = fingerprint(&request)?;
    let loaded = {
        let state = work.vault.lock()?;
        if state.phase == lapis_app_protocol::VaultPhase::Closed {
            return Err(Error::closed());
        }
        storage::load(&state.root, &request.ledger_path)?
    };
    if let Some(previous) = loaded
        .records
        .requests
        .iter()
        .find(|record| record.request_id == request.request_id)
    {
        return if previous.fingerprint == fingerprint {
            Ok(previous.reply.clone())
        } else {
            Err(invalid("Beancount request identity was reused"))
        };
    }
    let reply = executor.execute(&request).map_err(|error| match error {
        BeancountExecutionError::Unavailable => Error::new(
            ErrorCode::Unsupported,
            "Beancount provider service is unavailable",
        ),
        BeancountExecutionError::Failed => {
            Error::new(ErrorCode::Io, "Beancount provider request failed")
        }
    })?;
    if reply.request_id != request.request_id || reply.validate().is_err() {
        return Err(invalid("Invalid Beancount reply"));
    }
    let mut next = loaded.records.clone();
    next.revision = next.revision.saturating_add(1);
    if next.requests.len() == MAX_RECORDS {
        next.requests.remove(0);
    }
    next.requests.push(RequestRecord {
        request_id: request.request_id,
        fingerprint,
        request,
        reply: reply.clone(),
    });
    let state = work.vault.lock()?;
    if state.phase == lapis_app_protocol::VaultPhase::Closed {
        return Err(Error::closed());
    }
    storage::publish(&state.root, &loaded, &next)?;
    Ok(reply)
}

#[cfg(test)]
mod tests;
