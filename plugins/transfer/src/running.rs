//! The transfers that run now, so a page can cancel one by its `id`.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use tauri::State;
use tokio::sync::Notify;

use crate::TransferError;

#[derive(Clone, Default)]
pub struct Running(Arc<Mutex<HashMap<String, Arc<Notify>>>>);

/// Cancels the transfer with this `id`. One that has finished, or never was, is not an error.
#[tauri::command]
pub fn cancel(running: State<'_, Running>, id: String) {
    if let Some(cancelled) = running.0.lock().unwrap_or_else(PoisonError::into_inner).get(&id) {
        cancelled.notify_one();
    }
}

impl Running {
    /// Takes `id` until the answer is dropped. A transfer without one can't be cancelled.
    pub fn start(&self, id: Option<String>) -> Result<Transfer, TransferError> {
        let cancelled = Arc::new(Notify::new());

        if let Some(id) = &id {
            let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if running.contains_key(id) {
                return Err(TransferError::not_allowed(format!(
                    "A transfer with the id `{id}` is still running. Give each transfer its own id."
                )));
            }
            running.insert(id.clone(), cancelled.clone());
        }

        Ok(Transfer { running: self.clone(), id, cancelled })
    }
}

pub struct Transfer {
    running: Running,
    id: Option<String>,
    cancelled: Arc<Notify>,
}

impl Transfer {
    /// Runs `work` until it is done or the page cancels it, which drops it.
    pub async fn run<T>(&self, work: impl Future<Output = Result<T, TransferError>>) -> Result<T, TransferError> {
        tokio::select! {
            biased;
            () = self.cancelled.notified() => Err(TransferError::new("cancelled", "The transfer was cancelled.")),
            done = work => done,
        }
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        if let Some(id) = &self.id {
            self.running.0.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_free_again_once_its_transfer_ends() {
        let running = Running::default();
        let first = running.start(Some("a".to_owned())).unwrap();

        assert_eq!(running.start(Some("a".to_owned())).err().unwrap().code, Some("notAllowed"));
        assert!(running.start(Some("b".to_owned())).is_ok());
        assert!(running.start(None).is_ok() && running.start(None).is_ok());
        drop(first);
        assert!(running.start(Some("a".to_owned())).is_ok());
    }
}
