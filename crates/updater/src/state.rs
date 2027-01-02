//! Generation-safe single-operation update state machine.
//!
//! Every asynchronous callback carries the generation returned by
//! [`UpdateStateMachine::begin`]. A callback from an older generation is
//! rejected without changing state, and only one lifecycle operation (check,
//! download/install or rollback) may be active at a time. The explicit
//! transition table keeps stale callbacks, double starts, pause/resume and
//! cancellation deterministic and testable without threads or networking.

use std::fmt;

/// The externally visible lifecycle phase of the updater.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateState {
    /// Nothing in flight; a new check or download may start.
    Idle,
    /// A signed manifest check is in flight.
    Checking,
    /// A verified offer is ready to download.
    OfferReady,
    /// A download/install operation is in flight.
    Downloading,
    /// A download was paused with resumable metadata persisted.
    Paused,
    /// An update was installed and awaits a restart/trial launch.
    Installed,
    /// This process is a trial launch of an installed update.
    AwaitingHealth,
    /// Cancellation was requested for the active operation.
    Cancelling,
    /// The last operation was cancelled; a new one may start.
    Cancelled,
    /// The last operation failed; a new one may start.
    Failed,
    /// A rollback is in flight.
    RollingBack,
}

impl UpdateState {
    /// Stable machine-readable name for diagnostics and tests.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Checking => "checking",
            Self::OfferReady => "offer_ready",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Installed => "installed",
            Self::AwaitingHealth => "awaiting_health",
            Self::Cancelling => "cancelling",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
            Self::RollingBack => "rolling_back",
        }
    }

    /// Whether an asynchronous operation owns the machine in this state.
    pub fn is_busy(self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading | Self::Cancelling | Self::RollingBack
        )
    }
}

impl fmt::Display for UpdateState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A lifecycle operation that can be started with [`UpdateStateMachine::begin`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateOperation {
    /// Fetch and verify the signed manifest.
    Check,
    /// Download, verify, stage and install the offered artifact (or resume a
    /// paused download).
    Download,
    /// Restore the previous executable from its rollback backup.
    Rollback,
}

impl UpdateOperation {
    /// Human-readable operation name for transition errors.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Download => "download",
            Self::Rollback => "rollback",
        }
    }
}

/// The terminal result of an operation, supplied with its generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateOutcome {
    /// The manifest check found an installable update.
    CheckAvailable,
    /// The manifest check found the running version current.
    CheckUpToDate,
    /// The manifest check failed.
    CheckFailed,
    /// The manifest check was cancelled.
    CheckCancelled,
    /// A download was paused with resumable state on disk.
    DownloadPaused,
    /// A download or install was cancelled (including a deferred cancel that
    /// rolled back after the atomic replacement).
    DownloadCancelled,
    /// The update was installed and awaits confirmation/restart.
    DownloadInstalled,
    /// Download, verification, staging, install or health check failed.
    DownloadFailed,
    /// A rollback restored the previous executable.
    RollbackFinished,
    /// A rollback failed and needs attention.
    RollbackFailed,
}

impl UpdateOutcome {
    /// Human-readable outcome name for transition errors.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CheckAvailable => "check_available",
            Self::CheckUpToDate => "check_up_to_date",
            Self::CheckFailed => "check_failed",
            Self::CheckCancelled => "check_cancelled",
            Self::DownloadPaused => "download_paused",
            Self::DownloadCancelled => "download_cancelled",
            Self::DownloadInstalled => "download_installed",
            Self::DownloadFailed => "download_failed",
            Self::RollbackFinished => "rollback_finished",
            Self::RollbackFailed => "rollback_failed",
        }
    }
}

/// Why a state-transition request was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionError {
    /// The callback belongs to an older generation and had no effect.
    StaleGeneration {
        /// Generation currently owned by the machine.
        current: u64,
        /// Generation carried by the stale callback.
        received: u64,
    },
    /// Another operation is already active.
    Busy {
        /// The state blocking the new operation.
        state: UpdateState,
        /// The operation that was refused.
        operation: UpdateOperation,
    },
    /// The operation or outcome is not valid from the current state.
    InvalidTransition {
        /// Current state.
        state: UpdateState,
        /// Refused operation or outcome name.
        event: &'static str,
    },
    /// Cancellation needs a generation that matches the active operation.
    NoActiveOperation {
        /// Current state.
        state: UpdateState,
    },
}

impl fmt::Display for TransitionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StaleGeneration { current, received } => {
                write!(
                    formatter,
                    "stale update callback generation {received}; current is {current}"
                )
            }
            Self::Busy { state, operation } => {
                write!(
                    formatter,
                    "cannot start {} while state is {state}",
                    operation.as_str()
                )
            }
            Self::InvalidTransition { state, event } => {
                write!(
                    formatter,
                    "invalid update transition {event} from state {state}"
                )
            }
            Self::NoActiveOperation { state } => {
                write!(formatter, "no active update operation in state {state}")
            }
        }
    }
}

