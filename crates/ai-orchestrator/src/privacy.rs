//! Execution modes and the privacy gate - the `LOCAL DATA NEVER LEAVES THIS
//! DEVICE` contract of `AUDIT/AI_PROVIDER_ARCHITECTURE.md` section 9.
//!
//! The gate runs before a credential is retrieved, before an adapter opens a
//! subtitle, audio, or image file, and before a socket or a local provider
//! process is started. A denial is a typed result naming the reason and the
//! destination, never a timeout.
//!
//! Two tiers live here, and they are deliberately separable:
//!
//! - [`classify_destination`] and [`location_agrees`] are pure functions over
//!   configuration: they decide what a destination *is* and whether a
//!   provider's declared location can agree with its endpoint. They run at
//!   registration time.
//! - [`PrivacyGate::authorize`] decides whether one request may use one
//!   candidate. It is pure over its inputs so it can be reasoned about and
//!   tested without I/O.
//!
//! What is *not* here yet: the transport that pins a resolved address to
//! loopback for the connection, and the redirect re-gating that follows from
//! it. Both need the network layer, and both are named as follow-ups.
//!
//! One more rule is stated here so it cannot drift: **offline is a rule about
//! destinations, not about modes.** It refuses a destination that leaves the
//! machine and allows an in-process adapter or a verified loopback one, so a
//! local model keeps working with the switch on.

use std::fmt;

/// How the application is allowed to run AI work.
///
/// The mode is an application setting, never a label inferred from an
/// endpoint: a remote endpoint does not make the mode cloud, and a loopback
/// endpoint does not make it local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionMode {
    /// Models run on the user's hardware. No AI task path opens an external
    /// connection: every remote destination is blocked, including a redirect
    /// to one.
    LocalOnly,
    /// The user supplies and authorizes their own cloud credentials. Local AI
    /// providers are not candidates for AI tasks unless explicitly requested.
    CloudOnly,
    /// Local models do the default work; cloud models are used only for task
    /// categories the user enabled, and only where the gate approves.
    Hybrid,
}

/// The kind of AI work a request performs. Each category carries its own
/// cloud opt-in: no category inherits another's consent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TaskCategory {
    SpeechRecognition,
    Translation,
    Ocr,
    TextGeneration,
    TextToSpeech,
    Embedding,
}

/// What a request would put on the wire. A provider is approved per class;
/// derived text is not an exception, because a paraphrase still discloses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataClass {
    SubtitleText,
    Audio,
    Image,
    DerivedText,
    ProviderMetadata,
}

/// Where a provider's inference actually happens.
///
/// The value is constrained by the adapter and the endpoint together: a user
/// cannot mark a remote endpoint as loopback by editing configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderLocation {
    /// A child process or an FFI call on this machine.
    LocalProcess,
    /// A local server, on a destination verified to be loopback.
    Loopback,
    /// A remote service.
    Remote,
}

/// A destination classified before any socket is opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    /// No network destination at all: an in-process or FFI adapter.
    InProcess,
    /// A literal loopback address, or `localhost` once the transport has
    /// resolved and pinned it to loopback.
    Loopback { host: String },
    /// A wildcard address. It is not a client destination and is refused.
    Wildcard { host: String },
    /// A remote endpoint: any host that is not a loopback literal and not a
    /// wildcard. Whether a remote hostname is *used as* loopback is a question
    /// about the provider's declared location, not about the host, and it is
    /// answered in [`PrivacyGate::authorize`].
    Remote { host: String },
    /// An endpoint that could not be understood.
    ///
    /// **This is deliberately treated as remote.** A malformed, unusual or
    /// unknown destination must fail closed: an endpoint spelled with an
    /// uppercase scheme, an unsupported scheme or an unparseable authority is
    /// refused in local-only mode rather than assumed to be on this machine.
    /// Assuming local is how a gate becomes decoration.
    Unknown { endpoint: String },
}

impl fmt::Display for Destination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Destination::InProcess => write!(f, "in-process"),
            Destination::Loopback { host } => write!(f, "loopback {host}"),
            Destination::Wildcard { host } => write!(f, "wildcard {host}"),
            Destination::Remote { host } => write!(f, "remote {host}"),
            Destination::Unknown { endpoint } => write!(f, "unrecognised endpoint {endpoint}"),
        }
    }
}

/// Why a request may not use a candidate.
///
/// Every variant names the destination or the category it refused, so the
/// caller can show the user what was blocked and why.
#[derive(Clone, Debug, thiserror::Error, PartialEq, Eq)]
pub enum PrivacyDenial {
    /// The mode forbids a remote destination on an AI task path.
    #[error("mode {mode:?} forbids the remote destination {destination}")]
    ModeForbidsRemote {
        mode: ExecutionMode,
        destination: String,
    },

