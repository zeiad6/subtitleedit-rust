//! Deterministic synthetic streaming stress tests for the updater (D-124).
//!
//! The test generates artifact bytes on the fly, streams them through
//! [`DownloadWriter`] into a temporary `.part` file, verifies the file with
//! [`verify_file_against_artifact`], and records wall time, throughput and
//! resident memory. Only one 64 KiB chunk buffer and one 64 KiB verification
//! buffer are allocated; the artifact is never held in memory.
//!
//! The default test uses an 8 MiB artifact so every workspace test run checks
//! the streaming path quickly. The 576 MiB test (larger than the legacy
//! in-memory 512 MiB limit) is `#[ignore]`d and run explicitly or by the
//! hosted `updater-stress` job with `--release -- --ignored --nocapture`.

use std::fs;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::process::Command;
use std::time::{Duration, Instant};

use updater::download::{
    CancellationToken, DOWNLOAD_BUFFER_BYTES, DownloadWriter, ResourceLimits,
    UPDATE_MEMORY_BUDGET_BYTES, discard_download, has_download_metadata,
    verify_file_against_artifact,
};
use updater::{Arch, Artifact, Platform};

const FAST_ARTIFACT_BYTES: u64 = 8 * 1024 * 1024;
const HEAVY_ARTIFACT_BYTES: u64 = 576 * 1024 * 1024;
const LEGACY_IN_MEMORY_LIMIT: u64 = 512 * 1024 * 1024;
const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// Deterministically fill `buffer` for chunk `index` without allocating.
fn fill_chunk(buffer: &mut [u8], index: u64) {
    let mut state = index
        .wrapping_mul(SPLITMIX_GAMMA)
        .wrapping_add(0xD1B5_4A32_D192_ED03);
    let (blocks, remainder) = buffer.as_chunks_mut::<8>();
    for block in blocks {
        state = state.wrapping_add(SPLITMIX_GAMMA);
        let mut value = state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^= value >> 31;
        *block = value.to_le_bytes();
    }
    if !remainder.is_empty() {
        state = state.wrapping_add(SPLITMIX_GAMMA);
        let value = state.to_le_bytes();
        remainder.copy_from_slice(&value[..remainder.len()]);
    }
}

fn expected_sha256(size: u64) -> String {
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = vec![0u8; DOWNLOAD_BUFFER_BYTES];
    let mut remaining = size;
    let mut index = 0u64;
    while remaining > 0 {
        let take = usize::try_from(remaining.min(buffer.len() as u64)).unwrap();
        fill_chunk(&mut buffer[..take], index);
        context.update(&buffer[..take]);
        remaining -= take as u64;
        index += 1;
    }
    hex::encode(context.finish().as_ref())
}

