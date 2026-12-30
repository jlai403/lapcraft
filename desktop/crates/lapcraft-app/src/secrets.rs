use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const GRIDSTATS_API_KEY: &str = "gridstats-api-key";
pub const ACCOUNT_SESSION_TOKEN: &str = "account-session-token";
pub const ACCOUNT_ID_KEY: &str = "account-id";
pub const SESSION_NOT_REMEMBERED_NOTICE: &str =
    "Secure storage is unavailable. Sign-in cannot be remembered.";
pub const SESSION_REMOVE_FAILED_NOTICE: &str =
    "Secure storage is unavailable. The saved sign-in could not be removed.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecretError {
    Unavailable(String),
    Failed(String),
}

impl fmt::Display for SecretError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(message) => write!(formatter, "secret store unavailable: {message}"),
            Self::Failed(message) => write!(formatter, "secret store failed: {message}"),
        }
    }
}

impl std::error::Error for SecretError {}

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError>;
    fn set(&self, key: &str, value: &str) -> Result<(), SecretError>;
    fn delete(&self, key: &str) -> Result<(), SecretError>;
}

pub struct MemorySecretStore {
    values: Mutex<HashMap<String, String>>,
    fail_writes: AtomicBool,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::with_failing(false)
    }

    pub fn failing() -> Self {
        Self::with_failing(true)
    }

    pub fn with_failing(fail_writes: bool) -> Self {
        Self {
            values: Mutex::new(HashMap::new()),
            fail_writes: AtomicBool::new(fail_writes),
        }
    }

    pub fn set_failing(&self, fail_writes: bool) {
        self.fail_writes.store(fail_writes, Ordering::SeqCst);
    }

    fn ensure_writable(&self) -> Result<(), SecretError> {
        if self.fail_writes.load(Ordering::SeqCst) {
            return Err(SecretError::Unavailable(
                "memory secret store is set to fail writes".into(),
            ));
        }
        Ok(())
    }
}

impl Default for MemorySecretStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        let values = self
            .values
            .lock()
            .map_err(|_| SecretError::Failed("memory secret store lock poisoned".into()))?;
        Ok(values.get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        if value.trim().is_empty() {
            return self.delete(key);
        }
        self.ensure_writable()?;
        let mut values = self
            .values
            .lock()
            .map_err(|_| SecretError::Failed("memory secret store lock poisoned".into()))?;
        values.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.ensure_writable()?;
        let mut values = self
            .values
            .lock()
            .map_err(|_| SecretError::Failed("memory secret store lock poisoned".into()))?;
        values.remove(key);
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionStatus {
    pub signed_in: bool,
    pub remembered: bool,
    pub persistence_failed: bool,
}

impl SessionStatus {
    pub fn cannot_be_remembered(&self) -> bool {
        self.signed_in && !self.remembered
    }

    pub fn notice(&self) -> Option<&'static str> {
        if self.cannot_be_remembered() {
            Some(SESSION_NOT_REMEMBERED_NOTICE)
        } else if self.persistence_failed {
            Some(SESSION_REMOVE_FAILED_NOTICE)
        } else {
            None
        }
    }
}

pub struct CommunitySession {
    secrets: Arc<dyn SecretStore>,
    token: Mutex<Option<String>>,
    account_id: Mutex<Option<String>>,
    remembered: AtomicBool,
    persistence_failed: AtomicBool,
}

impl CommunitySession {
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        let (token, remembered) = match secrets.get(ACCOUNT_SESSION_TOKEN) {
            Ok(Some(token)) if !token.trim().is_empty() => (Some(token), true),
            _ => (None, false),
        };
        let account_id = if token.is_some() {
            secrets
                .get(ACCOUNT_ID_KEY)
                .ok()
                .flatten()
                .filter(|id| !id.trim().is_empty())
        } else {
            None
        };
        Self {
            secrets,
            token: Mutex::new(token),
            account_id: Mutex::new(account_id),
            remembered: AtomicBool::new(remembered),
            persistence_failed: AtomicBool::new(false),
        }
    }

    pub fn token(&self) -> Option<String> {
        self.token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn account_id(&self) -> Option<String> {
        self.account_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn save_account_id(&self, id: &str) {
        if id.trim().is_empty() {
            return;
        }
        *self
            .account_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(id.to_owned());
        let _ = self.secrets.set(ACCOUNT_ID_KEY, id);
    }

    pub fn remember(&self, token: &str) -> SessionStatus {
        if token.trim().is_empty() {
            return self.clear();
        }
        *self
            .token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(token.to_owned());
        *self
            .account_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        let token_persisted = self.secrets.set(ACCOUNT_SESSION_TOKEN, token).is_ok();
        let id_removed = self.secrets.delete(ACCOUNT_ID_KEY).is_ok();
        if !id_removed {
            let _ = self.secrets.set(ACCOUNT_ID_KEY, "");
        }
        let persisted = token_persisted && id_removed;
        self.remembered.store(persisted, Ordering::SeqCst);
        self.persistence_failed.store(!persisted, Ordering::SeqCst);
        self.status()
    }

    pub fn clear(&self) -> SessionStatus {
        *self
            .token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        *self
            .account_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        let token_removed = self.secrets.delete(ACCOUNT_SESSION_TOKEN).is_ok();
        let id_removed = self.secrets.delete(ACCOUNT_ID_KEY).is_ok();
        self.remembered.store(false, Ordering::SeqCst);
        self.persistence_failed
            .store(!(token_removed && id_removed), Ordering::SeqCst);
        self.status()
    }

    pub fn retry_persistence(&self) -> SessionStatus {
        let token = self.token();
        match token.filter(|value| !value.trim().is_empty()) {
            Some(token) => {
                let token_persisted = self.secrets.set(ACCOUNT_SESSION_TOKEN, &token).is_ok();
                let id_persisted = match self.account_id() {
                    Some(id) => self.secrets.set(ACCOUNT_ID_KEY, &id).is_ok(),
                    None => self.secrets.delete(ACCOUNT_ID_KEY).is_ok(),
                };
                let persisted = token_persisted && id_persisted;
                self.remembered.store(persisted, Ordering::SeqCst);
                self.persistence_failed.store(!persisted, Ordering::SeqCst);
            }
            None => {
                let token_removed = self.secrets.delete(ACCOUNT_SESSION_TOKEN).is_ok();
                let id_removed = self.secrets.delete(ACCOUNT_ID_KEY).is_ok();
                self.remembered.store(false, Ordering::SeqCst);
                self.persistence_failed
                    .store(!(token_removed && id_removed), Ordering::SeqCst);
            }
        }
        self.status()
    }

    pub fn status(&self) -> SessionStatus {
        let signed_in = self
            .token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some();
        SessionStatus {
            signed_in,
            remembered: signed_in && self.remembered.load(Ordering::SeqCst),
            persistence_failed: self.persistence_failed.load(Ordering::SeqCst),
        }
    }
}

impl fmt::Debug for CommunitySession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = self.status();
        formatter
            .debug_struct("CommunitySession")
            .field("signed_in", &status.signed_in)
            .field("remembered", &status.remembered)
            .field("persistence_failed", &status.persistence_failed)
            .finish()
    }
}