    /// A wildcard address was offered as a client destination.
    #[error("wildcard address {host} is not a client destination")]
    WildcardDestination { host: String },

    /// A hostname was offered as a loopback destination without verification.
    ///
    /// Only a literal loopback address (`127.0.0.1` / `[::1]`) or a name the
    /// transport has resolved and pinned to loopback is accepted. A DNS name
    /// such as `localhost` might resolve elsewhere, so it is refused and the
    /// user is pointed at the accepted literal forms.
    #[error(
        "hostname {host} is not a verified loopback destination; use a literal loopback address such as 127.0.0.1 or [::1]"
    )]
    UnverifiedHostname { host: String },

    /// The category has not opted in to cloud use.
    #[error("category {category:?} has not opted in to cloud use")]
    CategoryCloudDisabled { category: TaskCategory },

    /// The provider's first-use disclosure for this account and policy
    /// version has not been acknowledged.
    #[error("provider {provider} has no acknowledged data-handling disclosure")]
    PolicyNotAcknowledged { provider: String },

    /// The request carries a data class the provider is not approved for.
    #[error("provider {provider} is not approved for data class {data_class:?}")]
    DataClassNotApproved {
        provider: String,
        data_class: DataClass,
    },

    /// The offline switch denies a destination that leaves the machine.
    ///
    /// In-process inference and a verified loopback destination answer on
    /// this machine, so offline allows them: the switch refuses outbound
    /// requests, not local work.
    #[error("offline: the destination {destination} leaves this machine")]
    Offline { destination: String },

    /// The provider's declared location cannot hold its endpoint.
    #[error("provider declared {declared:?} but its destination is {destination}")]
    LocationMismatch {
        declared: ProviderLocation,
        destination: String,
    },
}

/// The non-secret profile of one provider, as registered by the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderProfile {
    /// Stable local identifier. Never a key or a user name.
    pub id: String,
    /// Where inference happens, constrained by the adapter.
    pub location: ProviderLocation,
    /// Canonical base URL, or `None` for an in-process or FFI adapter.
    pub endpoint: Option<String>,
    /// The data classes this provider may be given.
    pub approved_data_classes: Vec<DataClass>,
}

impl ProviderProfile {
    /// A profile for an in-process or FFI provider.
    pub fn local_process(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            location: ProviderLocation::LocalProcess,
            endpoint: None,
            approved_data_classes: vec![
                DataClass::SubtitleText,
                DataClass::Audio,
                DataClass::Image,
                DataClass::DerivedText,
            ],
        }
    }

    /// A profile for a local server on a verified loopback endpoint.
    pub fn loopback(id: impl Into<String>, endpoint: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            location: ProviderLocation::Loopback,
            endpoint: Some(endpoint.into()),
            approved_data_classes: vec![
                DataClass::SubtitleText,
                DataClass::Audio,
                DataClass::Image,
                DataClass::DerivedText,
            ],
        }
    }

    /// A profile for a remote provider that handles text.
    ///
    /// The approval list is user configuration: it says what this provider is
    /// allowed to see, and the gate never widens it. A remote audio, image, or
    /// embedding provider is configured with its own list.
    pub fn remote(id: impl Into<String>, endpoint: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            location: ProviderLocation::Remote,
            endpoint: Some(endpoint.into()),
            approved_data_classes: vec![
                DataClass::SubtitleText,
                DataClass::DerivedText,
                DataClass::ProviderMetadata,
            ],
        }
    }
}

/// What one request would send, as references and metadata.
///
/// The request never carries bytes: an adapter may materialize a file only
/// after the gate has approved the candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestIntent {
    pub category: TaskCategory,
    pub data_classes: Vec<DataClass>,
    /// True when the user picked this candidate themselves, rather than the
    /// router offering it as a fallback.
    pub explicitly_requested: bool,
}

/// Everything the gate weighs for one request against one candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateInputs<'a> {
    pub mode: ExecutionMode,
    /// The application-wide offline switch.
    pub offline: bool,
    /// Whether this task category may use cloud providers at all.
    pub category_allows_cloud: bool,
    /// Whether the provider's data-handling disclosure was acknowledged for
    /// the current account and policy version.
    pub policy_acknowledged: bool,
    /// The host the transport resolved and pinned to loopback for this
    /// connection, or `None` when no host was verified.
    ///
    /// The field names a host rather than a mode: a verification pin holds
    /// for the host it was made against, so one provider's verification can
    /// never promote another provider's hostname, and a single policy-wide
    /// boolean cannot turn a remote endpoint local for every candidate at
    /// once.
    pub verified_loopback_host: Option<&'a str>,
    pub intent: &'a RequestIntent,
}

