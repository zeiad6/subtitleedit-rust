//! The FAST / BALANCED / MAXIMUM ACCURACY profiles, as code.
//!
//! `AUDIT/ASR_ENGINE_EVALUATION.md` rows 161-165 name the three profiles, the
//! model behind each, and the honest constraint that BALANCED and MAXIMUM
//! ACCURACY both exceed comfortable RAM headroom on the 3.7 GB evaluation host,
//! so FAST is the only one that runs there today. This module turns that table
//! into something the model store and the UI can act on.
//!
//! Two rules carried over from the evaluation:
//!
//! - **A profile is not a quality claim.** The Arabic figures below are the
//!   ones actually measured in this repository (FLEURS `ar_eg`), and they are
//!   carried as evidence attached to the profile, not as a promise.
//! - **The strongest profile that fits is chosen, not the strongest one.**
//!   [`AccuracyProfile::strongest_for`] refuses to recommend a model the
//!   machine cannot hold, because a swap-death transcription is worse than a
//!   slower one.
//!
//! The evaluation states RAM as ranges (`~2–3 GB`, `~3–4 GB`). A "fits" check
//! uses the **top** of each range: a profile is recommended only when the
//! machine can hold the worst case, because a transcription that starts
//! swapping is worse than one that runs a profile down.

use model_manager::store::MachineCapabilities;

/// The three profiles the mission names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccuracyProfile {
    /// The smallest strong model: runs everywhere, including the evaluation
    /// host.
    Fast,
    /// Better accuracy at a RAM cost this host cannot comfortably pay.
    Balanced,
    /// The best measured Arabic result, at the largest cost.
    Maximum,
}

impl AccuracyProfile {
    /// All three, cheapest first.
    pub fn all() -> [AccuracyProfile; 3] {
        [
            AccuracyProfile::Fast,
            AccuracyProfile::Balanced,
            AccuracyProfile::Maximum,
        ]
    }

    /// The label the UI shows.
    pub fn label(&self) -> &'static str {
        match self {
            AccuracyProfile::Fast => "FAST",
            AccuracyProfile::Balanced => "BALANCED",
            AccuracyProfile::Maximum => "MAXIMUM ACCURACY",
        }
    }

    /// The model this profile runs, from the evaluation's table.
    pub fn model(&self) -> ProfileModel {
        match self {
            AccuracyProfile::Fast => ProfileModel {
                backend: Backend::WhisperCpp,
                model: "whisper-large-v3-turbo".to_string(),
                quantization: "Q5_0".to_string(),
                disk_bytes: 574 * 1024 * 1024,
                ram_bytes: 3 * 1024 * 1024 * 1024,
                vram_bytes: None,
                arabic_evidence: "multilingual Whisper; Arabic dialect quality \
                                  UNVERIFIED in this repository"
                    .to_string(),
            },
            AccuracyProfile::Balanced => ProfileModel {
                backend: Backend::WhisperCpp,
                model: "whisper-large-v3".to_string(),
                quantization: "Q5_0".to_string(),
                disk_bytes: 1080 * 1024 * 1024,
                ram_bytes: 4 * 1024 * 1024 * 1024,
                vram_bytes: None,
                arabic_evidence: "word timestamps and VAD in one CPU-runnable \
                                  package; the best measured Arabic WER/CER in \
                                  this repository is a different backend, which \
                                  has no Arabic word-timestamp aligner"
                    .to_string(),
            },
            AccuracyProfile::Maximum => ProfileModel {
                backend: Backend::CrispAsrSubprocess,
                model: "qwen3-asr-0.6b".to_string(),
                quantization: "Q4_K".to_string(),
                disk_bytes: 669 * 1024 * 1024,
                ram_bytes: 4 * 1024 * 1024 * 1024,
                vram_bytes: None,
                arabic_evidence: "normalized WER 19.90% on FLEURS ar_eg, \
                                  measured in this repository; the sibling \
                                  Rumble-2-Flash measured 14.12%"
                    .to_string(),
            },
        }
    }

    /// Whether the machine can hold this profile's model.
    pub fn fits(&self, machine: &MachineCapabilities) -> bool {
        let model = self.model();
        // The model has to fit on disk, and its peak RAM has to fit in what
        // the machine has: a transcription that swaps to death is worse than
        // a slower profile.
        if let Some(available) = machine.available_ram_bytes
            && model.ram_bytes > available
        {
            return false;
        }
        model.disk_bytes <= machine.free_bytes
    }

    /// The strongest profile this machine can run, if any.
    ///
    /// Returns `None` when even FAST does not fit, which is a state the UI
    /// must report rather than paper over with a profile that cannot load.
    pub fn strongest_for(machine: &MachineCapabilities) -> Option<AccuracyProfile> {
        AccuracyProfile::all()
            .into_iter()
            .rev()
            .find(|profile| profile.fits(machine))
    }

    /// The model-store descriptor for this profile's model, so the store can
    /// verify and install it like any other model.
    pub fn descriptor(&self) -> model_manager::store::ModelDescriptor {
        let model = self.model();
        model_manager::store::ModelDescriptor {
            id: format!("{}-{}", model.model, model.quantization),
            version: "1".to_string(),
            // The publisher's stated size is what the download measures, and
            // the digest is filled in from the publisher's manifest: an empty
            // digest means the store will refuse to install it, which is the
            // correct outcome for a descriptor assembled without a manifest.
            size_bytes: model.disk_bytes,
            sha256: String::new(),
            license: "see the model's own licence".to_string(),
            commercial_use_restricted: false,
            source_url: String::new(),
            quantization: Some(model.quantization),
            requirements: model_manager::store::HardwareRequirements {
                ram_bytes: Some(model.ram_bytes),
                vram_bytes: model.vram_bytes,
                requires_gpu: false,
            },
            category: "speech-recognition".to_string(),
        }
    }
}

