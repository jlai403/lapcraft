use keyring::{Entry, Error};
use lapcraft_app::secrets::{SecretError, SecretStore};

pub use lapcraft_app::secrets::GRIDSTATS_API_KEY;

pub struct SystemSecretStore {
    service: String,
}

impl SystemSecretStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, key: &str) -> Result<Entry, SecretError> {
        Entry::new(&self.service, key).map_err(Self::unavailable)
    }

    fn unavailable(error: Error) -> SecretError {
        SecretError::Unavailable(error.to_string())
    }
}

impl SecretStore for SystemSecretStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        let entry = self.entry(key)?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(Self::unavailable(error)),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        if value.trim().is_empty() {
            return self.delete(key);
        }
        let entry = self.entry(key)?;
        entry.set_password(value).map_err(Self::unavailable)
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        let entry = self.entry(key)?;
        match entry.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(Self::unavailable(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{GRIDSTATS_API_KEY, SystemSecretStore};
    use lapcraft_app::secrets::{SecretError, SecretStore};

    #[test]
    fn unavailable_backend_surfaces_unavailable_without_panicking() {
        let service = format!("io.github.jlai403.lapcraft.test.{}", std::process::id());
        let store = SystemSecretStore::new(service);

        match store.get(GRIDSTATS_API_KEY) {
            Ok(None) => {}
            Err(SecretError::Unavailable(message)) => assert!(!message.is_empty()),
            other => panic!("unexpected secret store result: {other:?}"),
        }
    }
}