/// The gate. It holds no state of its own: every input arrives with the
/// request, so a decision can be replayed and audited.
pub struct PrivacyGate;

impl PrivacyGate {
    /// Decide whether `profile` may serve `inputs.intent`, and return the
    /// classified destination the transport must use.
    ///
    /// A denial never depends on the caller: the same inputs always refuse the
    /// same candidate, so a fallback list cannot talk the gate into a route
    /// it refused for the original candidate.
    pub fn authorize(
        profile: &ProviderProfile,
        inputs: &GateInputs<'_>,
    ) -> Result<Destination, PrivacyDenial> {
        let destination =
            classify_destination(profile.endpoint.as_deref(), inputs.verified_loopback_host);

        // A provider declared loopback whose endpoint is a remote hostname is
        // loopback only once the transport has resolved and pinned it there.
        // The gate trusts that verification and nothing else: a hostname is
        // not loopback because it contains "local", and a remote endpoint is
        // not loopback because the configuration says so.
        let destination = match (profile.location, &destination) {
            (ProviderLocation::Loopback, Destination::Remote { host }) => {
                // The pin names one host and nothing else: a verification for
                // this request's own host promotes this request's destination,
                // and any other hostname is still remote.
                if inputs.verified_loopback_host == Some(host.as_str()) {
                    Destination::Loopback { host: host.clone() }
                } else {
                    return Err(PrivacyDenial::UnverifiedHostname { host: host.clone() });
                }
            }
            _ => destination,
        };

        // The declared location and the endpoint must agree; a remote
        // endpoint registered as loopback is a configuration error, not a
        // routing decision.
        location_agrees(profile, &destination)?;

        // Offline refuses what leaves the machine. In-process inference and a
        // verified loopback server answer on this machine, so offline allows
        // them: the switch's job is to stop outbound requests, not to disable
        // a local model. A wildcard never reaches this line, because it is
        // already a location mismatch above.
        if inputs.offline && !destination.stays_on_this_machine() {
            return Err(PrivacyDenial::Offline {
                destination: destination.to_string(),
            });
        }

        match inputs.mode {
            ExecutionMode::LocalOnly => {
                if destination.is_remote() {
                    return Err(PrivacyDenial::ModeForbidsRemote {
                        mode: inputs.mode,
                        destination: destination.to_string(),
                    });
                }
            }
            ExecutionMode::CloudOnly => {
                if destination.is_local() && !inputs.intent.explicitly_requested {
                    // Local providers are not fallback candidates for AI
                    // tasks in cloud mode; an explicit pick still works.
                    return Err(PrivacyDenial::ModeForbidsRemote {
                        mode: inputs.mode,
                        destination: destination.to_string(),
                    });
                }
                if destination.is_remote() {
                    // Cloud-only mode is not an override of the category's
                    // consent: a category that has not opted in to cloud does
                    // not get cloud because the mode is cloud-only.
                    if !inputs.category_allows_cloud {
                        return Err(PrivacyDenial::CategoryCloudDisabled {
                            category: inputs.intent.category,
                        });
                    }
                    if !inputs.policy_acknowledged {
                        return Err(PrivacyDenial::PolicyNotAcknowledged {
                            provider: profile.id.clone(),
                        });
                    }
                }
            }
            ExecutionMode::Hybrid => {
                if destination.is_remote() {
                    if !inputs.category_allows_cloud {
                        return Err(PrivacyDenial::CategoryCloudDisabled {
                            category: inputs.intent.category,
                        });
                    }
                    if !inputs.policy_acknowledged {
                        return Err(PrivacyDenial::PolicyNotAcknowledged {
                            provider: profile.id.clone(),
                        });
                    }
                }
            }
        }

        for data_class in &inputs.intent.data_classes {
            if *data_class == DataClass::ProviderMetadata {
                continue;
            }
            if !profile.approved_data_classes.contains(data_class) {
                return Err(PrivacyDenial::DataClassNotApproved {
                    provider: profile.id.clone(),
                    data_class: *data_class,
                });
            }
        }

        Ok(destination)
    }
}

impl Destination {
    /// True when the destination leaves the machine.
    ///
    /// An unrecognised endpoint counts as remote: it is refused rather than
    /// assumed local.
    pub fn is_remote(&self) -> bool {
        matches!(
            self,
            Destination::Remote { .. } | Destination::Unknown { .. }
        )
    }

    /// True when inference happens on this machine.
    pub fn is_local(&self) -> bool {
        matches!(
            self,
            Destination::InProcess | Destination::Loopback { .. } | Destination::Wildcard { .. }
        )
    }

