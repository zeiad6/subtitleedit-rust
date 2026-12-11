# Backward Compatibility and User-Data Protection

## Scope

The derivative preserves the existing Avalonia application, project boundaries, subtitle formats, command-line workflows, settings directories and model locations. No broad migration or configuration rewrite was introduced.

## Compatibility decisions

| Area | What changed | Compatibility guarantee and limit |
|---|---|---|
| Project/public architecture | Additive model/download/security helpers and tests | Existing `UI`, `LibUiLogic`, `LibSE` and `SeConv` roles remain; no public engine interface was removed |
| Subtitle formats | OCR splitter and Arabic rendering fixes are targeted | The 429 format handlers were not rewritten or renamed; the full Tests workflow is the regression gate |
| Offline setting | `GeneralSettings.OfflineMode` defaults to `true` | This is a deliberate security default. Users can still opt into online providers; loopback model servers remain reachable |
| Existing offline setting | Persisted through existing settings load/save | No settings-directory relocation and no deletion of custom dictionaries, OCR data or translation settings |
| Google Lens credential | Removed the compiled-in vendor key; added `SeOcr.GoogleLensApiKey` | Existing behavior that relied on the leaked shared key cannot remain safely compatible. Users must enter their own key. No request is made with an empty key |
| Model manifests/install | `ModelStore` and a 14-entry Arabic ASR/aligner manifest were added | Existing model directories were not globally migrated. Legacy download paths remain present while coverage is expanded incrementally |
| Crisp/Qwen engine downloads | Archive verification now rejects a hash mismatch | Valid publisher artifacts follow the same path; tampered/corrupt payloads fail before unpacking instead of being trusted |
| UI language files | English and Arabic keys changed together | The Arabic coverage gate prevents one-sided schema drift |
| GitHub Actions | Added validation/security/benchmark workflows and release gates | Existing release workflows remain manual. No existing tag or release is overwritten |

## Data-migration policy

There is currently **no configuration-schema migration** requiring a backup/atomic conversion. If a future change introduces one, it must:

1. validate the source settings before changing anything;
2. create a recoverable backup in the existing user-data location;
3. perform the migration atomically;
4. verify the migrated document and keep the previous version readable;
5. test both fresh installation and upgrade fixtures.

No installer step may delete user settings, model files, dictionaries, OCR training data or subtitle documents.

## Verification evidence

- The complete four-shard Tests workflow succeeded on `a3c2b35ffe` ([run 48737096727](https://github.com/zeiad6/subtitleedit/actions/runs/48737096727)).
- Google Lens settings persistence and fail-closed request behavior are covered by `tests/UI/Features/Ocr/GoogleLensApiKeyTests.cs`.
- English/Arabic parity is enforced by `ArabicTranslationCoverageTests`.
- Archive verification is covered by `tests/UI/Logic/Download/DownloadServiceIntegrityTests.cs` using invalid in-memory payloads, not real model downloads.
- Cross-platform packaging and smoke evidence is recorded in `PLATFORM_COMPATIBILITY.md`.

## Not proven

- A representative upgrade matrix from every previously supported release was **not run**. The current suite proves regression coverage for this branch, not universal forward/backward settings compatibility.
- Large real-world model upgrades, interrupted multi-gigabyte downloads on physical networks, and rollback of every engine installation were **not run**.
- No guarantee is made that a user can keep using the removed shared Google Lens credential. That behavior was intentionally discontinued because the credential was exposed.
