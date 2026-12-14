//! OS keyring credential storage behind the existing `CredentialSource` seam.
//!
//! The secret never crosses into `Debug`/`Display`/`Error` chains. The
//! configuration carries a reference (service name + account), the store
//! carries the secret. Nothing logs the secret.
//!
//! Three separations keep that promise checkable:
//!
//! - **The store is a trait.** [`CredentialStore`] is the seam the real OS
//!   keyring and a test fake both implement, so a test proves the lifecycle
//!   without a secret-service daemon. Construction no longer probes the
//!   store: a machine with no keyring builds the source and answers at the
//!   call, rather than failing where the source is built.
//! - **Missing is not unavailable.** An account that was never stored is
//!   [`ProviderError::CredentialMissing`]; a store that cannot answer is
//!   [`ProviderError::CredentialUnavailable`]. Only the second is a problem
//!   with the machine, and neither ever carries the secret.
//! - **The read runs off the async executor.** An OS keyring is a blocking
//!   call (a dbus round trip on Linux, a keychain round trip on macOS), and
//!   it is reached from inside an async provider call: the read is moved to a
//!   blocking thread when one is available, so the executor keeps serving
//!   the UI. The move is conditional, because a current-thread runtime has no
//!   blocking pool to hand it to.
//!
//! There is deliberately **no fallback to an environment variable**: a source
//! named "OS credential store" that silently reads the environment instead
//! would report a credential the user did not store, from a place the user
//! was not told about.

use std::sync::Arc;

use ai_orchestrator::providers::ProviderError;

/// Where a credential store could not answer.
///
/// The error names the class and nothing else: a locked keyring, an absent
/// secret-service daemon and a store that rejected the account name all land
/// here. There is no field a secret could travel in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    /// The store exists but could not answer: it is locked, there is no
    /// daemon, or the platform has no secure keystore.
    #[error("the OS credential store is unavailable")]
    Unavailable,
}

/// The account-keyed secret store behind [`KeyringCredentials`].
///
/// One implementation per platform store; a second, in-memory one for tests.
/// The seam is what makes the credential lifecycle - add, update, retrieve,
/// delete, ask - testable on a machine with no keyring at all.
pub trait CredentialStore: Send + Sync {
    /// The secret stored for `account`, or `None` when no entry holds one.
    fn get(&self, account: &str) -> Result<Option<String>, StoreError>;

    /// Store `secret` under `account`, replacing any earlier entry.
    fn set(&self, account: &str, secret: &str) -> Result<(), StoreError>;

    /// Remove the entry for `account`. A missing entry is not an error: the
    /// state the caller asked for already holds.
    fn delete(&self, account: &str) -> Result<(), StoreError>;
}

/// The operating system's secure credential store, behind [`CredentialStore`].
///
/// The service name is the namespace the entries live under: it is
/// configuration, not a secret, and a caller may host several applications'
/// credentials in one store by naming them differently.
pub struct OsKeyringStore {
    service: String,
}

impl OsKeyringStore {
    /// A store over the service namespace `service_name`.
    pub fn new(service_name: impl Into<String>) -> Self {
        Self {
            service: service_name.into(),
        }
    }

    fn entry(&self, account: &str) -> Result<keyring::Entry, StoreError> {
        keyring::Entry::new(&self.service, account).map_err(|_| StoreError::Unavailable)
    }
}

impl CredentialStore for OsKeyringStore {
    fn get(&self, account: &str) -> Result<Option<String>, StoreError> {
        match self.entry(account)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(StoreError::Unavailable),
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), StoreError> {
        self.entry(account)?
            .set_password(secret)
            .map_err(|_| StoreError::Unavailable)
    }

    fn delete(&self, account: &str) -> Result<(), StoreError> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(StoreError::Unavailable),
        }
    }
}

/// An in-memory [`CredentialStore`], for tests and for a caller that wants
/// the lifecycle without touching the machine's keyring.
///
/// A `locked` flag makes every operation answer [`StoreError::Unavailable`],
/// which is how a test drives the locked-store path without a real locked
/// keyring. The stored secrets travel only through the trait's return value:
/// the fake's own `Debug` names the accounts and never the secrets.
#[derive(Default)]
pub struct MemoryStore {
    entries: std::sync::Mutex<std::collections::HashMap<String, String>>,
    locked: std::sync::atomic::AtomicBool,
}

impl MemoryStore {
    /// A store holding no entries.
    pub fn new() -> Self {
        Self::default()
    }

    /// A store that answers every operation with `Unavailable`.
    pub fn locked() -> Self {
        Self {
            locked: std::sync::atomic::AtomicBool::new(true),
            ..Self::default()
        }
    }

    /// Lock or unlock the store.
    pub fn set_locked(&self, locked: bool) {
        self.locked
            .store(locked, std::sync::atomic::Ordering::SeqCst);
    }

    /// The accounts this store holds entries for. The secrets are not
    /// reachable through this method, so a log line or a test assertion can
    /// name an account without disclosing it.
    pub fn accounts(&self) -> Vec<String> {
        let guard = self.entries.lock().expect("the fake store is not poisoned");
        let mut accounts: Vec<String> = guard.keys().cloned().collect();
        accounts.sort();
        accounts
    }
}