impl std::error::Error for TransitionError {}

/// The generation-safe updater lifecycle machine.
#[derive(Clone, Debug)]
pub struct UpdateStateMachine {
    state: UpdateState,
    generation: u64,
    active: Option<UpdateOperation>,
}

impl Default for UpdateStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdateStateMachine {
    /// Create a machine in [`UpdateState::Idle`] with generation 0.
    pub fn new() -> Self {
        Self {
            state: UpdateState::Idle,
            generation: 0,
            active: None,
        }
    }

    /// Current lifecycle state.
    pub fn state(&self) -> UpdateState {
        self.state
    }

    /// Generation assigned to the most recently started operation.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether an asynchronous operation is currently active.
    pub fn is_busy(&self) -> bool {
        self.state.is_busy()
    }

    /// The operation currently in flight, if any.
    pub fn active_operation(&self) -> Option<UpdateOperation> {
        self.active
    }

    /// Start `operation`, returning the generation its callbacks must carry.
    ///
    /// Fails without changing state when another operation is active or when
    /// the operation is not valid from the current state.
    pub fn begin(&mut self, operation: UpdateOperation) -> Result<u64, TransitionError> {
        if self.is_busy() {
            return Err(TransitionError::Busy {
                state: self.state,
                operation,
            });
        }
        let allowed = match operation {
            UpdateOperation::Check => matches!(
                self.state,
                UpdateState::Idle
                    | UpdateState::OfferReady
                    | UpdateState::Cancelled
                    | UpdateState::Failed
            ),
            UpdateOperation::Download => matches!(
                self.state,
                UpdateState::Idle
                    | UpdateState::OfferReady
                    | UpdateState::Paused
                    | UpdateState::Cancelled
                    | UpdateState::Failed
            ),
            UpdateOperation::Rollback => matches!(
                self.state,
                UpdateState::Installed | UpdateState::AwaitingHealth | UpdateState::Failed
            ),
        };
        if !allowed {
            return Err(TransitionError::InvalidTransition {
                state: self.state,
                event: operation.as_str(),
            });
        }
        self.generation = self.generation.wrapping_add(1).max(1);
        self.active = Some(operation);
        self.state = match operation {
            UpdateOperation::Check => UpdateState::Checking,
            UpdateOperation::Download => UpdateState::Downloading,
            UpdateOperation::Rollback => UpdateState::RollingBack,
        };
        Ok(self.generation)
    }

    /// Whether `generation` matches the active operation's generation.
    pub fn is_current(&self, generation: u64) -> bool {
        self.active.is_some() && self.generation == generation
    }

    /// Request cancellation for the active operation.
    pub fn request_cancel(&mut self, generation: u64) -> Result<UpdateState, TransitionError> {
        if generation != self.generation || self.active.is_none() {
            return Err(TransitionError::StaleGeneration {
                current: self.generation,
                received: generation,
            });
        }
        match self.state {
            UpdateState::Checking | UpdateState::Downloading => {
                self.state = UpdateState::Cancelling;
                Ok(self.state)
            }
            state => Err(TransitionError::InvalidTransition {
                state,
                event: "cancel",
            }),
        }
    }

    /// Cancel an idle paused download without an active network operation.
    pub fn cancel_paused(&mut self) -> Result<UpdateState, TransitionError> {
        if self.state != UpdateState::Paused {
            return Err(TransitionError::InvalidTransition {
                state: self.state,
                event: "cancel_paused",
            });
        }
        self.state = UpdateState::Cancelled;
        Ok(self.state)
    }

