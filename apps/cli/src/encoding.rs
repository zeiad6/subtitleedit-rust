//! Encoding options for `convert`: `--encoding` and `--input-encoding-fallback`.
//!
//! Mirrors the C# `LibSEIntegration` helpers `GetEncoding`, `TryGetEncoding`,
//! `DetectEncodingWithFallback`, `IsSourceEncodingSentinel` and `SaveTextFormat`
//! (the output policy: exact `WebVTT` -> UTF-8 BOM, exact `iTunes Timed Text`
//! -> UTF-8 no BOM, `.rtf` output -> ASCII, otherwise the explicit encoding or
//! UTF-8 BOM by default).
//!
//! Name resolution trims and lower-cases the name, then recognises the UTF-8
//! variants, the `source` sentinel, integer code pages and any
//! `encoding_rs` label. Unknown names fail fast instead of silently
//! substituting UTF-8.

use encoding_rs::Encoding;

/// How to interpret or produce an encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodingForm {
    /// `--encoding source`: resolve per input from its detected encoding.
    Source,
    /// UTF-8 with a BOM (EF BB BF).
    Utf8WithBom,
    /// UTF-8 without a BOM.
    Utf8NoBom,
    /// UTF-16 little-endian with a BOM (FF FE).
    Utf16LeWithBom,
    /// UTF-16 big-endian with a BOM (FE FF).
    Utf16BeWithBom,
    /// A legacy/named `encoding_rs` encoding (no BOM).
    Named(&'static Encoding),
}

/// How the output text should be encoded, resolved from [`ConvertOptions`],
/// the writer name and the output path extension, mirroring the C#
/// `SaveTextFormat` policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputForm {
    /// UTF-8 with a BOM (EF BB BF). Also the default when `--encoding` is
    /// not set and no format override applies.
    Utf8WithBom,
    /// UTF-8 without a BOM.
    Utf8NoBom,
    /// UTF-16 little-endian with a BOM (FF FE).
    Utf16LeWithBom,
    /// UTF-16 big-endian with a BOM (FE FF).
    Utf16BeWithBom,
    /// A legacy/named `encoding_rs` encoding, no BOM; unmappable characters
    /// become `?` (the C# replacement-fallback behaviour).
    Named(&'static Encoding),
    /// ASCII; every non-ASCII character becomes `?` (C# `Encoding.ASCII`).
    Ascii,
    /// Use the encoding detected for this input: preserve UTF-8 BOM vs
    /// no-BOM, UTF-16LE/BE BOM, or the legacy code page name. For a binary
    /// input, write UTF-8 without BOM.
    Source,
}

/// Resolve the output encoding form with the C# `SaveTextFormat` policy.
///
/// `writer_name` is matched exactly (as the C# `format is WebVTT` /
/// `format is ItunesTimedText` type checks are): only the exact `WebVTT`
/// writer is forced to UTF-8 with BOM and only the exact `iTunes Timed Text`
/// writer to UTF-8 without BOM, overriding `--encoding`; related writers
/// such as `WebVTT File with line numbers` and `WebVTT based thumbnails`
/// are separate formats and follow the explicit encoding. An output
/// extension of `.rtf` (case-insensitive) forces ASCII next. Otherwise the
/// explicit `--encoding` wins, and with none given the default is UTF-8
/// with BOM (`GetEncoding(null)`).
pub fn resolve_output_form(
    writer_name: &str,
    output_extension: Option<&str>,
    options: &ConvertOptions,
) -> OutputForm {
    if writer_name == "WebVTT" {
        return OutputForm::Utf8WithBom;
    }
    if writer_name == "iTunes Timed Text" {
        return OutputForm::Utf8NoBom;
    }
    if output_extension.is_some_and(|extension| extension.eq_ignore_ascii_case("rtf")) {
        return OutputForm::Ascii;
    }
    match options.encoding {
        None => OutputForm::Utf8WithBom,
        Some(EncodingForm::Utf8WithBom) => OutputForm::Utf8WithBom,
        Some(EncodingForm::Utf8NoBom) => OutputForm::Utf8NoBom,
        Some(EncodingForm::Utf16LeWithBom) => OutputForm::Utf16LeWithBom,
        Some(EncodingForm::Utf16BeWithBom) => OutputForm::Utf16BeWithBom,
        Some(EncodingForm::Named(enc)) => OutputForm::Named(enc),
        Some(EncodingForm::Source) => OutputForm::Source,
    }
}

