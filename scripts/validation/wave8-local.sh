#!/usr/bin/env bash
# Run the Wave 8 local validation gates without contacting GitHub Actions.
#
# Statuses are intentionally distinct: PASS, FAIL, SKIP, and UNAVAILABLE are
# never collapsed into one result. A skipped or unavailable gate makes the
# process exit non-zero, so incomplete validation cannot be mistaken for a
# clean run.

set -uo pipefail

readonly EXIT_OK=0
readonly EXIT_FAIL=1
readonly EXIT_UNAVAILABLE=2
readonly EXIT_SKIP=3
readonly EXIT_USAGE=64

readonly SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
readonly REPO_ROOT="$(git -C "$SCRIPT_DIR/../.." rev-parse --show-toplevel 2>/dev/null)"

OUTPUT_DIR=""
WITH_DOC=0
FAIL_FAST=0

usage() {
    cat <<'EOF'
Usage: scripts/validation/wave8-local.sh [OPTIONS]

Run local Wave 8 validation gates and preserve one log per stage.

Options:
  --output-dir DIR  Write summaries and stage logs below DIR. The default is
                    target/wave8-validation/<UTC timestamp>-<pid>.
  --with-doc        Also run cargo doc with RUSTDOCFLAGS="-D warnings".
  --fail-fast       Stop after the first FAIL. Later stages are recorded as
                    SKIP, never PASS.
  -h, --help        Show this help.

Stage policy:
  * The default is to continue after FAIL, UNAVAILABLE, or SKIP so that one
    invocation produces a complete result matrix.
  * --fail-fast stops only after FAIL. UNAVAILABLE and SKIP do not stop the
    remaining stages.
  * A missing executable, missing cargo subcommand, missing component, or an
    unverified cargo concurrency guard is UNAVAILABLE, never PASS.
  * Cargo stages are not started while another cargo or rustc process is
    active. Those stages are UNAVAILABLE with the observed process IDs.
  * The optional documentation stage is SKIP unless --with-doc is supplied.

Exit codes:
  0  every selected stage PASS
  1  at least one stage FAIL
  2  no FAIL, but at least one stage UNAVAILABLE
  3  no FAIL or UNAVAILABLE, but at least one stage SKIP
  64 usage or output-directory configuration error
EOF
}

while (($# > 0)); do
    case "$1" in
        --output-dir)
            if (($# < 2)); then
                printf 'error: --output-dir requires a path\n' >&2
                exit "$EXIT_USAGE"
            fi
            OUTPUT_DIR="$2"
            shift 2
            ;;
        --output-dir=*)
            OUTPUT_DIR="${1#*=}"
            shift
            ;;
        --with-doc)
            WITH_DOC=1
            shift
            ;;
        --fail-fast)
            FAIL_FAST=1
            shift
            ;;
        -h|--help)
            usage
            exit "$EXIT_OK"
            ;;
        *)
            printf 'error: unknown option: %s\n' "$1" >&2
            usage >&2
            exit "$EXIT_USAGE"
            ;;
    esac
done

if [[ -z "$REPO_ROOT" ]]; then
    printf 'error: could not locate the repository root\n' >&2
    exit "$EXIT_USAGE"
fi

if [[ -z "$OUTPUT_DIR" ]]; then
    OUTPUT_DIR="$REPO_ROOT/target/wave8-validation/$(date -u +%Y%m%dT%H%M%SZ)-$$"