    /// Complete the active operation. Stale generations are rejected without
    /// touching state; an invalid outcome is rejected and leaves the operation
    /// active so the caller can recover explicitly.
    pub fn finish(
        &mut self,
        generation: u64,
        outcome: UpdateOutcome,
    ) -> Result<UpdateState, TransitionError> {
        if generation != self.generation || self.active.is_none() {
            return Err(TransitionError::StaleGeneration {
                current: self.generation,
                received: generation,
            });
        }
        let next = match (self.active, self.state, outcome) {
            (
                Some(UpdateOperation::Check),
                UpdateState::Checking | UpdateState::Cancelling,
                UpdateOutcome::CheckAvailable,
            ) => UpdateState::OfferReady,
            (
                Some(UpdateOperation::Check),
                UpdateState::Checking | UpdateState::Cancelling,
                UpdateOutcome::CheckUpToDate,
            ) => UpdateState::Idle,
            (
                Some(UpdateOperation::Check),
                UpdateState::Checking | UpdateState::Cancelling,
                UpdateOutcome::CheckFailed,
            ) => UpdateState::Failed,
            (
                Some(UpdateOperation::Check),
                UpdateState::Checking | UpdateState::Cancelling,
                UpdateOutcome::CheckCancelled,
            ) => UpdateState::Cancelled,
            (
                Some(UpdateOperation::Download),
                UpdateState::Downloading,
                UpdateOutcome::DownloadPaused,
            ) => UpdateState::Paused,
            (
                Some(UpdateOperation::Download),
                UpdateState::Downloading | UpdateState::Cancelling,
                UpdateOutcome::DownloadCancelled,
            ) => UpdateState::Cancelled,
            (
                Some(UpdateOperation::Download),
                UpdateState::Downloading | UpdateState::Cancelling,
                UpdateOutcome::DownloadInstalled,
            ) => UpdateState::Installed,
            (
                Some(UpdateOperation::Download),
                UpdateState::Downloading | UpdateState::Cancelling,
                UpdateOutcome::DownloadFailed,
            ) => UpdateState::Failed,
            (
                Some(UpdateOperation::Rollback),
                UpdateState::RollingBack,
                UpdateOutcome::RollbackFinished,
            ) => UpdateState::Idle,
            (
                Some(UpdateOperation::Rollback),
                UpdateState::RollingBack,
                UpdateOutcome::RollbackFailed,
            ) => UpdateState::Failed,
            (Some(operation), state, outcome) => {
                let _ = operation;
                return Err(TransitionError::InvalidTransition {
                    state,
                    event: outcome.as_str(),
                });
            }
            (None, state, _) => {
                return Err(TransitionError::NoActiveOperation { state });
            }
        };
        self.state = next;
        self.active = None;
        Ok(next)
    }

    /// Adopt a trial launch of an installed update at process start-up.
    pub fn adopt_trial(&mut self) -> Result<UpdateState, TransitionError> {
        match self.state {
            UpdateState::Idle | UpdateState::Installed => {
                self.state = UpdateState::AwaitingHealth;
                self.active = None;
                Ok(self.state)
            }
            state => Err(TransitionError::InvalidTransition {
                state,
                event: "adopt_trial",
            }),
        }
    }

    /// Confirm a healthy trial launch.
    pub fn health_confirmed(&mut self) -> Result<UpdateState, TransitionError> {
        if self.state != UpdateState::AwaitingHealth {
            return Err(TransitionError::InvalidTransition {
                state: self.state,
                event: "health_confirmed",
            });
        }
        self.state = UpdateState::Idle;
        Ok(self.state)
    }

