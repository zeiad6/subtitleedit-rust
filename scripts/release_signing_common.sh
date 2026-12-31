#!/usr/bin/env bash
# Shared helpers for scripts/release_sign.sh and scripts/release_verify.sh.
#
# The policy parser only accepts KEY=VALUE lines from a fixed allowlist; it
# never sources the file, so comments or stray text cannot execute code.

# shellcheck shell=bash

release_signing_repo_root() {
    local script_dir
    script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    cd "$script_dir/.." && pwd
}

release_die() {
    echo "${RELEASE_LOG_PREFIX:-release_signing}: $*" >&2
    exit 1
}

release_log() {
    echo "${RELEASE_LOG_PREFIX:-release_signing}: $*"
}

release_trim() {
    local value="$1"
    value="${value#"${value%%[![:space:]]*}"}"
    value="${value%"${value##*[![:space:]]}"}"
    printf '%s' "$value"
}

# load_release_signing_policy <file>
# Sets RELEASE_POLICY_GPG_FINGERPRINT, RELEASE_POLICY_MANIFEST_TRUST_ANCHOR and
# RELEASE_POLICY_MANIFEST_KEY_ID. Empty values are allowed here; callers decide
# whether the policy is provisioned.
load_release_signing_policy() {
    local file="$1"
    local line key value

    [[ -f "$file" ]] || release_die "trust policy not found: $file"

    RELEASE_POLICY_GPG_FINGERPRINT=""
    RELEASE_POLICY_MANIFEST_TRUST_ANCHOR=""
    RELEASE_POLICY_MANIFEST_KEY_ID=""

    while IFS= read -r line || [[ -n "$line" ]]; do
        line="${line%$'\r'}"
        [[ -z "${line//[[:space:]]/}" ]] && continue
        [[ "$line" =~ ^[[:space:]]*# ]] && continue
        if [[ ! "$line" =~ ^([A-Z0-9_]+)=(.*)$ ]]; then
            release_die "invalid line in trust policy $file: expected KEY=VALUE"
        fi
        key="${BASH_REMATCH[1]}"
        value="$(release_trim "${BASH_REMATCH[2]}")"
        case "$key" in
            RELEASE_GPG_FINGERPRINT)
                RELEASE_POLICY_GPG_FINGERPRINT="$value"
                ;;
            RELEASE_MANIFEST_TRUST_ANCHOR)
                RELEASE_POLICY_MANIFEST_TRUST_ANCHOR="$value"
                ;;
            RELEASE_MANIFEST_KEY_ID)
                RELEASE_POLICY_MANIFEST_KEY_ID="$value"
                ;;
            *)
                release_die "unknown key in trust policy $file: $key"
                ;;
        esac
    done < "$file"

    if [[ -n "$RELEASE_POLICY_GPG_FINGERPRINT" ]]; then
        RELEASE_POLICY_GPG_FINGERPRINT="${RELEASE_POLICY_GPG_FINGERPRINT^^}"
        if [[ ! "$RELEASE_POLICY_GPG_FINGERPRINT" =~ ^([0-9A-F]{40}|[0-9A-F]{64})$ ]]; then
            release_die "RELEASE_GPG_FINGERPRINT must be 40 or 64 hex characters"
        fi
    fi
    if [[ -n "$RELEASE_POLICY_MANIFEST_TRUST_ANCHOR" ]] &&
        [[ ! "$RELEASE_POLICY_MANIFEST_TRUST_ANCHOR" =~ ^[A-Za-z0-9+/]{43}=$ ]]; then
        release_die "RELEASE_MANIFEST_TRUST_ANCHOR must be a base64 32-byte Ed25519 public key"
    fi
    if [[ -n "$RELEASE_POLICY_MANIFEST_KEY_ID" ]] &&
        [[ ! "$RELEASE_POLICY_MANIFEST_KEY_ID" =~ ^[A-Za-z0-9._-]{1,64}$ ]]; then
        release_die "RELEASE_MANIFEST_KEY_ID must be 1..=64 of [A-Za-z0-9._-]"
    fi
}

release_policy_is_empty() {
    [[ -z "$RELEASE_POLICY_GPG_FINGERPRINT" &&
        -z "$RELEASE_POLICY_MANIFEST_TRUST_ANCHOR" &&
        -z "$RELEASE_POLICY_MANIFEST_KEY_ID" ]]
}

release_require_provisioned_policy() {
    if release_policy_is_empty; then
        release_die "owner release signing is not provisioned: the public trust policy has no keys (see packaging/keys/README.md)"
    fi
    if [[ -z "$RELEASE_POLICY_GPG_FINGERPRINT" ||
        -z "$RELEASE_POLICY_MANIFEST_TRUST_ANCHOR" ||
        -z "$RELEASE_POLICY_MANIFEST_KEY_ID" ]]; then
        release_die "trust policy is partially provisioned: set all three of RELEASE_GPG_FINGERPRINT, RELEASE_MANIFEST_TRUST_ANCHOR and RELEASE_MANIFEST_KEY_ID (see packaging/keys/README.md)"
    fi
}
