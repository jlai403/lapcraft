use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

pub const GRIDSTATS_API_KEY: &str = "gridstats-api-key";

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
    fail_writes: bool,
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
            fail_writes,
        }
    }

    fn ensure_writable(&self) -> Result<(), SecretError> {
        if self.fail_writes {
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