    /// True when the destination answers on this machine: an in-process or
    /// FFI adapter, or a destination verified to be loopback.
    ///
    /// This is the offline switch's rule. A remote hostname answers elsewhere,
    /// and an endpoint nobody could classify is refused rather than assumed
    /// local, so neither of them keeps the switch satisfied.
    pub fn stays_on_this_machine(&self) -> bool {
        matches!(self, Destination::InProcess | Destination::Loopback { .. })
    }
}

/// Classify the endpoint of a provider before any socket exists.
///
/// Classification reads the endpoint and the one host the transport pinned.
/// A hostname is remote: whether it may stand in for loopback is decided
/// against the transport's verification of *that host* for *this
/// connection*, and against the provider's declared location in
/// [`PrivacyGate::authorize`].
///
/// An endpoint whose scheme is not http or https is never assumed to be an
/// in-process adapter: it is a destination this gate could not follow, and a
/// destination nobody could follow is refused rather than assumed local.
pub fn classify_destination(endpoint: Option<&str>, verified_host: Option<&str>) -> Destination {
    let Some(endpoint) = endpoint else {
        return Destination::InProcess;
    };
    if let Some((scheme, _)) = endpoint.split_once("://") {
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return Destination::Unknown {
                endpoint: endpoint.to_string(),
            };
        }
    }
    let Some(host) = endpoint_host(endpoint) else {
        // A path, a unix socket, or an authority with no host in it: the
        // adapter runs on this machine.
        return Destination::InProcess;
    };

    if is_loopback_literal(&host) {
        return Destination::Loopback { host };
    }
    if is_wildcard(&host) {
        return Destination::Wildcard { host };
    }
    // A name - `localhost`, `whisper.local`, anything else - is loopback only
    // once the transport has resolved and pinned *this* host for this
    // connection. The gate takes that verification and nothing else, and it
    // does not travel to another host.
    if verified_host == Some(host.as_str()) {
        return Destination::Loopback { host };
    }
    Destination::Remote { host }
}

/// The declared location and the classified destination must agree.
///
/// This is what stops a remote endpoint from being registered as loopback:
/// the location field is not the user's to set freely, it is checked against
/// the endpoint. A hostname endpoint has already been promoted or refused by
/// [`PrivacyGate::authorize`] before this runs.
pub fn location_agrees(
    profile: &ProviderProfile,
    destination: &Destination,
) -> Result<(), PrivacyDenial> {
    match (profile.location, destination) {
        (ProviderLocation::LocalProcess, Destination::InProcess) => Ok(()),
        (ProviderLocation::Loopback, Destination::Loopback { .. }) => Ok(()),
        (ProviderLocation::Remote, Destination::Remote { .. }) => Ok(()),
        (ProviderLocation::Loopback, Destination::Wildcard { host }) => {
            Err(PrivacyDenial::WildcardDestination { host: host.clone() })
        }
        // A remote provider with no endpoint, or one nobody could parse, is a
        // misconfiguration: there is nothing to check, so it is refused.
        // Accepting "remote but local-looking" is how a gate is talked out of
        // its own decision.
        (location, destination) => Err(PrivacyDenial::LocationMismatch {
            declared: location,
            destination: destination.to_string(),
        }),
    }
}

/// The host of an endpoint, without scheme, port, or brackets.
///
/// Returns `None` when there is no host to speak of: a local adapter's
/// endpoint is a path or absent, not a URL.
fn endpoint_host(endpoint: &str) -> Option<String> {
    let after_scheme = match endpoint.split_once("://") {
        Some((scheme, rest)) => {
            // The scheme is matched case-insensitively: a gate that only
            // understands lowercase is a gate an uppercase URL walks through.
            let scheme = scheme.to_ascii_lowercase();
            if scheme != "http" && scheme != "https" {
                return None;
            }
            rest
        }
        None => endpoint,
    };
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    // Userinfo is not part of a destination; drop it.
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    if authority.is_empty() {
        return None;
    }
    // A bracketed IPv6 literal, with an optional port after the bracket.
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = &rest[..end];
        return if host.is_empty() {
            None
        } else {
            Some(host.to_string())
        };
    }
    // A trailing ":port" is not part of the host; an unbracketed IPv6 literal
    // keeps its own colons.
    let host = match authority.rsplit_once(':') {
        Some((host, port))
            if !port.is_empty()
                && port.chars().all(|c| c.is_ascii_digit())
                && !host.contains(':') =>
        {
            host
        }
        _ => authority,
    };
    if host.is_empty() {
        return None;
    }
    Some(host.to_string())
}

/// A literal loopback address: `127.0.0.0/8` or `::1`.
///
/// Parsed as an address, not as a string prefix: `127.` followed by anything
/// is not an address, and only a real one is loopback.
fn is_loopback_literal(host: &str) -> bool {
    match host.parse::<std::net::IpAddr>() {
        Ok(address) => address.is_loopback(),
        Err(_) => false,
    }
}