/// Encode `text` as ASCII the way C# `Encoding.ASCII` does: ASCII characters
/// pass through and every other character becomes a single `?`.
pub fn encode_ascii(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    for character in text.chars() {
        if character.is_ascii() {
            bytes.push(character as u8);
        } else {
            bytes.push(b'?');
        }
    }
    bytes
}

/// Encode `text` with `encoding`, replacing every unmappable character with
/// `?` (the C# replacement-fallback behaviour) instead of the HTML numeric
/// character references `encoding_rs`'s `encode()` emits.
pub fn encode_with_question_replacement(encoding: &'static Encoding, text: &str) -> Vec<u8> {
    use encoding_rs::EncoderResult;

    let mut encoder = encoding.new_encoder();
    let mut output = Vec::with_capacity(text.len());
    let mut rest = text;
    let mut buffer = [0u8; 1024];
    loop {
        let (result, read, written) =
            encoder.encode_from_utf8_without_replacement(rest, &mut buffer, true);
        output.extend_from_slice(&buffer[..written]);
        match result {
            EncoderResult::InputEmpty => break,
            EncoderResult::OutputFull => {
                if read == 0 && written == 0 {
                    break;
                }
                rest = rest.get(read..).unwrap_or("");
            }
            EncoderResult::Unmappable(_) => {
                output.push(b'?');
                let advance = if read > 0 {
                    read
                } else {
                    rest.chars().next().map_or(0, char::len_utf8)
                };
                rest = rest.get(advance..).unwrap_or("");
            }
        }
    }
    output
}

/// The encoding a text input was decoded with, used for reporting and for
/// `--encoding source` output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEncoding {
    /// UTF-8; `bom` records whether a BOM was present and stripped.
    Utf8 { bom: bool },
    /// UTF-16; `little_endian` and `bom` record the BOM/endianness.
    Utf16 { little_endian: bool, bom: bool },
    /// A legacy/named encoding (for example `windows-1252`), no BOM.
    Legacy(String),
}

impl InputEncoding {
    /// The reporting name for `LoadedSubtitle.encoding`.
    pub fn name(&self) -> &str {
        match self {
            InputEncoding::Utf8 { .. } => "utf-8",
            InputEncoding::Utf16 { .. } => "utf-16",
            InputEncoding::Legacy(name) => name,
        }
    }

    /// Decode `bytes` as this input encoding, stripping a BOM when present.
    pub fn decode(&self, bytes: &[u8]) -> String {
        match self {
            InputEncoding::Utf8 { bom } => {
                let body = if *bom { &bytes[3..] } else { bytes };
                decode_utf8(body)
            }
            InputEncoding::Utf16 { little_endian, bom } => {
                let body = if *bom { &bytes[2..] } else { bytes };
                decode_utf16(body, *little_endian)
            }
            InputEncoding::Legacy(name) => Encoding::for_label(name.as_bytes())
                .map(|encoding| encoding.decode(bytes).0.into_owned())
                .unwrap_or_else(|| decode_utf8(bytes)),
        }
    }
}

/// Options controlling how an input is decoded and an output is encoded.
#[derive(Debug, Clone, Default)]
pub struct ConvertOptions {
    /// `--encoding`, resolved. `None` means the C# default (UTF-8 with BOM,
    /// subject to the format/path overrides in [`resolve_output_form`]).
    pub encoding: Option<EncodingForm>,
    /// `--input-encoding-fallback`, resolved. `None` means auto-detect.
    pub input_encoding_fallback: Option<EncodingForm>,
}

