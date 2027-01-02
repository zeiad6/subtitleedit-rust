# D-015: Google Lens Credential Exposure and Rotation Procedure

Status: **BLOCKED - external owner action required**. No credential value is
recorded, printed or stored in this repository. This document identifies the
credential, its consumers, exposure and the safe rotation/disable procedure.

## 1. Credential identification (no secret values)

- **Service:** Google Lens OCR API key used by the upstream C# Subtitle Edit
  OCR engine (`GoogleLensOcr` / `GoogleLensOcrSharp` upstream).
- **Exact historical location:** `src/ui/Logic/Ocr/GoogleLens/Constants.cs`
  in the upstream C# repository (`zeiad6/subtitleedit`) where a real Google
  Lens API key was compiled in as a constant/fallback.
- **Local copy:** the git-ignored `src/` C# reference checkout in this
  workspace still contains that upstream tree. The ignored checkout is
  treated as exposed and must not be packaged or distributed.
- **This Rust repository:** not the source of the exposure. Local
  `gitleaks git --log-opts=HEAD` and a `git archive HEAD` tree scan report 0
  findings; all-ref scans only find commits reachable from `upstream/*` refs
  and the ignored working-directory `src/` checkout. Hosted gitleaks has
  passed on this repository's history.
- **Upstream commit references recorded by the audit:** `c33acdf`, `7d680fc`,
  `7a4659c` (upstream refs only). The current upstream C# tree removed the
  constant and added the user-supplied `SeOcr.GoogleLensApiKey` setting
  (empty by default, fail-closed); historical commits/binaries remain public.

## 2. Owner, consumers and exposure

- **Credential owner:** the Google Cloud / Google API project that issued the
  key, controlled by the upstream C# project owner. Only that owner (or
  someone they authorize) can delete/rotate the key in Google Cloud Console.
- **Consumers:**
  - historical upstream C# sources, forks and any binaries built from them;
  - the local ignored `src/` checkout in this workspace;
  - any third party who recovered the key from history or binaries.
- **Exposure:** public source history and compiled binaries expose the key to
  anyone; abuse can consume the owner's quota/billing and perform OCR against
  the Google Lens endpoint under the owner's identity.
- **Impact on this Rust project:** none of this repository's tracked code or
  history contains the key; the Rust desktop has no compiled-in Google Lens
  credential and its cloud/OCR paths are governed by the offline/network gate
  and user-configured keys. The Rust release does not ship the upstream
  `src/` tree.
- **Offline/local alternative:** local OCR engines (Tesseract, PaddleOCR,
  etc.) and the offline network gate work without this credential. No
  Google Lens feature may be enabled by a built-in/shared key; user-supplied
  keys stay empty by default.

## 3. Rotation procedure (credential owner / upstream maintainers only)

Perform in Google Cloud Console for the issuing project. Never paste key
values into this repository, chat, issues, logs or the audit documents.

1. **Identify without disclosing:** in Google Cloud Console -> APIs &
   Services -> Credentials, locate the API key used by Google Lens (compare
   creation date/restrictions and last-used metadata against the upstream
   project; do not copy the key string into documents or logs).
2. **Contain:** disable or delete the exposed key first (Restrict key /
   Delete). Disabling immediately stops abuse; deletion is preferred once
   replacement is validated. Review API usage/billing for anomalies and set
   quota/budget alerts.
3. **Create replacement (only if still required):** create a new API key,
   restrict it to the Google Lens/Vision API and allowed platforms/IPs where
   practical, and deliver it only through an approved secret channel (never
   commit or embed in source or binaries). Prefer requiring users to supply
   their own key or using local OCR instead of a shared vendor key.
4. **Deploy and validate:** update any authorized client configuration via
   the secret channel; verify old key calls fail (HTTP 401/403), new key
   works only for authorized consumers, and usage monitoring shows only
   expected traffic.
5. **Revoke and audit:** delete the old key when the replacement is active;
   document rotation date, operator and validation evidence in the upstream
   audit record (no key material). Review whether historical release
   binaries or forks need advisories; rewriting public history is an owner
   decision, not a prerequisite for rotation (assume the old key is already
   compromised).
6. **Local workspace hygiene:** do not use the ignored `src/` checkout to
   distribute builds; if the upstream credential is found in any new tracked
   file, treat it as a leak and rotate again. The Rust repository's gitleaks
   gate must stay green.

## 4. Validation checklist

- [ ] Old key disabled/deleted in Google Cloud Console (owner confirms).
- [ ] Billing/quota alert configured; unexplained historical usage reviewed.
- [ ] Replacement (if any) is not present in source, binaries, CI variables,
      logs or docs; `gitleaks` remains clean.
- [ ] Rust desktop/release still fails closed without a user-supplied key and
      local OCR works offline.
- [ ] Upstream owner records completion outside this repository.

## 5. Rollback and security notes

- A revoked/rotated key cannot and must not be restored. If the replacement is
  later exposed, rotate again immediately.
- Do not ask the owner to paste the key into this session or repository; this
  Rust project has no use for the value.
- This issue stays `BLOCKED` until the credential owner confirms revocation.