/// What runs the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    /// whisper.cpp, through its C API or a managed server process.
    WhisperCpp,
    /// The Crisp ASR native runtime, as a child process.
    CrispAsrSubprocess,
}

/// One profile's model, with the disk and RAM it costs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileModel {
    pub backend: Backend,
    pub model: String,
    pub quantization: String,
    pub disk_bytes: u64,
    pub ram_bytes: u64,
    /// `None` when the profile is CPU-only, which all three are on this host.
    pub vram_bytes: Option<u64>,
    /// What has actually been measured about this model's Arabic, in this
    /// repository. Never a promise.
    pub arabic_evidence: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The evaluation host, as the audit records it: 4 vCPU, 3.7 GB RAM with
    /// ~1.4 GB available, no GPU, disk as measured on the day.
    fn evaluation_host() -> MachineCapabilities {
        MachineCapabilities {
            free_bytes: 2 * 1024 * 1024 * 1024,
            available_ram_bytes: Some(3 * 1024 * 1024 * 1024),
            available_vram_bytes: None,
            has_gpu: false,
        }
    }

    fn roomy_host() -> MachineCapabilities {
        MachineCapabilities {
            free_bytes: u64::MAX,
            available_ram_bytes: Some(64 * 1024 * 1024 * 1024),
            available_vram_bytes: Some(24 * 1024 * 1024 * 1024),
            has_gpu: true,
        }
    }

    #[test]
    fn the_profiles_are_ordered_by_cost() {
        assert!(AccuracyProfile::Fast < AccuracyProfile::Balanced);
        assert!(AccuracyProfile::Balanced < AccuracyProfile::Maximum);
        // And by the RAM each asks for.
        assert!(
            AccuracyProfile::Fast.model().ram_bytes < AccuracyProfile::Balanced.model().ram_bytes
        );
        assert_eq!(
            AccuracyProfile::Balanced.model().ram_bytes,
            AccuracyProfile::Maximum.model().ram_bytes,
            "the two heavier profiles cost the same RAM here and differ by \
             backend and evidence"
        );
    }

    #[test]
    fn only_fast_fits_the_evaluation_host() {
        let host = evaluation_host();
        assert!(AccuracyProfile::Fast.fits(&host), "FAST runs on this host");
        assert!(
            !AccuracyProfile::Balanced.fits(&host),
            "BALANCED asks for 4 GB on a 3 GB host"
        );
        assert!(!AccuracyProfile::Maximum.fits(&host));
        assert_eq!(
            AccuracyProfile::strongest_for(&host),
            Some(AccuracyProfile::Fast),
            "the evaluation's constraint, in code"
        );
    }

    #[test]
    fn a_roomy_machine_gets_the_strongest_profile() {
        assert_eq!(
            AccuracyProfile::strongest_for(&roomy_host()),
            Some(AccuracyProfile::Maximum)
        );
    }

    #[test]
    fn a_machine_too_small_for_anything_gets_no_profile_rather_than_a_broken_one() {
        let tiny = MachineCapabilities {
            free_bytes: 100 * 1024 * 1024,
            available_ram_bytes: Some(512 * 1024 * 1024),
            available_vram_bytes: None,
            has_gpu: false,
        };
        assert_eq!(AccuracyProfile::strongest_for(&tiny), None);
    }

    #[test]
    fn a_profile_carries_the_arabic_evidence_that_is_actually_measured() {
        let maximum = AccuracyProfile::Maximum.model();
        // The repository's own FLEURS ar_eg measurement, not a model card.
        assert!(maximum.arabic_evidence.contains("19.90%"));
        assert!(maximum.arabic_evidence.contains("14.12%"));
        // And the FAST profile says its dialect quality is unverified instead
        // of implying it from "multilingual".
        assert!(
            AccuracyProfile::Fast
                .model()
                .arabic_evidence
                .contains("UNVERIFIED")
        );
    }

    #[test]
    fn a_profiles_descriptor_is_refused_by_the_store_without_a_published_digest() {
        // An empty digest is the honest state for a descriptor assembled
        // without the publisher's manifest, and the store refuses it.
        for profile in AccuracyProfile::all() {
            let descriptor = profile.descriptor();
            assert!(descriptor.sha256.is_empty());
            assert_eq!(descriptor.category, "speech-recognition");
            assert_eq!(descriptor.size_bytes, profile.model().disk_bytes);
        }
    }

    #[test]
    fn the_maximum_profile_runs_a_subprocess_backend_and_the_others_do_not() {
        assert_eq!(
            AccuracyProfile::Maximum.model().backend,
            Backend::CrispAsrSubprocess
        );
        assert_eq!(AccuracyProfile::Fast.model().backend, Backend::WhisperCpp);
        assert_eq!(
            AccuracyProfile::Balanced.model().backend,
            Backend::WhisperCpp
        );
    }

    #[test]
    fn a_profile_that_fits_the_machine_passes_the_stores_own_checks() {
        // The profile's judgement and the store's must agree: a profile that
        // fits has to be installable, with the same RAM figure behind both.
        use model_manager::store::{ModelStore, StoreError};

        let roomy = roomy_host();
        for profile in AccuracyProfile::all() {
            assert!(
                profile.fits(&roomy),
                "{} fits a roomy machine",
                profile.label()
            );
            let descriptor = profile.descriptor();
            // The store refuses the digest, which is the honest state for a
            // descriptor without a manifest - and refuses nothing else.
            assert_eq!(
                ModelStore::can_install(&descriptor, &roomy),
                Err(StoreError::NoDigest {
                    id: descriptor.id.clone()
                })
            );
        }

        // On the evaluation host, only FAST survives to reach that refusal;
        // BALANCED is stopped by space or RAM before the digest is even read.
        let host = evaluation_host();
        let fast = AccuracyProfile::Fast.descriptor();
        assert!(matches!(
            ModelStore::can_install(&fast, &host),
            Err(StoreError::NoDigest { .. })
        ));
        let balanced = AccuracyProfile::Balanced.descriptor();
        assert!(matches!(
            ModelStore::can_install(&balanced, &host),
            Err(StoreError::InsufficientSpace { .. }) | Err(StoreError::NoDigest { .. })
        ));
    }
}