/// An error resolving or validating an encoding name.
#[derive(Debug, thiserror::Error)]
pub enum EncodingError {
    #[error(
        "Unknown encoding '{name}' for --encoding. Supported: utf-8, utf-8-bom, utf-8-no-bom, integer code page or encoding name; use 'source' to keep the input encoding."
    )]
    Encoding {
        /// The name the user passed.
        name: String,
    },
    #[error(
        "Unknown encoding '{name}' for --input-encoding-fallback. Supported: utf-8, utf-8-bom, utf-8-no-bom, integer code page or encoding name."
    )]
    InputEncodingFallback {
        /// The name the user passed.
        name: String,
    },
    #[error("UTF-32 BOM input is not supported")]
    Utf32Bom,
}

/// Resolve an encoding name the way the C# `GetEncoding`/`TryGetEncoding` do.
///
/// `allow_source` permits the `source` sentinel (only `--encoding`); the
/// input-encoding-fallback rejects it. `is_fallback` selects which error
/// variant is reported.
pub fn parse_encoding(
    name: &str,
    allow_source: bool,
    is_fallback: bool,
) -> Result<EncodingForm, EncodingError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(unknown(name, is_fallback));
    }
    let lower = trimmed.to_ascii_lowercase();
    if allow_source && lower == "source" {
        return Ok(EncodingForm::Source);
    }
    match lower.as_str() {
        "utf8" | "utf-8" | "utf-8-bom" => Ok(EncodingForm::Utf8WithBom),
        "utf-8-no-bom" | "utf-8-nobom" | "utf8-nobom" => Ok(EncodingForm::Utf8NoBom),
        "utf-16" | "utf-16le" => Ok(EncodingForm::Utf16LeWithBom),
        "utf-16be" => Ok(EncodingForm::Utf16BeWithBom),
        other => {
            if let Ok(code_page) = other.parse::<u32>() {
                return code_page_encoding(code_page).ok_or_else(|| unknown(name, is_fallback));
            }
            if let Some(enc) = Encoding::for_label(other.as_bytes()) {
                if std::ptr::eq(enc, encoding_rs::UTF_8) {
                    return Ok(EncodingForm::Utf8NoBom);
                } else if std::ptr::eq(enc, encoding_rs::UTF_16LE) {
                    return Ok(EncodingForm::Utf16LeWithBom);
                } else if std::ptr::eq(enc, encoding_rs::UTF_16BE) {
                    return Ok(EncodingForm::Utf16BeWithBom);
                } else {
                    return Ok(EncodingForm::Named(enc));
                }
            }
            Err(unknown(name, is_fallback))
        }
    }
}

fn unknown(name: &str, is_fallback: bool) -> EncodingError {
    if is_fallback {
        EncodingError::InputEncodingFallback {
            name: name.to_string(),
        }
    } else {
        EncodingError::Encoding {
            name: name.to_string(),
        }
    }
}

