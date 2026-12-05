//! Where the app keeps feed API keys: the iPhone's Keychain, say, rather
//! than `state.json` (plain text, in a directory the widget shares).

/// The app's store couldn't be read or written: the phone not yet unlocked
/// since a restart, say.
#[derive(Debug, uniffi::Error)]
pub enum SecretError {
    Unavailable { detail: String },
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SecretError::Unavailable { detail } => write!(f, "secret store: {detail}"),
        }
    }
}

impl std::error::Error for SecretError {}

impl From<SecretError> for crate::PocketError {
    fn from(e: SecretError) -> Self {
        crate::PocketError::Storage {
            detail: e.to_string(),
        }
    }
}

// The app's code threw something other than a `SecretError`.
impl From<uniffi::UnexpectedUniFFICallbackError> for SecretError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        SecretError::Unavailable { detail: e.reason }
    }
}

/// Keeps short secrets by name, for the app and its widget alike. Called
/// on whatever thread is using the `Pocket` (once when opening one).
#[uniffi::export(with_foreign)]
pub trait SecretStore: Send + Sync {
    /// The value saved as `key`, or `None` if there is none.
    fn get(&self, key: String) -> Result<Option<String>, SecretError>;
    /// Saves `value` as `key`, replacing any value already there.
    fn set(&self, key: String, value: String) -> Result<(), SecretError>;
    /// Forgets `key`; nothing happens if there's no such value.
    fn remove(&self, key: String) -> Result<(), SecretError>;
}

impl std::fmt::Debug for dyn SecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretStore")
    }
}

/// A store in memory, for tests.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct MemStore {
    pub values: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// Fails every call while set, as a locked phone's Keychain would.
    pub locked: std::sync::atomic::AtomicBool,
}

#[cfg(test)]
impl MemStore {
    fn check(&self) -> Result<(), SecretError> {
        if self.locked.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(SecretError::Unavailable {
                detail: "locked".into(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
impl SecretStore for MemStore {
    fn get(&self, key: String) -> Result<Option<String>, SecretError> {
        self.check()?;
        Ok(self.values.lock().unwrap().get(&key).cloned())
    }
    fn set(&self, key: String, value: String) -> Result<(), SecretError> {
        self.check()?;
        self.values.lock().unwrap().insert(key, value);
        Ok(())
    }
    fn remove(&self, key: String) -> Result<(), SecretError> {
        self.check()?;
        self.values.lock().unwrap().remove(&key);
        Ok(())
    }
}