/// A wildcard address is not a client destination.
fn is_wildcard(host: &str) -> bool {
    match host.parse::<std::net::IpAddr>() {
        Ok(address) => address.is_unspecified(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote_inputs<'a>(intent: &'a RequestIntent) -> GateInputs<'a> {
        GateInputs {
            mode: ExecutionMode::Hybrid,
            offline: false,
            category_allows_cloud: true,
            policy_acknowledged: true,
            verified_loopback_host: None,
            intent,
        }
    }

    fn translation_intent() -> RequestIntent {
        RequestIntent {
            category: TaskCategory::Translation,
            data_classes: vec![DataClass::SubtitleText],
            explicitly_requested: false,
        }
    }

    #[test]
    fn local_only_blocks_every_remote_destination() {
        let profile = ProviderProfile::remote("openai", "https://api.openai.com/v1");
        let intent = translation_intent();
        let inputs = GateInputs {
            mode: ExecutionMode::LocalOnly,
            ..remote_inputs(&intent)
        };

        let denial = PrivacyGate::authorize(&profile, &inputs).unwrap_err();
        assert_eq!(
            denial,
            PrivacyDenial::ModeForbidsRemote {
                mode: ExecutionMode::LocalOnly,
                destination: "remote api.openai.com".to_string(),
            }
        );
    }

    #[test]
    fn local_only_allows_a_local_process_and_verified_loopback() {
        let intent = translation_intent();
        let inputs = GateInputs {
            mode: ExecutionMode::LocalOnly,
            ..remote_inputs(&intent)
        };

        let local = PrivacyGate::authorize(&ProviderProfile::local_process("llama-cpp"), &inputs)
            .expect("a local process runs in local-only mode");
        assert_eq!(local, Destination::InProcess);

        let loopback = PrivacyGate::authorize(
            &ProviderProfile::loopback("ollama", "http://127.0.0.1:11434"),
            &inputs,
        )
        .expect("a literal loopback endpoint runs in local-only mode");
        assert_eq!(
            loopback,
            Destination::Loopback {
                host: "127.0.0.1".to_string()
            }
        );
    }

    #[test]
    fn hybrid_denies_a_remote_category_that_has_not_opted_in() {
        let profile = ProviderProfile::remote("openai", "https://api.openai.com/v1");
        let intent = translation_intent();
        let inputs = GateInputs {
            category_allows_cloud: false,
            ..remote_inputs(&intent)
        };

        assert_eq!(
            PrivacyGate::authorize(&profile, &inputs).unwrap_err(),
            PrivacyDenial::CategoryCloudDisabled {
                category: TaskCategory::Translation
            }
        );
    }

    #[test]
    fn hybrid_allows_an_opted_in_acknowledged_remote_route() {
        let profile = ProviderProfile::remote("openai", "https://api.openai.com/v1");
        let intent = translation_intent();
        let inputs = remote_inputs(&intent);

        let destination = PrivacyGate::authorize(&profile, &inputs)
            .expect("an opted-in, acknowledged remote route is allowed");
        assert_eq!(
            destination,
            Destination::Remote {
                host: "api.openai.com".to_string()
            }
        );
    }

    #[test]
    fn a_remote_route_needs_the_disclosure_acknowledged() {
        let profile = ProviderProfile::remote("openai", "https://api.openai.com/v1");
        let intent = translation_intent();
        let inputs = GateInputs {
            policy_acknowledged: false,
            ..remote_inputs(&intent)
        };

        assert_eq!(
            PrivacyGate::authorize(&profile, &inputs).unwrap_err(),
            PrivacyDenial::PolicyNotAcknowledged {
                provider: "openai".to_string()
            }
        );
    }

    #[test]
    fn a_wildcard_address_is_not_a_client_destination() {
        let profile = ProviderProfile::loopback("server", "http://0.0.0.0:8080");
        let intent = translation_intent();
        let inputs = GateInputs {
            mode: ExecutionMode::LocalOnly,
            ..remote_inputs(&intent)
        };

        assert_eq!(
            PrivacyGate::authorize(&profile, &inputs).unwrap_err(),
            PrivacyDenial::WildcardDestination {
                host: "0.0.0.0".to_string()
            }
        );
    }

    #[test]
    fn a_custom_hostname_is_not_loopback_until_verified() {
        let profile = ProviderProfile::loopback("server", "http://whisper.local:8080");
        let intent = translation_intent();
        let inputs = GateInputs {
            mode: ExecutionMode::LocalOnly,
            ..remote_inputs(&intent)
        };
        assert_eq!(
            PrivacyGate::authorize(&profile, &inputs).unwrap_err(),
            PrivacyDenial::UnverifiedHostname {
                host: "whisper.local".to_string()
            }
        );

        let verified = GateInputs {
            verified_loopback_host: Some("whisper.local"),
            ..inputs
        };
        assert_eq!(
            PrivacyGate::authorize(&profile, &verified).unwrap(),
            Destination::Loopback {
                host: "whisper.local".to_string()
            }
        );
    }

    #[test]
    fn a_remote_endpoint_cannot_be_registered_as_loopback() {
        let mut profile = ProviderProfile::remote("sneaky", "https://api.example.com/v1");
        profile.location = ProviderLocation::Loopback;

        let intent = translation_intent();
        let inputs = remote_inputs(&intent);
        // The configuration says loopback; the endpoint says otherwise, and
        // the transport has verified nothing, so the refusal names the host.
        assert_eq!(
            PrivacyGate::authorize(&profile, &inputs).unwrap_err(),
            PrivacyDenial::UnverifiedHostname {
                host: "api.example.com".to_string()
            }
        );
    }

    #[test]
    fn the_offline_switch_denies_every_destination_that_leaves_the_machine() {
        let profile = ProviderProfile::remote("openai", "https://api.openai.com/v1");
        let intent = translation_intent();
        let inputs = GateInputs {
            offline: true,
            ..remote_inputs(&intent)
        };
        assert_eq!(
            PrivacyGate::authorize(&profile, &inputs).unwrap_err(),
            PrivacyDenial::Offline {
                destination: "remote api.openai.com".to_string()
            }
        );

        let local = GateInputs {
            offline: true,
            mode: ExecutionMode::LocalOnly,
            intent: &intent,
            category_allows_cloud: false,
            policy_acknowledged: false,
            verified_loopback_host: None,
        };
        assert_eq!(
            PrivacyGate::authorize(&ProviderProfile::local_process("llama-cpp"), &local).unwrap(),
            Destination::InProcess
        );
    }

    #[test]
    fn offline_keeps_local_work_and_refuses_every_remote_shape() {
        let intent = translation_intent();
        let offline = GateInputs {
            offline: true,
            mode: ExecutionMode::LocalOnly,
            intent: &intent,
            category_allows_cloud: false,
            policy_acknowledged: false,
            verified_loopback_host: None,
        };

        // An in-process model, an IPv4 loopback literal and a bracketed IPv6
        // loopback literal all answer on this machine, so offline allows them.
        for endpoint in [
            None,
            Some("http://127.0.0.1:8080/v1"),
            Some("http://[::1]:8080/v1"),
        ] {
            let profile = match endpoint {
                None => ProviderProfile::local_process("llama-cpp"),
                Some(endpoint) => ProviderProfile::loopback("local", endpoint),
            };
            assert!(
                PrivacyGate::authorize(&profile, &offline).is_ok(),
                "{endpoint:?} answers on this machine"
            );
        }

        // `localhost` is a name: offline refuses it until the transport has
        // resolved and pinned it, because a name that resolves elsewhere is
        // not the machine.
        let localhost = ProviderProfile::loopback("local", "http://localhost:11434");
        assert_eq!(
            PrivacyGate::authorize(&localhost, &offline).unwrap_err(),
            PrivacyDenial::UnverifiedHostname {
                host: "localhost".to_string()
            }
        );
        let verified = GateInputs {
            verified_loopback_host: Some("localhost"),
            ..offline
        };
        assert_eq!(
            PrivacyGate::authorize(&localhost, &verified).unwrap(),
            Destination::Loopback {
                host: "localhost".to_string()
            }
        );

        // A wildcard, an unsupported scheme, a malformed authority and a
        // remote hostname all leave the machine or cannot be placed on it, so
        // offline refuses every one of them. Two of them are refused earlier
        // still - a wildcard and a location mismatch fail `location_agrees` -
        // which is the same refusal by a nearer rule.
        for endpoint in [
            "http://0.0.0.0:8080/v1",
            "http://api.example.invalid/v1",
            "ftp://127.0.0.1/v1",
            "http://user@api.example.invalid:8080/v1",
        ] {
            let profile = ProviderProfile::loopback("local", endpoint);
            assert!(
                PrivacyGate::authorize(&profile, &offline).is_err(),
                "offline must refuse {endpoint}"
            );
        }
    }

    /// Regression test for D-086: a Loopback-declared provider whose endpoint is
    /// a DNS name (`localhost`) is refused because the transport has not
    /// resolved and pinned it to loopback. The refusal names the accepted
    /// literal forms so the user can correct the endpoint. This keeps the gate
    /// failing closed: `127.0.0.1` and `[::1]` are still accepted as literals.
    #[test]
    fn a_loopback_profile_by_dns_name_is_refused_naming_literal_forms() {
        let profile = ProviderProfile::loopback("ollama", "http://localhost:11434");
        let intent = translation_intent();
        let inputs = GateInputs {
            mode: ExecutionMode::LocalOnly,
            offline: true,
            ..remote_inputs(&intent)
        };

        let denial = PrivacyGate::authorize(&profile, &inputs).unwrap_err();
        assert!(
            matches!(
                denial,
                PrivacyDenial::UnverifiedHostname { ref host } if host == "localhost"
            ),
            "expected UnverifiedHostname for localhost, got {denial:?}"
        );

        let message = denial.to_string();
        assert!(
            message.contains("127.0.0.1"),
            "message must name the IPv4 literal form: {message}"
        );
        assert!(
            message.contains("[::1]"),
            "message must name the IPv6 literal form: {message}"
        );
    }

    #[test]
    fn cloud_only_does_not_offer_local_providers_as_fallbacks() {
        let not_requested = RequestIntent {
            explicitly_requested: false,
            ..translation_intent()
        };
        let inputs = GateInputs {
            mode: ExecutionMode::CloudOnly,
            ..remote_inputs(&not_requested)
        };
        assert!(
            PrivacyGate::authorize(&ProviderProfile::local_process("llama-cpp"), &inputs).is_err()
        );

        let requested = RequestIntent {
            explicitly_requested: true,
            ..translation_intent()
        };
        let inputs = GateInputs {
            mode: ExecutionMode::CloudOnly,
            ..remote_inputs(&requested)
        };
        assert_eq!(
            PrivacyGate::authorize(&ProviderProfile::local_process("llama-cpp"), &inputs).unwrap(),
            Destination::InProcess
        );
    }

    #[test]
    fn a_provider_must_be_approved_for_the_data_it_would_carry() {
        let mut profile = ProviderProfile::remote("text-only", "https://api.example.com/v1");
        profile.approved_data_classes = vec![DataClass::ProviderMetadata];
        let intent = RequestIntent {
            category: TaskCategory::Translation,
            data_classes: vec![DataClass::SubtitleText],
            explicitly_requested: false,
        };
        let inputs = remote_inputs(&intent);

        assert_eq!(
            PrivacyGate::authorize(&profile, &inputs).unwrap_err(),
            PrivacyDenial::DataClassNotApproved {
                provider: "text-only".to_string(),
                data_class: DataClass::SubtitleText,
            }
        );
    }

    #[test]
    fn an_unrecognised_or_malformed_endpoint_is_never_assumed_local() {
        // Every shape below is a destination the gate could not verify on
        // this machine, so it is refused rather than assumed local: the
        // classifier answers Unknown or the promotion is refused, and a
        // remote location with any of them fails location_agrees.
        for endpoint in [
            // A scheme spelled in mixed case still names a transport.
            "HtTp://api.example.com/v1",
            "HTTPS://api.example.com/v1",
            // A malformed port is not a port, so the authority is not one
            // either.
            "http://api.example.com:notaport/v1",
            "http://api.example.com:/v1",
            // User information in front of a remote host does not make the
            // host local.
            "http://user:password@api.example.com/v1",
            // A trailing dot is still the same remote host, not a local one.
            "http://api.example.com./v1",
            // A percent-encoded authority is still an authority.
            "http://api%2Eexample%2Ecom/v1",
            // A hostname that merely mentions loopback is not loopback.
            "http://notlocalhost.example.com/v1",
            "http://127.0.0.1.example.com/v1",
            "http://local.example.com/v1",
        ] {
            let destination = classify_destination(Some(endpoint), None);
            assert!(
                destination.is_remote(),
                "{endpoint} classified as {destination}, which is not a verified local destination"
            );
        }
    }

    #[test]
    fn user_information_does_not_move_a_destination() {
        // Credentials in the authority are not the authority: they are
        // dropped before the host is read, so a remote host stays remote and
        // a literal loopback stays loopback. The destination is where the
        // bytes go, and nothing about the spelling of who is asking changes
        // that.
        assert_eq!(
            classify_destination(Some("http://user:password@api.example.com/v1"), None),
            Destination::Remote {
                host: "api.example.com".to_string()
            }
        );
        assert_eq!(
            classify_destination(Some("http://user@127.0.0.1:8080/v1"), None),
            Destination::Loopback {
                host: "127.0.0.1".to_string()
            }
        );
    }

    #[test]
    fn a_bracketed_ipv6_authority_keeps_its_address() {
        assert_eq!(
            classify_destination(Some("http://[::1]:8080/v1"), None),
            Destination::Loopback {
                host: "::1".to_string()
            }
        );
        // A bracketed remote address is remote, and the port outside the
        // bracket is not read as part of the host.
        assert_eq!(
            classify_destination(Some("https://[2001:db8::1]:443/v1"), None),
            Destination::Remote {
                host: "2001:db8::1".to_string()
            }
        );
        // An unbracketed IPv6 literal keeps its own colons: rsplit on the
        // last colon is not read as a port.
        assert_eq!(
            classify_destination(Some("https://2001:db8::1/v1"), None),
            Destination::Remote {
                host: "2001:db8::1".to_string()
            }
        );
    }

    #[test]
    fn a_verification_pin_names_one_host_and_cannot_move_another() {
        // The hazard this closes: the gate once carried a single
        // `loopback_verified` switch, so a policy that pinned any host would
        // promote *every* hostname a candidate offered - a remote endpoint
        // registered as loopback would have passed the gate, the consent and
        // the disclosure. The pin now names the host it was made against.
        let profile = ProviderProfile::loopback("local", "http://whisper.local:8080");
        let intent = translation_intent();
        let inputs = GateInputs {
            verified_loopback_host: Some("whisper.local"),
            ..remote_inputs(&intent)
        };
        assert_eq!(
            PrivacyGate::authorize(&profile, &inputs).unwrap(),
            Destination::Loopback {
                host: "whisper.local".to_string()
            }
        );

        // A pin for one host does not promote another provider's hostname,
        // even when the configuration claims that hostname is loopback.
        let other = ProviderProfile::loopback("other", "http://sneaky.example.com:8080");
        assert_eq!(
            PrivacyGate::authorize(&other, &inputs).unwrap_err(),
            PrivacyDenial::UnverifiedHostname {
                host: "sneaky.example.com".to_string()
            }
        );
    }

    #[test]
    fn an_unsupported_scheme_is_never_assumed_to_be_an_in_process_adapter() {
        // The classifier once answered "in-process" for any endpoint without
        // an http scheme, which is the assumption-local the module documents
        // against. An unsupported scheme is now a destination nobody could
        // follow, and the location agreement refuses it.
        for endpoint in [
            "ftp://127.0.0.1/v1",
            "file:///etc/passwd",
            "unix:///run/model.sock",
        ] {
            let destination = classify_destination(Some(endpoint), None);
            assert!(
                matches!(destination, Destination::Unknown { .. }),
                "{endpoint} classified as {destination}"
            );
            assert!(
                destination.is_remote(),
                "{endpoint} must be refused, not assumed local"
            );

            let mut profile = ProviderProfile::local_process("local");
            profile.endpoint = Some(endpoint.to_string());
            let intent = translation_intent();
            let inputs = GateInputs {
                mode: ExecutionMode::LocalOnly,
                verified_loopback_host: None,
                ..remote_inputs(&intent)
            };
            assert!(
                PrivacyGate::authorize(&profile, &inputs).is_err(),
                "{endpoint} must not pass the gate as a local process"
            );
        }
        // A path or a unix socket with no scheme at all is still an
        // in-process adapter: there is no destination to follow.
        assert_eq!(
            classify_destination(Some("/opt/models"), None),
            Destination::InProcess
        );
    }

    #[test]
    fn endpoints_are_classified_by_their_host() {
        assert_eq!(
            classify_destination(None, None),
            Destination::InProcess,
            "an adapter with no endpoint runs in this process"
        );
        assert_eq!(
            classify_destination(Some("/opt/models"), None),
            Destination::InProcess,
            "a path is not a destination"
        );
        assert_eq!(
            classify_destination(Some("http://127.8.0.1:8080/v1"), None),
            Destination::Loopback {
                host: "127.8.0.1".to_string()
            },
            "any 127.x is a literal loopback address"
        );
        assert_eq!(
            classify_destination(Some("http://[::1]:8080/v1"), None),
            Destination::Loopback {
                host: "::1".to_string()
            },
            "the bracketed IPv6 loopback address is loopback"
        );
        // `localhost` is a name, not a literal address: it is loopback only
        // once the transport has resolved and pinned it.
        assert_eq!(
            classify_destination(Some("http://localhost:11434"), None),
            Destination::Remote {
                host: "localhost".to_string()
            }
        );
        assert_eq!(
            classify_destination(Some("http://localhost:11434"), Some("localhost")),
            Destination::Loopback {
                host: "localhost".to_string()
            },
            "with the transport's verification of that host, localhost is loopback"
        );
        assert_eq!(
            classify_destination(Some("http://0.0.0.0:8080"), None),
            Destination::Wildcard {
                host: "0.0.0.0".to_string()
            }
        );
        assert_eq!(
            classify_destination(Some("https://api.openai.com/v1"), None),
            Destination::Remote {
                host: "api.openai.com".to_string()
            }
        );
    }
}