/// Code pages the CLI maps directly. Everything else goes through `encoding_rs`
/// labels.
fn code_page_encoding(code_page: u32) -> Option<EncodingForm> {
    match code_page {
        65001 => Some(EncodingForm::Utf8WithBom),
        1200 => Some(EncodingForm::Utf16LeWithBom),
        1201 => Some(EncodingForm::Utf16BeWithBom),
        1250 => Some(EncodingForm::Named(encoding_rs::WINDOWS_1250)),
        1251 => Some(EncodingForm::Named(encoding_rs::WINDOWS_1251)),
        1252 => Some(EncodingForm::Named(encoding_rs::WINDOWS_1252)),
        1253 => Some(EncodingForm::Named(encoding_rs::WINDOWS_1253)),
        1254 => Some(EncodingForm::Named(encoding_rs::WINDOWS_1254)),
        1255 => Some(EncodingForm::Named(encoding_rs::WINDOWS_1255)),
        1256 => Some(EncodingForm::Named(encoding_rs::WINDOWS_1256)),
        1257 => Some(EncodingForm::Named(encoding_rs::WINDOWS_1257)),
        1258 => Some(EncodingForm::Named(encoding_rs::WINDOWS_1258)),
        874 => Some(EncodingForm::Named(encoding_rs::WINDOWS_874)),
        932 => Some(EncodingForm::Named(encoding_rs::SHIFT_JIS)),
        936 => Some(EncodingForm::Named(encoding_rs::GBK)),
        949 => Some(EncodingForm::Named(encoding_rs::EUC_KR)),
        950 => Some(EncodingForm::Named(encoding_rs::BIG5)),
        // ISO-8859-x: encoding_rs exposes ISO_8859_2..=ISO_8859_16 as statics;
        // ISO-8859-1 and ISO-8859-9 are reached via labels.
        28591 => Encoding::for_label(b"iso-8859-1").map(EncodingForm::Named),
        28592 => Some(EncodingForm::Named(encoding_rs::ISO_8859_2)),
        28593 => Some(EncodingForm::Named(encoding_rs::ISO_8859_3)),
        28594 => Some(EncodingForm::Named(encoding_rs::ISO_8859_4)),
        28595 => Some(EncodingForm::Named(encoding_rs::ISO_8859_5)),
        28596 => Some(EncodingForm::Named(encoding_rs::ISO_8859_6)),
        28597 => Some(EncodingForm::Named(encoding_rs::ISO_8859_7)),
        28598 => Some(EncodingForm::Named(encoding_rs::ISO_8859_8)),
        28599 => Encoding::for_label(b"iso-8859-9").map(EncodingForm::Named),
        _ => None,
    }
}

/// Decode bytes with an already-resolved encoding form (no BOM present; BOMs
/// are handled by the caller before this is called).
pub fn decode_form_bytes(form: EncodingForm, bytes: &[u8]) -> String {
    match form {
        EncodingForm::Utf8WithBom | EncodingForm::Utf8NoBom => decode_utf8(bytes),
        EncodingForm::Utf16LeWithBom => decode_utf16(bytes, true),
        EncodingForm::Utf16BeWithBom => decode_utf16(bytes, false),
        EncodingForm::Named(enc) => enc.decode(bytes).0.into_owned(),
        EncodingForm::Source => decode_utf8(bytes),
    }
}

/// The reporting `InputEncoding` for a resolved form (BOM already stripped by
/// the caller when one was present).
pub fn form_to_input_encoding(form: EncodingForm) -> InputEncoding {
    match form {
        EncodingForm::Utf8WithBom | EncodingForm::Utf8NoBom => InputEncoding::Utf8 { bom: false },
        EncodingForm::Utf16LeWithBom => InputEncoding::Utf16 {
            little_endian: true,
            bom: false,
        },
        EncodingForm::Utf16BeWithBom => InputEncoding::Utf16 {
            little_endian: false,
            bom: false,
        },
        EncodingForm::Named(enc) => InputEncoding::Legacy(enc.name().to_string()),
        EncodingForm::Source => InputEncoding::Utf8 { bom: false },
    }
}