elif [[ "$OUTPUT_DIR" != /* ]]; then
    OUTPUT_DIR="$PWD/$OUTPUT_DIR"
fi

if [[ -d "$OUTPUT_DIR" ]] \
    && [[ -n "$(find "$OUTPUT_DIR" -mindepth 1 -maxdepth 1 -print -quit 2>/dev/null)" ]]; then
    printf 'error: refusing to overwrite a non-empty output directory: %s\n' "$OUTPUT_DIR" >&2
    exit "$EXIT_USAGE"
fi

if ! mkdir -p -- "$OUTPUT_DIR/logs"; then
    printf 'error: could not create output directory: %s\n' "$OUTPUT_DIR" >&2
    exit "$EXIT_USAGE"
fi

readonly LOG_DIR="$OUTPUT_DIR/logs"
readonly SUMMARY_TSV="$OUTPUT_DIR/summary.tsv"
readonly SUMMARY_TXT="$OUTPUT_DIR/summary.txt"
readonly METADATA_FILE="$OUTPUT_DIR/run-metadata.txt"

printf 'stage\tstatus\texit_code\tlog\tdetail\n' >"$SUMMARY_TSV"

{
    printf 'repository=%s\n' "$REPO_ROOT"
    printf 'head=%s\n' "$(git -C "$REPO_ROOT" rev-parse HEAD 2>/dev/null || printf unknown)"
    printf 'started_utc=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    printf 'rustup_toolchain=%s\n' "${RUSTUP_TOOLCHAIN:-<unset>}"
    printf 'output_dir=%s\n' "$OUTPUT_DIR"
    printf 'with_doc=%s\n' "$WITH_DOC"
    printf 'fail_fast=%s\n' "$FAIL_FAST"
} >"$METADATA_FILE"

printf 'Wave 8 local validation\n'
printf 'repository: %s\n' "$REPO_ROOT"
printf 'output:    %s\n' "$OUTPUT_DIR"
printf '\n'
usage | sed -n '/^Stage policy:/,$p'
printf '\n'

cd "$REPO_ROOT" || {
    printf 'error: could not enter repository root: %s\n' "$REPO_ROOT" >&2
    exit "$EXIT_USAGE"
}

pass_count=0
fail_count=0
skip_count=0
unavailable_count=0
fail_fast_triggered=0

sanitize_field() {
    local value="$1"
    value="${value//$'\t'/ }"
    value="${value//$'\n'/ }"
    printf '%s' "$value"
}

record_result() {
    local stage="$1"
    local status="$2"
    local exit_code="$3"
    local log_path="$4"
    local detail="$5"
    detail="$(sanitize_field "$detail")"

    printf '%s\t%s\t%s\t%s\t%s\n' \
        "$stage" "$status" "$exit_code" "$log_path" "$detail" >>"$SUMMARY_TSV"
    printf '%-12s %-12s exit=%-4s %s\n' \
        "$stage" "$status" "$exit_code" "$detail"

    case "$status" in
        PASS) pass_count=$((pass_count + 1)) ;;
        FAIL) fail_count=$((fail_count + 1)) ;;
        SKIP) skip_count=$((skip_count + 1)) ;;
        UNAVAILABLE) unavailable_count=$((unavailable_count + 1)) ;;
    esac
}

write_nonrun_log() {
    local stage="$1"
    local status="$2"
    local detail="$3"
    local log_path="$LOG_DIR/$stage.log"
    {
        printf 'stage=%s\n' "$stage"
        printf 'status=%s\n' "$status"
        printf 'detail=%s\n' "$detail"
        printf 'command=not run\n'
    } >"$log_path"
}

run_logged() {
    local stage="$1"
    shift
    local log_path="$LOG_DIR/$stage.log"
    {
        printf 'command='
        printf ' %q' "$@"
        printf '\nstarted_utc=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
        printf '%s\n' '--- output ---'
    } >"$log_path"
    "$@" >>"$log_path" 2>&1
    local status=$?
    printf '\nfinished_utc=%s\nexit_code=%s\n' \
        "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$status" >>"$log_path"
    return "$status"
}

probe_command() {
    local name="$1"
    shift
    local log_path="$LOG_DIR/tool-$name.log"
    {
        printf 'command='
        printf ' %q' "$@"
        printf '\n' '--- output ---'
    } >"$log_path"
    "$@" >>"$log_path" 2>&1
    local status=$?
    printf '\nexit_code=%s\n' "$status" >>"$log_path"
    return "$status"
}

stage_fmt() {
    run_logged fmt cargo fmt --all -- --check
}

stage_check() {
    run_logged check cargo check --workspace --all-targets --locked
}

stage_test() {
    run_logged test cargo test --workspace --locked --no-fail-fast
}

stage_audit() {
    run_logged audit cargo audit --file Cargo.lock
}

stage_deny() {
    run_logged deny cargo deny check
}

stage_gitleaks() {
    run_logged gitleaks gitleaks git --log-opts=HEAD
}

stage_doc() {
    local rustdocflags="${RUSTDOCFLAGS:--D warnings}"
    run_logged doc env "RUSTDOCFLAGS=$rustdocflags" \
        cargo doc --workspace --no-deps --locked
}

execute_stage() {
    local stage="$1"
    local available="$2"
    local unavailable_reason="$3"
    local runner="$4"
    local log_path="$LOG_DIR/$stage.log"

    if ((fail_fast_triggered)); then
        write_nonrun_log "$stage" SKIP "not run after an earlier FAIL (--fail-fast)"
        record_result "$stage" SKIP NA "$log_path" "not run after an earlier FAIL (--fail-fast)"
        return 0
    fi

    if [[ "$available" != 1 ]]; then
        write_nonrun_log "$stage" UNAVAILABLE "$unavailable_reason"
        record_result "$stage" UNAVAILABLE NA "$log_path" "$unavailable_reason"
        return 0
    fi

    printf '\n[%s] running\n' "$stage"
    "$runner"
    local status=$?
    if ((status == 0)); then
        record_result "$stage" PASS 0 "$log_path" "command completed successfully"
    else
        record_result "$stage" FAIL "$status" "$log_path" "command exited $status"
        if ((FAIL_FAST)); then
            fail_fast_triggered=1
        fi
    fi
}

cargo_guard_reason=""
cargo_guard_active=0
cargo_process_file="$OUTPUT_DIR/cargo-processes.txt"
: >"$cargo_process_file"

if command -v ps >/dev/null 2>&1; then
    ps_status=0
    ps -eo pid=,ppid=,comm= 2>/dev/null \
        | awk '$3 == "cargo" || $3 == "rustc" {print $1, $3}' \
        >"$cargo_process_file" || ps_status=$?
    if ((ps_status != 0)); then
        cargo_guard_active=1
        cargo_guard_reason="the cargo concurrency guard could not be verified because the ps probe failed (exit $ps_status)"
    elif [[ -s "$cargo_process_file" ]]; then
        cargo_guard_active=1
        cargo_guard_reason="concurrent cargo/rustc process detected; cargo stages were not started"
    fi
else
    cargo_guard_active=1
    cargo_guard_reason="the cargo concurrency guard could not be verified because ps is unavailable"
fi

fmt_available=0
check_available=0
test_available=0
audit_available=0
deny_available=0
doc_available=0
gitleaks_available=0

fmt_reason="cargo fmt command is unavailable (see tool-fmt.log)"
check_reason="cargo check command is unavailable (see tool-check.log)"
test_reason="cargo test command is unavailable (see tool-test.log)"
audit_reason="cargo audit command is unavailable (see tool-audit.log)"
deny_reason="cargo deny command is unavailable (see tool-deny.log)"
doc_reason="cargo doc command is unavailable (see tool-doc.log)"
gitleaks_reason="gitleaks executable is unavailable or failed its version probe"

if ((cargo_guard_active)); then
    fmt_reason="$cargo_guard_reason"
    check_reason="$cargo_guard_reason"
    test_reason="$cargo_guard_reason"
    audit_reason="$cargo_guard_reason"
    deny_reason="$cargo_guard_reason"
    doc_reason="$cargo_guard_reason"
elif ! command -v cargo >/dev/null 2>&1; then
    fmt_reason="cargo executable is unavailable"
    check_reason="cargo executable is unavailable"
    test_reason="cargo executable is unavailable"
    audit_reason="cargo executable is unavailable"
    deny_reason="cargo executable is unavailable"
    doc_reason="cargo executable is unavailable"
elif ! probe_command cargo cargo --version; then
    fmt_reason="cargo exists but could not be invoked (see tool-cargo.log)"
    check_reason="cargo exists but could not be invoked (see tool-cargo.log)"
    test_reason="cargo exists but could not be invoked (see tool-cargo.log)"
    audit_reason="cargo exists but could not be invoked (see tool-cargo.log)"
    deny_reason="cargo exists but could not be invoked (see tool-cargo.log)"
    doc_reason="cargo exists but could not be invoked (see tool-cargo.log)"
else
    # check, test, and doc are built-in cargo subcommands. A working cargo
    # executable is their availability check; unlike cargo fmt/audit/deny,
    # they do not depend on a separately installed plugin or component.
    check_available=1
    test_available=1
    doc_available=1

    if probe_command fmt cargo fmt --version; then
        fmt_available=1
    fi
    if probe_command audit cargo audit --version; then
        audit_available=1
    fi
    if probe_command deny cargo deny --version; then
        deny_available=1
    fi
fi

if command -v gitleaks >/dev/null 2>&1 && probe_command gitleaks gitleaks version; then
    gitleaks_available=1
    gitleaks_reason="gitleaks version probe succeeded"
fi

if ((WITH_DOC)); then
    execute_stage fmt "$fmt_available" "$fmt_reason" stage_fmt
    execute_stage check "$check_available" "$check_reason" stage_check
    execute_stage test "$test_available" "$test_reason" stage_test
    execute_stage audit "$audit_available" "$audit_reason" stage_audit
    execute_stage deny "$deny_available" "$deny_reason" stage_deny
    execute_stage gitleaks "$gitleaks_available" "$gitleaks_reason" stage_gitleaks
    execute_stage doc "$doc_available" "$doc_reason" stage_doc
else
    execute_stage fmt "$fmt_available" "$fmt_reason" stage_fmt
    execute_stage check "$check_available" "$check_reason" stage_check
    execute_stage test "$test_available" "$test_reason" stage_test
    execute_stage audit "$audit_available" "$audit_reason" stage_audit
    execute_stage deny "$deny_available" "$deny_reason" stage_deny
    execute_stage gitleaks "$gitleaks_available" "$gitleaks_reason" stage_gitleaks
    write_nonrun_log doc SKIP "optional documentation stage; rerun with --with-doc"
    record_result doc SKIP NA "$LOG_DIR/doc.log" \
        "optional documentation stage; rerun with --with-doc"
fi

{
    printf 'Wave 8 local validation summary\n'
    printf 'repository=%s\n' "$REPO_ROOT"
    printf 'output_dir=%s\n' "$OUTPUT_DIR"
    printf 'pass=%s\n' "$pass_count"
    printf 'fail=%s\n' "$fail_count"
    printf 'skip=%s\n' "$skip_count"
    printf 'unavailable=%s\n' "$unavailable_count"
    printf '\n'
    cat "$SUMMARY_TSV"
} >"$SUMMARY_TXT"

printf '\nResult: PASS=%s FAIL=%s SKIP=%s UNAVAILABLE=%s\n' \
    "$pass_count" "$fail_count" "$skip_count" "$unavailable_count"
printf 'Summary: %s\n' "$SUMMARY_TXT"
printf 'Logs:    %s\n' "$LOG_DIR"

if ((fail_count > 0)); then
    exit "$EXIT_FAIL"
elif ((unavailable_count > 0)); then
    exit "$EXIT_UNAVAILABLE"
elif ((skip_count > 0)); then
    exit "$EXIT_SKIP"
fi
exit "$EXIT_OK"
