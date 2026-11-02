use keyring::{Entry, Error as KeyringError};

use crate::{error::AppError, models::KeyKind};

pub trait SecretVault: Send + Sync {
    fn set(&self, kind: KeyKind, secret: &str) -> Result<(), AppError>;
    fn get(&self, kind: KeyKind) -> Result<Option<String>, AppError>;
    fn delete(&self, kind: KeyKind) -> Result<(), AppError>;

    fn contains(&self, kind: KeyKind) -> Result<bool, AppError> {
        Ok(self.get(kind)?.is_some())
    }
}

pub struct SystemKeyringVault {
    service: String,
}

impl SystemKeyringVault {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, kind: KeyKind) -> Result<Entry, AppError> {
        Entry::new(&self.service, kind.account()).map_err(AppError::from)
    }
}

impl SecretVault for SystemKeyringVault {
    fn set(&self, kind: KeyKind, secret: &str) -> Result<(), AppError> {
        if secret.trim().is_empty() {
            return Err(AppError::Validation("API key must not be empty".into()));
        }
        self.entry(kind)?
            .set_password(secret)
            .map_err(AppError::from)
    }

    fn get(&self, kind: KeyKind) -> Result<Option<String>, AppError> {
        match self.entry(kind)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(AppError::from(error)),
        }
    }

    fn delete(&self, kind: KeyKind) -> Result<(), AppError> {
        match self.entry(kind)?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(AppError::from(error)),
        }
    }
}

#[cfg(test)]
pub struct MemoryVault {
    values: std::sync::Mutex<std::collections::HashMap<&'static str, String>>,
}

#[cfg(test)]
impl MemoryVault {
    pub fn new() -> Self {
        Self {
            values: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }
}

#[cfg(test)]
impl Default for MemoryVault {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
impl SecretVault for MemoryVault {
    fn set(&self, kind: KeyKind, secret: &str) -> Result<(), AppError> {
        self.values
            .lock()
            .map_err(|_| AppError::SecretStorage("secret vault lock is poisoned".into()))?
            .insert(kind.account(), secret.to_owned());
        Ok(())
    }

    fn get(&self, kind: KeyKind) -> Result<Option<String>, AppError> {
        Ok(self
            .values
            .lock()
            .map_err(|_| AppError::SecretStorage("secret vault lock is poisoned".into()))?
            .get(kind.account())
            .cloned())
    }

    fn delete(&self, kind: KeyKind) -> Result<(), AppError> {
        self.values
            .lock()
            .map_err(|_| AppError::SecretStorage("secret vault lock is poisoned".into()))?
            .remove(kind.account());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{MemoryVault, SecretVault};
    use crate::models::KeyKind;

    #[test]
    fn stores_and_removes_secrets_outside_database() {
        let vault = MemoryVault::new();
        vault
            .set(KeyKind::SearchApi, "test-secret")
            .expect("set secret");

        assert!(vault.contains(KeyKind::SearchApi).expect("contains"));
        assert_eq!(
            vault.get(KeyKind::SearchApi).expect("get"),
            Some("test-secret".into())
        );

        vault.delete(KeyKind::SearchApi).expect("delete");
        assert!(!vault.contains(KeyKind::SearchApi).expect("contains"));
    }
}