/// Decode bytes as lossy UTF-8.
pub(crate) fn decode_utf8(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Decode bytes as UTF-16 of the given endianness.
pub(crate) fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let (pairs, _remainder) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Port of the C# `LanguageAutoDetect.GetUtf16WithoutByteOrderMark` heuristic:
/// no-BOM UTF-16LE/BE detected by zero-byte distribution. Returns `None` for
/// buffers under 64 bytes or ambiguous content.
pub fn get_utf16_without_bom(bytes: &[u8]) -> Option<bool> {
    let length = bytes.len() - bytes.len() % 2;
    if length < 64 {
        return None;
    }
    let mut even_zeros = 0u64;
    let mut odd_zeros = 0u64;
    for chunk in bytes[..length].as_chunks::<2>().0 {
        if chunk[0] == 0 {
            even_zeros += 1;
        }
        if chunk[1] == 0 {
            odd_zeros += 1;
        }
    }
    let pairs = length / 2;
    let pairs = pairs as f64;
    if even_zeros as f64 > pairs * 0.4 && (odd_zeros as f64) < pairs * 0.02 {
        return Some(false); // big-endian: zeros on even bytes
    }
    if odd_zeros as f64 > pairs * 0.4 && (even_zeros as f64) < pairs * 0.02 {
        return Some(true); // little-endian: zeros on odd bytes
    }
    None
}

/// Port of the C# `LibSEIntegration::LooksLikeUtf8`: at least one valid
/// multi-byte UTF-8 sequence and no invalid sequences, scanning up to the first
/// 500 KB.
pub fn looks_like_utf8(bytes: &[u8]) -> bool {
    let limit = bytes.len().min(500_000);
    let mut utf8_count = 0u64;
    let mut i = 0;
    while i < limit {
        let b = bytes[i];
        if b > 127 {
            if (194..=223).contains(&b) && i + 1 < limit && (128..=191).contains(&bytes[i + 1]) {
                utf8_count += 1;
                i += 1;
            } else if (224..=239).contains(&b)
                && i + 2 < limit
                && (128..=191).contains(&bytes[i + 1])
                && (128..=191).contains(&bytes[i + 2])
            {
                utf8_count += 1;
                i += 2;
            } else if (240..=244).contains(&b)
                && i + 3 < limit
                && (128..=191).contains(&bytes[i + 1])
                && (128..=191).contains(&bytes[i + 2])
                && (128..=191).contains(&bytes[i + 3])
            {
                utf8_count += 1;
                i += 3;
            } else {
                return false;
            }
        }
        i += 1;
    }
    utf8_count > 0
}

/// Determine the input encoding for a text file, mirroring
/// `LibSEIntegration::DetectEncodingWithFallback`.
///
/// `explicit` is the resolved `--encoding` (`None` or `Some(Source)` both mean
/// "detect"); `fallback` is `--input-encoding-fallback`. BOMs are checked first
/// everywhere. An explicit non-source encoding wins over the fallback. Returns
/// an error for UTF-32 BOMs (unsupported rather than silent corruption), and
/// `Ok(None)` for `source` with no fallback when nothing can be detected so the
/// caller keeps the existing `decode_lines` auto-detection.
pub fn decode_text_with_options(
    bytes: &[u8],
    explicit: Option<EncodingForm>,
    fallback: Option<EncodingForm>,
) -> Result<Option<InputEncoding>, EncodingError> {
    // BOMs first (UTF-8, UTF-16LE, UTF-16BE). UTF-32 LE/BE is unsupported.
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok(Some(InputEncoding::Utf8 { bom: true }));
    }
    if bytes.starts_with(&[0xFF, 0xFE, 0, 0]) {
        return Err(EncodingError::Utf32Bom);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return Ok(Some(InputEncoding::Utf16 {
            little_endian: true,
            bom: true,
        }));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return Ok(Some(InputEncoding::Utf16 {
            little_endian: false,
            bom: true,
        }));
    }
    if bytes.starts_with(&[0, 0, 0xFE, 0xFF]) {
        return Err(EncodingError::Utf32Bom);
    }

    // No BOM.
    // An explicit encoding (never `source` here) decodes the bytes directly;
    // the fallback is ignored.
    if let Some(form) = explicit
        && !matches!(form, EncodingForm::Source)
    {
        return Ok(Some(form_to_input_encoding(form)));
    }

    // `--encoding source` or `--input-encoding-fallback`: BOMs already ruled
    // out, so sniff UTF-16 without BOM (first 500 KB, like C#
    // `DetectEncodingWithFallback`), then valid UTF-8, else the fallback.
    let sniff_prefix = &bytes[..bytes.len().min(500_000)];
    if let Some(le) = get_utf16_without_bom(sniff_prefix) {
        return Ok(Some(InputEncoding::Utf16 {
            little_endian: le,
            bom: false,
        }));
    }
    if looks_like_utf8(bytes) {
        return Ok(Some(InputEncoding::Utf8 { bom: false }));
    }
    if let Some(form) = fallback {
        return Ok(Some(form_to_input_encoding(form)));
    }
    // `source` with no fallback and nothing detected: caller uses decode_lines.
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_name_variants() {
        for (name, expected) in [
            ("utf8", EncodingForm::Utf8WithBom),
            ("utf-8", EncodingForm::Utf8WithBom),
            ("utf-8-bom", EncodingForm::Utf8WithBom),
            ("utf-8-no-bom", EncodingForm::Utf8NoBom),
            ("utf-8-nobom", EncodingForm::Utf8NoBom),
            ("utf8-nobom", EncodingForm::Utf8NoBom),
            ("  UTF-8  ", EncodingForm::Utf8WithBom),
        ] {
            assert_eq!(
                parse_encoding(name, true, false).unwrap(),
                expected,
                "{name:?}"
            );
        }
    }

    #[test]
    fn source_sentinel_only_for_encoding() {
        assert_eq!(
            parse_encoding("source", true, false).unwrap(),
            EncodingForm::Source
        );
        assert!(parse_encoding("source", false, true).is_err());
        assert!(parse_encoding("SOURCE", true, false).is_ok());
    }

    #[test]
    fn code_pages() {
        for (name, expected) in [
            ("65001", EncodingForm::Utf8WithBom),
            ("1200", EncodingForm::Utf16LeWithBom),
            ("1201", EncodingForm::Utf16BeWithBom),
            ("1252", EncodingForm::Named(encoding_rs::WINDOWS_1252)),
            ("28595", EncodingForm::Named(encoding_rs::ISO_8859_5)),
        ] {
            assert_eq!(
                parse_encoding(name, true, false).unwrap(),
                expected,
                "{name:?}"
            );
        }
        assert!(parse_encoding("437", true, false).is_err());
        assert!(parse_encoding("99999", true, false).is_err());
    }

    #[test]
    fn named_encodings() {
        assert_eq!(
            parse_encoding("windows-1252", true, false).unwrap(),
            EncodingForm::Named(encoding_rs::WINDOWS_1252)
        );
        assert_eq!(
            parse_encoding("shift_jis", true, false).unwrap(),
            EncodingForm::Named(encoding_rs::SHIFT_JIS)
        );
        assert_eq!(
            parse_encoding("gbk", true, false).unwrap(),
            EncodingForm::Named(encoding_rs::GBK)
        );
        assert_eq!(
            parse_encoding("iso-8859-5", true, false).unwrap(),
            EncodingForm::Named(encoding_rs::ISO_8859_5)
        );
        assert!(parse_encoding("not-an-encoding", true, false).is_err());
        assert!(parse_encoding("not-an-encoding", false, true).is_err());
    }

    #[test]
    fn unknown_name_errors_message() {
        let err = parse_encoding("bogus", true, false).unwrap_err();
        assert!(
            err.to_string()
                .contains("Unknown encoding 'bogus' for --encoding")
        );
        let err = parse_encoding("bogus", false, true).unwrap_err();
        assert!(
            err.to_string()
                .contains("Unknown encoding 'bogus' for --input-encoding-fallback")
        );
    }

    #[test]
    fn decode_bom_and_fallback() {
        // UTF-8 BOM wins.
        let bytes = [0xEF, 0xBB, 0xBF, b'h', b'i'];
        assert!(matches!(
            decode_text_with_options(&bytes, None, None)
                .unwrap()
                .expect("detected"),
            InputEncoding::Utf8 { bom: true }
        ));
        // UTF-16LE BOM.
        let bytes = [0xFF, 0xFE, b'h', 0, b'i', 0];
        assert!(matches!(
            decode_text_with_options(&bytes, None, None)
                .unwrap()
                .expect("detected"),
            InputEncoding::Utf16 {
                little_endian: true,
                bom: true
            }
        ));
        // cp1252 via fallback when not UTF-8.
        let bytes = [b'a', 0xE9, b'b']; // aéB in cp1252
        let enc = decode_text_with_options(
            &bytes,
            None,
            Some(EncodingForm::Named(encoding_rs::WINDOWS_1252)),
        )
        .unwrap()
        .expect("detected");
        assert!(matches!(enc, InputEncoding::Legacy(ref name) if name == "windows-1252"));
    }

    #[test]
    fn utf16_without_bom_sniff() {
        // ASCII-heavy little-endian UTF-16: 32 code units (64 bytes), zeros on
        // odd bytes.
        let mut bytes = Vec::new();
        for i in 0..32u8 {
            bytes.push(b'a' + i % 26);
            bytes.push(0);
        }
        assert_eq!(bytes.len(), 64);
        assert!(matches!(
            decode_text_with_options(&bytes, None, None)
                .unwrap()
                .expect("detected"),
            InputEncoding::Utf16 {
                little_endian: true,
                bom: false
            }
        ));

        // Big-endian: zeros on even bytes.
        let mut be = Vec::new();
        for i in 0..32u8 {
            be.push(0);
            be.push(b'a' + i % 26);
        }
        assert!(matches!(
            decode_text_with_options(&be, None, None)
                .unwrap()
                .expect("detected"),
            InputEncoding::Utf16 {
                little_endian: false,
                bom: false
            }
        ));
    }

    #[test]
    fn looks_like_utf8_scans_every_sequence() {
        // A valid two-byte sequence followed by another two-byte sequence and
        // ASCII; the C# loop advances one byte inside the branch plus the loop
        // increment, so both sequences must be seen.
        assert!(looks_like_utf8("éé".as_bytes()));
        assert!(looks_like_utf8("aé".as_bytes()));
        // A three-byte sequence followed by ASCII must not be misread.
        assert!(looks_like_utf8("€x".as_bytes()));
        // Invalid continuation bytes reject the buffer.
        assert!(!looks_like_utf8(&[0xC3, 0x28]));
        // Pure ASCII is not proof of UTF-8.
        assert!(!looks_like_utf8(b"plain ascii"));
    }

    fn options_with(encoding: Option<EncodingForm>) -> ConvertOptions {
        ConvertOptions {
            encoding,
            input_encoding_fallback: None,
        }
    }

    #[test]
    fn default_output_is_utf8_with_bom() {
        let options = ConvertOptions::default();
        assert_eq!(
            resolve_output_form("SubRip", Some("srt"), &options),
            OutputForm::Utf8WithBom
        );
        assert_eq!(
            resolve_output_form("SubRip", None, &options),
            OutputForm::Utf8WithBom
        );
    }

    #[test]
    fn webvtt_overrides_explicit_encoding() {
        for encoding in [
            None,
            Some(EncodingForm::Utf8NoBom),
            Some(EncodingForm::Named(encoding_rs::WINDOWS_1252)),
            Some(EncodingForm::Source),
        ] {
            assert_eq!(
                resolve_output_form("WebVTT", Some("vtt"), &options_with(encoding)),
                OutputForm::Utf8WithBom,
                "{encoding:?}"
            );
        }
        // Related writers are separate formats and do not get the override.
        for name in ["WebVTT File with line numbers", "WebVTT based thumbnails"] {
            assert_eq!(
                resolve_output_form(
                    name,
                    Some("vtt"),
                    &options_with(Some(EncodingForm::Utf8NoBom))
                ),
                OutputForm::Utf8NoBom,
                "{name}"
            );
            assert_eq!(
                resolve_output_form(name, Some("vtt"), &options_with(None)),
                OutputForm::Utf8WithBom,
                "{name} keeps the default"
            );
        }
    }

    #[test]
    fn itunes_timed_text_is_utf8_without_bom() {
        for encoding in [
            None,
            Some(EncodingForm::Utf8WithBom),
            Some(EncodingForm::Named(encoding_rs::WINDOWS_1252)),
            Some(EncodingForm::Source),
        ] {
            assert_eq!(
                resolve_output_form("iTunes Timed Text", Some("itt"), &options_with(encoding)),
                OutputForm::Utf8NoBom,
                "{encoding:?}"
            );
        }
    }

    #[test]
    fn rtf_extension_forces_ascii_after_format_overrides() {
        let named = options_with(Some(EncodingForm::Named(encoding_rs::WINDOWS_1252)));
        assert_eq!(
            resolve_output_form("F4 Rich Text Format", Some("rtf"), &named),
            OutputForm::Ascii
        );
        assert_eq!(
            resolve_output_form("F4 Rich Text Format", Some("RTF"), &named),
            OutputForm::Ascii
        );
        // The format overrides come first, matching SaveTextFormat's order.
        assert_eq!(
            resolve_output_form("WebVTT", Some("rtf"), &named),
            OutputForm::Utf8WithBom
        );
        assert_eq!(
            resolve_output_form("iTunes Timed Text", Some("rtf"), &named),
            OutputForm::Utf8NoBom
        );
        // A non-RTF extension falls through to the explicit encoding.
        assert_eq!(
            resolve_output_form("F4 Rich Text Format", Some("txt"), &named),
            OutputForm::Named(encoding_rs::WINDOWS_1252)
        );
    }

    #[test]
    fn explicit_encodings_pass_through_without_overrides() {
        for (form, expected) in [
            (EncodingForm::Utf8WithBom, OutputForm::Utf8WithBom),
            (EncodingForm::Utf8NoBom, OutputForm::Utf8NoBom),
            (EncodingForm::Utf16LeWithBom, OutputForm::Utf16LeWithBom),
            (EncodingForm::Utf16BeWithBom, OutputForm::Utf16BeWithBom),
            (
                EncodingForm::Named(encoding_rs::WINDOWS_1250),
                OutputForm::Named(encoding_rs::WINDOWS_1250),
            ),
            (EncodingForm::Source, OutputForm::Source),
        ] {
            assert_eq!(
                resolve_output_form("SubRip", Some("srt"), &options_with(Some(form))),
                expected,
                "{form:?}"
            );
        }
    }

    #[test]
    fn ascii_replaces_each_non_ascii_character_with_one_question_mark() {
        assert_eq!(encode_ascii("café €x"), b"caf? ?x");
        assert_eq!(encode_ascii("plain"), b"plain");
        assert_eq!(encode_ascii(""), b"");
    }

    #[test]
    fn named_encoding_replaces_unmappable_with_question_mark_not_ncr() {
        // U+2603 SNOWMAN has no windows-1252 mapping; encoding_rs::encode
        // would emit an HTML numeric character reference for it.
        let bytes = encode_with_question_replacement(encoding_rs::WINDOWS_1252, "a☃b");
        assert_eq!(bytes, b"a?b");
        // Mappable characters still encode normally (é is 0xE9 in cp1252).
        assert_eq!(
            encode_with_question_replacement(encoding_rs::WINDOWS_1252, "café"),
            [b'c', b'a', b'f', 0xE9]
        );
        assert!(!bytes.contains(&b'&'));
    }

    #[test]
    fn explicit_encoding_ignores_fallback() {
        let bytes = [b'a', 0xE9, b'b']; // not UTF-8
        let enc = decode_text_with_options(
            &bytes,
            Some(EncodingForm::Named(encoding_rs::WINDOWS_1252)),
            Some(EncodingForm::Named(encoding_rs::WINDOWS_1250)),
        )
        .unwrap()
        .expect("detected");
        assert!(matches!(enc, InputEncoding::Legacy(ref name) if name == "windows-1252"));
    }
}