    /// Record that a failed trial health check rolled back the installation.
    pub fn health_failed(&mut self) -> Result<UpdateState, TransitionError> {
        if self.state != UpdateState::AwaitingHealth {
            return Err(TransitionError::InvalidTransition {
                state: self.state,
                event: "health_failed",
            });
        }
        self.state = UpdateState::Failed;
        Ok(self.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn full_check_pause_resume_install_and_rollback_lifecycle() {
        let mut machine = UpdateStateMachine::new();
        let check = machine.begin(UpdateOperation::Check).unwrap();
        assert!(machine.is_busy());
        assert!(matches!(
            machine.begin(UpdateOperation::Download),
            Err(TransitionError::Busy { .. })
        ));
        assert_eq!(
            machine.finish(check, UpdateOutcome::CheckUpToDate).unwrap(),
            UpdateState::Idle
        );

        let check = machine.begin(UpdateOperation::Check).unwrap();
        assert_eq!(
            machine
                .finish(check, UpdateOutcome::CheckAvailable)
                .unwrap(),
            UpdateState::OfferReady
        );
        let download = machine.begin(UpdateOperation::Download).unwrap();
        assert_eq!(
            machine
                .finish(download, UpdateOutcome::DownloadPaused)
                .unwrap(),
            UpdateState::Paused
        );
        assert!(!machine.is_busy());
        let resumed = machine.begin(UpdateOperation::Download).unwrap();
        assert!(resumed > download, "resume starts a new generation");
        assert_eq!(
            machine
                .finish(resumed, UpdateOutcome::DownloadInstalled)
                .unwrap(),
            UpdateState::Installed
        );
        let rollback = machine.begin(UpdateOperation::Rollback).unwrap();
        assert_eq!(
            machine
                .finish(rollback, UpdateOutcome::RollbackFinished)
                .unwrap(),
            UpdateState::Idle
        );
    }

    #[test]
    fn stale_generations_are_rejected_without_mutating_state() {
        let mut machine = UpdateStateMachine::new();
        let first = machine.begin(UpdateOperation::Check).unwrap();
        let second = machine.begin(UpdateOperation::Check).unwrap_err();
        assert!(matches!(second, TransitionError::Busy { .. }));
        // Complete the first check, then start a download with a newer generation.
        machine
            .finish(first, UpdateOutcome::CheckAvailable)
            .unwrap();
        let download = machine.begin(UpdateOperation::Download).unwrap();
        assert_ne!(download, first);
        // A late callback from the first generation must not complete the download.
        assert_eq!(
            machine.finish(first, UpdateOutcome::DownloadInstalled),
            Err(TransitionError::StaleGeneration {
                current: download,
                received: first
            })
        );
        assert_eq!(machine.state(), UpdateState::Downloading);
        assert_eq!(
            machine
                .finish(download, UpdateOutcome::DownloadInstalled)
                .unwrap(),
            UpdateState::Installed
        );
        assert_eq!(
            machine.finish(download, UpdateOutcome::DownloadInstalled),
            Err(TransitionError::StaleGeneration {
                current: download,
                received: download
            })
        );
    }

    #[test]
    fn cancellation_only_applies_to_an_active_operation_and_can_be_retried() {
        let mut machine = UpdateStateMachine::new();
        assert!(matches!(
            machine.request_cancel(0),
            Err(TransitionError::StaleGeneration { .. })
        ));
        let check = machine.begin(UpdateOperation::Check).unwrap();
        assert_eq!(
            machine.request_cancel(check).unwrap(),
            UpdateState::Cancelling
        );
        assert_eq!(
            machine
                .finish(check, UpdateOutcome::CheckCancelled)
                .unwrap(),
            UpdateState::Cancelled
        );
        let download = machine.begin(UpdateOperation::Download).unwrap();
        assert_eq!(
            machine.request_cancel(download).unwrap(),
            UpdateState::Cancelling
        );
        // A deferred cancel that finished installing still reports Cancelled
        // only when the caller rolled back; DownloadInstalled is allowed from
        // Cancelling for an already-committed replacement.
        assert_eq!(
            machine
                .finish(download, UpdateOutcome::DownloadInstalled)
                .unwrap(),
            UpdateState::Installed
        );
        assert!(matches!(
            machine.cancel_paused(),
            Err(TransitionError::InvalidTransition { .. })
        ));
    }

    #[test]
    fn invalid_outcomes_leave_the_operation_active() {
        let mut machine = UpdateStateMachine::new();
        let check = machine.begin(UpdateOperation::Check).unwrap();
        assert!(matches!(
            machine.finish(check, UpdateOutcome::DownloadInstalled),
            Err(TransitionError::InvalidTransition { .. })
        ));
        assert_eq!(machine.state(), UpdateState::Checking);
        assert!(machine.is_current(check));
        assert_eq!(
            machine.finish(check, UpdateOutcome::CheckFailed).unwrap(),
            UpdateState::Failed
        );
        assert!(!machine.is_current(check));
    }

    #[test]
    fn trial_health_transitions_are_explicit() {
        let mut machine = UpdateStateMachine::new();
        assert_eq!(machine.adopt_trial().unwrap(), UpdateState::AwaitingHealth);
        assert!(matches!(
            machine.begin(UpdateOperation::Download),
            Err(TransitionError::Busy { .. }) | Err(TransitionError::InvalidTransition { .. })
        ));
        let rollback = machine.begin(UpdateOperation::Rollback).unwrap();
        assert_eq!(machine.state(), UpdateState::RollingBack);
        assert_eq!(
            machine
                .finish(rollback, UpdateOutcome::RollbackFailed)
                .unwrap(),
            UpdateState::Failed
        );
        let mut healthy = UpdateStateMachine::new();
        healthy.adopt_trial().unwrap();
        assert_eq!(healthy.health_confirmed().unwrap(), UpdateState::Idle);
        let mut failed = UpdateStateMachine::new();
        failed.adopt_trial().unwrap();
        assert_eq!(failed.health_failed().unwrap(), UpdateState::Failed);
    }

    #[test]
    fn concurrent_begins_admit_exactly_one_operation() {
        let machine = Arc::new(Mutex::new(UpdateStateMachine::new()));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let machine = Arc::clone(&machine);
            handles.push(std::thread::spawn(move || {
                machine
                    .lock()
                    .expect("machine lock")
                    .begin(UpdateOperation::Download)
                    .is_ok()
            }));
        }
        let successes = handles
            .into_iter()
            .map(|handle| handle.join().expect("thread join"))
            .filter(|started| *started)
            .count();
        assert_eq!(successes, 1);
        let machine = machine.lock().expect("machine lock");
        assert_eq!(machine.state(), UpdateState::Downloading);
        assert_eq!(machine.generation(), 1);
    }
}