#[cfg(target_os = "linux")]
fn linux_status_bytes(field: &str) -> Option<u64> {
    use std::io::Read as _;
    // /proc/self/status is small; cap the read like other proc/config reads.
    let file = fs::File::open("/proc/self/status").ok()?;
    let mut status = String::new();
    file.take(64 * 1024).read_to_string(&mut status).ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix(field) {
            let kib: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kib * 1024);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn powershell_memory_bytes(field: &str) -> Option<u64> {
    let pid = std::process::id();
    let script = format!("(Get-Process -Id {pid}).{field}");
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()?.trim().parse().ok()
}

fn current_rss_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        linux_status_bytes("VmRSS:")
    }
    #[cfg(target_os = "windows")]
    {
        powershell_memory_bytes("WorkingSet64")
    }
    #[cfg(target_os = "macos")]
    {
        let pid = std::process::id();
        let output = Command::new("ps")
            .args(["-o", "rss=", "-p", &pid.to_string()])
            .output()
            .ok()?;
        let kib: u64 = String::from_utf8(output.stdout).ok()?.trim().parse().ok()?;
        Some(kib * 1024)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

fn peak_rss_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        linux_status_bytes("VmHWM:")
    }
    #[cfg(target_os = "windows")]
    {
        powershell_memory_bytes("PeakWorkingSet64")
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

fn mib_per_second(bytes: u64, elapsed: Duration) -> f64 {
    let seconds = elapsed.as_secs_f64();
    if seconds == 0.0 {
        return 0.0;
    }
    bytes as f64 / (1024.0 * 1024.0) / seconds
}

#[derive(Debug)]
struct StressMetrics {
    artifact_bytes: u64,
    cleanup_elapsed: Duration,
    baseline_rss: Option<u64>,
    peak_rss: Option<u64>,
}

fn run_streaming(label: &str, size: u64) -> StressMetrics {
    let limits = ResourceLimits::default();
    limits
        .validate()
        .expect("default resource limits are valid");
    assert!(
        size <= limits.max_artifact_bytes,
        "the stress artifact must fit the configured artifact limit"
    );

    let directory = tempfile::tempdir().expect("create disposable stress directory");
    let part = directory.path().join("stress-artifact.part");
    let artifact = Artifact {
        platform: Platform::current().unwrap_or(Platform::Linux),
        arch: Arch::current().unwrap_or(Arch::X8664),
        url: "https://example.invalid/subtitle-edit-desktop-stress".to_string(),
        sha256: expected_sha256(size),
        size,
        archive: String::new(),
    };

    let baseline_rss = current_rss_bytes();
    let token = CancellationToken::new();
    let mut writer =
        DownloadWriter::fresh(&part, "9.9.9", &artifact, token).expect("open partial download");
    let mut chunk = vec![0u8; DOWNLOAD_BUFFER_BYTES];
    let mut remaining = size;
    let mut index = 0u64;

    let write_started = Instant::now();
    while remaining > 0 {
        let take = usize::try_from(remaining.min(chunk.len() as u64)).unwrap();
        fill_chunk(&mut chunk[..take], index);
        writer.append(&chunk[..take]).expect("append chunk");
        remaining -= take as u64;
        index += 1;
    }
    let write_elapsed = write_started.elapsed();

    let finish_started = Instant::now();
    let finished = writer.finish().expect("finish streaming download");
    let finish_elapsed = finish_started.elapsed();
    assert_eq!(finished, part);
    assert!(!has_download_metadata(&part));
    assert_eq!(
        fs::metadata(&part).expect("partial file exists").len(),
        size
    );

    let verify_started = Instant::now();
    verify_file_against_artifact(&part, &artifact).expect("streaming verification succeeds");
    let verify_elapsed = verify_started.elapsed();

    let peak_rss = peak_rss_bytes();
    let current_rss = current_rss_bytes();

    let cleanup_started = Instant::now();
    fs::remove_file(&part).expect("remove stress artifact");
    assert!(!part.exists());
    assert!(!has_download_metadata(&part));
    discard_download(&part).expect("discard is idempotent after removal");
    let cleanup_elapsed = cleanup_started.elapsed();

    let extraction_memory = 0u64;
    let buffer_usage = 2 * DOWNLOAD_BUFFER_BYTES;
    println!(
        "UPDATER_STRESS_METRICS {label}: artifact_mib={:.1} peak_rss_delta_kib={} baseline_rss_kib={} current_rss_kib={} buffer_usage_kib={} extraction_memory_bytes={extraction_memory} write_s={:.3} write_mib_per_s={:.1} finish_s={:.3} verify_s={:.3} verify_mib_per_s={:.1} cleanup_s={:.3}",
        size as f64 / (1024.0 * 1024.0),
        peak_rss
            .zip(baseline_rss)
            .map(|(peak, base)| peak.saturating_sub(base) / 1024)
            .unwrap_or(0),
        baseline_rss.map(|value| value / 1024).unwrap_or(0),
        current_rss.map(|value| value / 1024).unwrap_or(0),
        buffer_usage / 1024,
        write_elapsed.as_secs_f64(),
        mib_per_second(size, write_elapsed),
        finish_elapsed.as_secs_f64(),
        verify_elapsed.as_secs_f64(),
        mib_per_second(size, verify_elapsed),
        cleanup_elapsed.as_secs_f64(),
    );

    if let (Some(peak), Some(baseline)) = (peak_rss, baseline_rss) {
        let growth = peak.saturating_sub(baseline);
        assert!(
            growth <= UPDATE_MEMORY_BUDGET_BYTES,
            "peak RSS grew by {growth} bytes, above the {UPDATE_MEMORY_BUDGET_BYTES}-byte memory budget"
        );
    } else if cfg!(any(target_os = "linux", target_os = "windows")) {
        panic!("resident memory measurement was unavailable on this platform");
    }
    assert!(
        buffer_usage <= UPDATE_MEMORY_BUDGET_BYTES as usize,
        "the fixed streaming buffers must fit inside the documented memory budget"
    );

    StressMetrics {
        artifact_bytes: size,
        cleanup_elapsed,
        baseline_rss,
        peak_rss,
    }
}

#[test]
fn streaming_fast_artifact_stays_within_memory_budget_and_can_be_upgraded() {
    const {
        assert!(
            updater::MAX_ARTIFACT_BYTES > LEGACY_IN_MEMORY_LIMIT,
            "the artifact size ceiling must no longer be coupled to the legacy 512 MiB in-memory limit"
        );
    }
    let metrics = run_streaming("fast-8mib", FAST_ARTIFACT_BYTES);
    assert_eq!(metrics.artifact_bytes, FAST_ARTIFACT_BYTES);
    assert!(metrics.cleanup_elapsed < Duration::from_secs(30));
}

#[test]
#[ignore = "writes a 576 MiB temporary artifact; run explicitly or via the hosted updater-stress job"]
fn streaming_576_mib_artifact_stays_within_memory_budget() {
    const {
        assert!(
            HEAVY_ARTIFACT_BYTES > LEGACY_IN_MEMORY_LIMIT,
            "the stress artifact must exceed the legacy 512 MiB limit"
        );
    }
    let metrics = run_streaming("heavy-576mib", HEAVY_ARTIFACT_BYTES);
    assert_eq!(metrics.artifact_bytes, HEAVY_ARTIFACT_BYTES);
    assert!(metrics.cleanup_elapsed < Duration::from_secs(30));
    if let (Some(peak), Some(baseline)) = (metrics.peak_rss, metrics.baseline_rss) {
        assert!(
            peak.saturating_sub(baseline) <= UPDATE_MEMORY_BUDGET_BYTES,
            "576 MiB streaming must stay inside the documented memory budget"
        );
    }
}