impl std::fmt::Debug for MemoryStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MemoryStore")
            .field("accounts", &self.accounts())
            .field("locked", &self.is_locked())
            .finish()
    }
}

impl MemoryStore {
    fn is_locked(&self) -> bool {
        self.locked.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl CredentialStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>, StoreError> {
        if self.is_locked() {
            return Err(StoreError::Unavailable);
        }
        let guard = self.entries.lock().expect("the fake store is not poisoned");
        Ok(guard.get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), StoreError> {
        if self.is_locked() {
            return Err(StoreError::Unavailable);
        }
        self.entries
            .lock()
            .expect("the fake store is not poisoned")
            .insert(account.to_string(), secret.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), StoreError> {
        if self.is_locked() {
            return Err(StoreError::Unavailable);
        }
        self.entries
            .lock()
            .expect("the fake store is not poisoned")
            .remove(account);
        Ok(())
    }
}

/// Credentials stored in the operating system's secure credential store,
/// behind the [`CredentialSource`](super::openai_compatible::CredentialSource)
/// seam.
///
/// The configuration carries a reference (service name + account); the store
/// carries the secret. The service name and the account are the only things
/// that may appear in an error, a log line or a preferences file.
pub struct KeyringCredentials {
    service: String,
    store: Arc<dyn CredentialStore>,
}

impl KeyringCredentials {
    /// A source backed by the operating system's keyring.
    ///
    /// Construction always succeeds: a machine with no keyring daemon
    /// answers at the call with [`ProviderError::CredentialUnavailable`],
    /// never at registration and never with a plaintext fallback.
    pub fn new(service_name: impl Into<String>) -> Self {
        let service = service_name.into();
        Self::with_store(service.clone(), Arc::new(OsKeyringStore::new(service)))
    }

    /// A source backed by an explicit store: the OS keyring in production,
    /// an injected fake in a test.
    pub fn with_store(service_name: impl Into<String>, store: Arc<dyn CredentialStore>) -> Self {
        Self {
            service: service_name.into(),
            store,
        }
    }

    /// The service namespace this source's entries live under.
    pub fn service(&self) -> &str {
        &self.service
    }

    /// Store a credential, replacing any earlier entry for the account.
    ///
    /// This is the add and the update path: one method, because the store
    /// replaces the entry either way and a distinct "update" would only be a
    /// second spelling of the same operation.
    pub fn store(&self, account: impl Into<String>, secret: &str) -> Result<(), ProviderError> {
        self.store
            .set(&account.into(), secret)
            .map_err(|_| ProviderError::CredentialUnavailable)
    }

    /// Remove a credential. A missing entry is success, not an error.
    pub fn delete(&self, account: impl Into<String>) -> Result<(), ProviderError> {
        self.store
            .delete(&account.into())
            .map_err(|_| ProviderError::CredentialUnavailable)
    }

    /// Whether a usable entry exists for the account, without reading it.
    ///
    /// An entry that holds an empty secret is not a credential, so this
    /// answers the same question [`Self::retrieve`] answers: a caller that
    /// checks availability and then reads cannot be told "yes" and then
    /// "missing".
    ///
    /// A store that cannot answer is [`ProviderError::CredentialUnavailable`],
    /// which is how a caller tells "no credential stored" from "this machine
    /// has no keyring".
    pub fn has_credential(&self, account: impl Into<String>) -> Result<bool, ProviderError> {
        match self.store.get(&account.into()) {
            Ok(Some(secret)) if !secret.is_empty() => Ok(true),
            Ok(_) => Ok(false),
            Err(_) => Err(ProviderError::CredentialUnavailable),
        }
    }

    /// The secret stored for an account, or the typed refusal that says why
    /// it could not be had.
    ///
    /// The blocking store read is moved off the async executor when the call
    /// arrives from a multi-threaded tokio runtime: an OS keyring is a
    /// blocking round trip, and it is reached from inside an async provider
    /// call, so leaving it on the executor would stall the UI's workers.
    /// Inside a current-thread runtime, or outside a runtime at all, the
    /// read runs where it is called, because there is no blocking pool to
    /// hand it to.
    pub fn retrieve(&self, account: impl Into<String>) -> Result<String, ProviderError> {
        let account = account.into();
        let store = Arc::clone(&self.store);
        let on_blocking_thread = matches!(
            tokio::runtime::Handle::try_current().map(|handle| handle.runtime_flavor()),
            Ok(tokio::runtime::RuntimeFlavor::MultiThread)
        );
        let answer = if on_blocking_thread {
            tokio::task::block_in_place(|| store.get(&account))
        } else {
            store.get(&account)
        };
        match answer {
            Ok(Some(secret)) if !secret.is_empty() => Ok(secret),
            Ok(_) => Err(ProviderError::CredentialMissing),
            Err(_) => Err(ProviderError::CredentialUnavailable),
        }
    }
}

impl std::fmt::Debug for KeyringCredentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The service name and the account references are configuration and
        // may be shown; a secret is not a field of this type, so there is
        // nothing here that could print one.
        formatter
            .debug_struct("KeyringCredentials")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

/// The [`CredentialSource`](super::openai_compatible::CredentialSource) seam
/// over the store: a reference in, a token out, a typed refusal otherwise.
impl super::openai_compatible::CredentialSource for KeyringCredentials {
    fn bearer_token(&self, credential_ref: &str) -> Result<String, ProviderError> {
        self.retrieve(credential_ref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(entries: &[(&str, &str)]) -> Arc<MemoryStore> {
        let store = Arc::new(MemoryStore::new());
        for (account, secret) in entries {
            store.set(account, secret).expect("the fake stores");
        }
        store
    }

    fn source(store: Arc<MemoryStore>) -> KeyringCredentials {
        KeyringCredentials::with_store("subtitle-edit", store)
    }

    #[test]
    fn a_stored_credential_is_retrieved() {
        let store = fake(&[("provider/openai", "sk-test-token")]);
        let credentials = source(Arc::clone(&store));

        assert_eq!(
            credentials.retrieve("provider/openai"),
            Ok("sk-test-token".to_string())
        );
        assert!(
            credentials
                .has_credential("provider/openai")
                .expect("an answer")
        );
    }

    #[test]
    fn a_missing_account_is_a_missing_credential_not_an_unavailable_store() {
        let credentials = source(fake(&[]));
        assert_eq!(
            credentials.retrieve("provider/openai"),
            Err(ProviderError::CredentialMissing)
        );
        assert!(
            !credentials
                .has_credential("provider/openai")
                .expect("an answer")
        );
    }

    #[test]
    fn a_locked_store_is_unavailable_which_is_not_the_same_as_missing() {
        let store = fake(&[("provider/openai", "sk-test-token")]);
        store.set_locked(true);
        let credentials = source(store);

        assert_eq!(
            credentials.retrieve("provider/openai"),
            Err(ProviderError::CredentialUnavailable)
        );
        assert_eq!(
            credentials.has_credential("provider/openai"),
            Err(ProviderError::CredentialUnavailable)
        );
    }

    #[test]
    fn storing_updating_and_deleting_round_trips() {
        let credentials = source(fake(&[]));

        credentials
            .store("provider/openai", "sk-first")
            .expect("the add");
        assert_eq!(
            credentials.retrieve("provider/openai"),
            Ok("sk-first".to_string())
        );

        // The update replaces the entry rather than adding a second one.
        credentials
            .store("provider/openai", "sk-second")
            .expect("the update");
        assert_eq!(
            credentials.retrieve("provider/openai"),
            Ok("sk-second".to_string())
        );

        credentials.delete("provider/openai").expect("the delete");
        assert_eq!(
            credentials.retrieve("provider/openai"),
            Err(ProviderError::CredentialMissing)
        );

        // A second delete of a missing entry is the state the caller asked
        // for, so it is not an error.
        credentials.delete("provider/openai").expect("already gone");
    }

    #[test]
    fn an_empty_secret_is_not_a_credential() {
        let credentials = source(fake(&[]));
        credentials.store("provider/openai", "").expect("stored");
        assert_eq!(
            credentials.retrieve("provider/openai"),
            Err(ProviderError::CredentialMissing)
        );
        // Availability answers what the read answers, so a caller that checks
        // first is never told "yes" and then "missing".
        assert!(
            !credentials
                .has_credential("provider/openai")
                .expect("an answer")
        );
    }

    #[test]
    fn the_secret_is_not_reachable_through_an_error_or_the_debug_form() {
        let store = fake(&[("provider/openai", "sk-test-token")]);
        let credentials = source(Arc::clone(&store));

        // Every refusal is a variant that carries no token.
        let missing = credentials.retrieve("nope").unwrap_err();
        let debug = format!("{missing:?} {missing} {}", credentials.service());
        assert!(!debug.contains("sk-test-token"), "{debug}");
        assert!(!format!("{credentials:?}").contains("sk-test-token"));
        assert!(!format!("{store:?}").contains("sk-test-token"));
        // The reference names the account and nothing more.
        assert!(format!("{credentials:?}").contains("subtitle-edit"));
    }

    #[test]
    fn the_bearer_token_seam_answers_from_the_same_store_the_caller_injected() {
        use super::super::openai_compatible::CredentialSource;
        let credentials = source(fake(&[("provider/compat/default", "sk-seam")]));

        assert_eq!(
            credentials.bearer_token("provider/compat/default"),
            Ok("sk-seam".to_string())
        );
        assert_eq!(
            credentials.bearer_token("provider/compat/absent"),
            Err(ProviderError::CredentialMissing)
        );
    }

    #[test]
    fn the_read_still_answers_from_a_current_thread_runtime() {
        // The off-thread move is conditional on the runtime flavour; a
        // current-thread runtime has no blocking pool, so the read answers
        // where it is called rather than panicking.
        let credentials = source(fake(&[("provider/openai", "sk-runtime")]));
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(async {
                assert_eq!(
                    credentials.retrieve("provider/openai"),
                    Ok("sk-runtime".to_string())
                );
            });
    }
}
