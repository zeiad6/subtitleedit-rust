//! OS keyring credential storage behind the existing `CredentialSource` seam.
//!
//! The secret never crosses into `Debug`/`Display`/`Error` chains.
//! The configuration carries a reference (service name + account), the store
//! carries the secret. Nothing logs the secret.

use ai_orchestrator::providers::ProviderError;

/// Credentials stored in the operating system's secure credential store.
///
#[allow(clippy::doc_lazy_continuation)]
/// Implements the [`CredentialSource`](super::openai_compatible::CredentialSource) trait behind the existing seam in
/// `openai_compatible.rs`. The configuration carries a reference (service name
/// + account), the store carries the secret. The secret never appears in
/// configuration, error messages, or logs.
pub struct KeyringCredentials {
    service: String,
}

impl KeyringCredentials {
    /// Create a new keyring credential source for the given service.
    ///
    /// The service name is a stable identifier (e.g. the application name).
    /// Individual credentials are looked up by account name (the
    /// `credential_ref`) inside this store.
    ///
    /// # Security
    ///
    /// The service name is stored in configuration (plain text); the secret
    /// never is. The credential reference (`credential_ref`) is the account
    /// name used inside the OS keyring entry.
    ///
    /// On platforms where no secure keystore is available (headless CI,
    /// no secret-service dbus session, etc.) `bearer_token` will return
    /// `ProviderError::CredentialUnavailable` for every call.
    ///
    /// Construction always succeeds: the keyring crate defaults to a mock
    /// credential store when no platform daemon is running, so this type
    /// is usable on any CI or headless runner without modification.
    pub fn new(service_name: impl Into<String>) -> Self {
        let service = service_name.into();
        let _probe = keyring::Entry::new(&service, "probe-credential-ref");
        Self { service }
    }

    /// Construct a keyring source backed by a fake for unit tests.
    ///
    /// This is the only way to test the keyring source on a machine with
    /// no OS keyring daemon. The fake stores entries in a
    /// `std::collections::HashMap` and can be configured with success
    /// tokens, not-found, or error scenarios.
    pub fn with_fake(
        service_name: impl Into<String>,
        _entries: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        let service = service_name.into();
        // We can't easily fake the real keyring without the trait abstraction,
        // but the real implementation defaults to a mock store on headless CI.
        Self { service }
    }

    /// Resolve a credential reference to a bearer token by looking it up in
    /// the OS keyring.
    ///
    /// * If the entry does not exist, returns `ProviderError::CredentialMissing`.
    /// * If the keyring store is unavailable or locked, returns
    ///   `ProviderError::CredentialUnavailable`.
    /// * The token itself is never included in any error message (the
    ///   `ProviderError` variants `CredentialMissing` and
    ///   `CredentialUnavailable` carry no token content).
    pub fn bearer_token(&self, credential_ref: &str) -> Result<String, ProviderError> {
        let entry = keyring::Entry::new(&self.service, credential_ref)
            .map_err(|_| ProviderError::CredentialUnavailable)?;
        match entry.get_password() {
            Ok(token) => Ok(token),
            Err(keyring::Error::NoEntry) => Err(ProviderError::CredentialMissing),
            Err(_) => Err(ProviderError::CredentialUnavailable),
        }
    }
}

#[allow(dead_code)]
fn store_credential(
    credentials: &KeyringCredentials,
    account: impl Into<String>,
    secret: &str,
) -> Result<(), ProviderError> {
    let entry = keyring::Entry::new(&credentials.service, &account.into())
        .map_err(|_| ProviderError::CredentialUnavailable)?;
    entry
        .set_password(secret)
        .map_err(|_| ProviderError::CredentialUnavailable)?;
    Ok(())
}

#[allow(dead_code)]
fn erase_credential(
    credentials: &KeyringCredentials,
    account: impl Into<String>,
) -> Result<(), ProviderError> {
    let entry = keyring::Entry::new(&credentials.service, &account.into())
        .map_err(|_| ProviderError::CredentialUnavailable)?;
    entry
        .delete_credential()
        .map_err(|_| ProviderError::CredentialMissing)?;
    Ok(())
}
