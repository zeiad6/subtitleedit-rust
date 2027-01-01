//! # Subtitle formats
//!
//! This crate defines the subtitle format system: the `SubtitleFormat` trait that
//! every format implementation must satisfy, and the `FormatRegistry` callers use
//! to discover the formats a build ships.
//!
//! The crate builds on `core` for its data model (`Subtitle`, `Paragraph`,
//! `TimeCode`) so a parsed subtitle can be handed to the edit engine without a
//! conversion step.

pub use core::{Paragraph, Subtitle, TimeCode};

pub mod adobe_encore;
pub mod arib_b24;
pub mod arib_b36;
pub mod assa;
pub mod avid_caption;
pub mod avid_dvd;
pub mod avid_location_markers;
pub mod avidstl;
pub mod aws_transcribe_json;
pub mod belle_nuit;
pub mod canvass_sstg1;
pub mod capmaker_captionate;
pub mod cavena890;
pub mod cc_extractor_timed_transcript;
pub mod chapter_text_formats;
pub mod cheetah;
pub mod csv_family;
pub mod dcinema_xml;
pub mod dfxp_ismt;
pub mod dvb_teletext;
pub mod dvd_studio_pro;
pub mod dvd_subtitle;
pub mod ebu;
pub mod ebu_tt;
pub mod ebuttd;
pub mod edius_markers;
pub mod elr_studio;
pub mod eztitles;
pub mod f4_text;
pub mod fab_subtitler;
pub mod fcp_fcpxml;
pub mod fcp_xmeml;
pub mod heavy_formats_a;
pub mod heavy_formats_b;
pub mod heavy_formats_b2b;
pub mod heavy_formats_e3b;
pub mod image_formats;
pub mod imsc;
pub mod itunes_timed_text;
pub mod jacosub;
pub mod jet_database;
pub mod json_family;
pub mod legacy_misc_formats_e2;
pub mod legacy_xml_json_formats;
mod line_format_helpers;
pub mod lrc;
pub mod lrc_variants;
pub mod maccaption_nci;
mod markup;
pub mod matroska_chapters;
pub mod microdvd;
pub mod midway_inscriber_cgx;
pub mod misc_formats_m2;
pub mod misc_legacy_formats;
pub mod misc_p2_formats;
pub mod mpl2;
pub mod named_formats_w17_a;
pub mod named_formats_w17_b;
pub mod netflix_tt;
pub mod oresme;
pub mod pac;
pub mod pns;
pub mod premiere_markers;
pub mod premiere_prproj;
pub mod quick_time_text;
pub mod realtime;
pub mod rhozet_harmonic;
pub mod rtf_legacy;
pub mod sami;
pub mod sbv;
pub mod scc;
mod scc_html;
mod scc_letters;
mod scc_style;
pub mod scenarist;
pub mod smpte_tt2052;
pub mod softni;
pub mod son;
pub mod sony_dvd_architect;
pub mod spc;
pub mod speechmatics;
pub mod spruce;
pub mod spt;
pub mod srt;
pub mod ssa;
pub mod suburbia;
pub mod subviewer;
pub mod subviewer1;
pub mod swift_text;
pub mod text;
pub mod textst;
pub mod time_codes_only2;
pub mod timed_text_drafts;
pub mod timeline_edl_formats;
pub mod title_exchange_pro;
pub mod tmpegenc_xml;
pub mod tmplayer;
pub mod tmx14;
pub mod transcriber_xml;
pub mod transcript_formats;
pub mod transcript_text_formats;
pub mod tsv;
pub mod ttml;
pub mod turbo_titler;
pub mod twenty_three_json;
pub mod twenty_three_json_embed;
pub mod ulead_subtitle_format;
pub mod unknown_subtitle_100;
pub mod unknown_subtitle_102;
pub mod unknown_subtitle_batch_u1;
pub mod unknown_subtitle_batch_u2;
pub mod unknown_subtitle_batch_u3;
#[allow(
    clippy::collapsible_if,
    clippy::explicit_counter_loop,
    clippy::collapsible_str_replace
)]
pub mod unknown_subtitle_batch_u4;
pub mod unknown_subtitle_batch_u5;
pub mod unknown_subtitle_batch_u6;
pub mod unknown_subtitle_batch_u7;
pub mod unknown_subtitles_a;
pub mod vtt;
pub mod vtt_line_number;
pub mod word_document_reader;
pub mod xml_meta_formats;
pub mod youtube_chapters;
pub mod youtube_timed_text;

use std::fmt;

/// A format identifier, matching the C# SubtitleFormat.Name and SubtitleFormat.Extension.
///
/// Used to categorize and look up subtitle formats by name or file extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatId {
    /// Human-readable name (e.g. "SubRip", "SRT", "ASS").
    pub name: String,
    /// File extension without leading dot (e.g. "srt", "ass", "vtt").
    pub extension: String,
}

impl FormatId {
    /// Create a new FormatId.
    pub fn new(name: String, extension: String) -> Self {
        Self { name, extension }
    }
}

impl fmt::Display for FormatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.extension)
    }
}

/// Error returned when a format operation fails.
#[derive(Clone, Debug, thiserror::Error)]
pub enum FormatError {
    /// The format could not be detected from the given lines.
    #[error("Format not detected")]
    NotDetected,
    /// The format could not load the subtitle from the given lines.
    #[error("Load failed: {0}")]
    LoadFailed(String),
    /// The format could not serialize the subtitle to text.
    #[error("Serialize failed: {0}")]
    SerializeFailed(String),
}

/// Trait that every subtitle format implementation must satisfy.
///
/// Instances are stateless and `Send + Sync`, so one registry can be shared by
/// every file of a batch conversion (see the threading model in
/// `AUDIT/RUST_ARCHITECTURE.md`).
pub trait SubtitleFormat: Send + Sync + 'static {
    /// The file extension associated with this format, without leading dot.
    ///
    /// E.g. "srt", "ass", "vtt", "sub".
    fn extension(&self) -> &str;

    /// Human-readable format name.
    ///
    /// E.g. "SubRip", "Advanced SubStation Alpha".
    fn name(&self) -> &str;

    /// Whether the given lines belong to this format.
    ///
    /// Detection must be lightweight — it must not fully parse the file.
    fn is_mine(&self, lines: &[String], file_name: &str) -> bool;

    /// Parse the given lines into a subtitle instance.
    ///
    /// The caller is responsible for ensuring the subtitle type matches the
    /// expected format model.
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError>;

    /// Serialize the subtitle back into the format's native text representation.
    ///
    /// This is the Rust equivalent of the C# ToText(Subtitle subtitle, string title).
    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError>;
}

/// Trait for formats whose file is binary rather than text.
///
/// The text [`SubtitleFormat`] trait starts from decoded lines, which cannot
/// represent a byte field, a padding marker or a binary header. Formats such as
/// Avid STL and EBU STL are registered here and are detected before the bytes
/// are decoded as text.
pub trait BinarySubtitleFormat: Send + Sync + 'static {
    /// The file extension associated with this format, without leading dot.
    fn extension(&self) -> &str;

    /// Human-readable format name.
    fn name(&self) -> &str;

    /// Whether these bytes belong to this format.
    ///
    /// Detection must be lightweight and must not fully parse the file.
    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool;

    /// Parse the bytes into a subtitle instance.
    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        file_name: &str,
    ) -> Result<(), FormatError>;

    /// Serialize the subtitle into the format's native bytes.
    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError>;
}

/// A module containing the format skeletons that ship with this build.
pub mod formats {
    /// SubRip (SRT) — the real implementation lives in [`crate::srt`].
    pub use crate::srt::Srt;

    /// Advanced SubStation Alpha (ASS) — the real implementation lives in [`crate::assa`].
    pub use crate::assa::Ass;

    /// SubStation Alpha v4 (SSA) — the real implementation lives in [`crate::ssa`].
    pub use crate::ssa::Ssa;

    /// The Final Cut Pro XML family — the real implementations live in
    /// [`crate::fcp_fcpxml`] (the `.fcpxml` identifiers) and
    /// [`crate::fcp_xmeml`] (the `.xml` xmeml identifiers).
    pub use crate::fcp_fcpxml::{FcpXml, FcpXmlVariant};
    pub use crate::fcp_xmeml::{
        FinalCutProImage, FinalCutProTest2Xml, FinalCutProTestXml, FinalCutProXml,
    };

    /// Matroska chapter XML — the real implementation lives in
    /// [`crate::matroska_chapters`].
    pub use crate::matroska_chapters::{Chapter, MatroskaChaptersXml};

    /// Chapter and label text formats — the real implementations live in
    /// [`crate::chapter_text_formats`].
    pub use crate::chapter_text_formats::{AudacityLabels, FfmpegMetadataChapters, OgmChapters};

    /// Cheetah Caption ASC — the real implementation lives in
    /// [`crate::cheetah`].
    pub use crate::cheetah::CheetahCaptionAsc;
    /// Edius 4 marker XML and marker-list CSV formats — the real
    /// implementations live in [`crate::edius_markers`].
    pub use crate::edius_markers::{
        Edius4Frames, Edius4Ms, EdiusMarkerList2Frames, EdiusMarkerList2Ms, EdiusMarkerList3Frames,
        EdiusMarkerList3Ms,
    };

    /// Captionate and Captionate MS — the real implementations live in
    /// [`crate::capmaker_captionate`].
    pub use crate::capmaker_captionate::{Captionate, CaptionateMs};
    /// F4 Text / F4 RTF / F4 Xml — the real implementations live in
    /// [`crate::f4_text`].
    pub use crate::f4_text::{F4Rtf, F4Text, F4Xml};

    /// PAC (Screen Electronics) and UniPac / PAC Unicode — the real
    /// implementation lives in [`crate::pac`].
    pub use crate::pac::{Pac, PacUnicode};

    /// The two Netflix TTML profiles — the real implementations live in [`crate::netflix_tt`].
    pub use crate::netflix_tt::{NetflixImsc11Japanese, NetflixTimedText};

    /// SubUrbia — the real implementation lives in [`crate::suburbia`].
    pub use crate::suburbia::SubUrbia;

    /// YouTube chapters — the real implementation lives in [`crate::youtube_chapters`].
    pub use crate::youtube_chapters::YouTubeChapters;

    /// YouTube timed text (srv3) — the real implementation lives in
    /// [`crate::youtube_timed_text`].
    pub use crate::youtube_timed_text::YouTubeTimedText;

    /// WebVTT — the real implementation lives in [`crate::vtt`].
    pub use crate::vtt::Vtt;

    /// WebVTT with a cue ordinal per timing line — [`crate::vtt_line_number`].
    pub use crate::vtt_line_number::VttWithLineNumber;

    /// YouTube SBV — the real implementation lives in [`crate::sbv`].
    pub use crate::sbv::Sbv;

    /// MicroDVD — the real implementation lives in [`crate::microdvd`].
    pub use crate::microdvd::MicroDvd;

    /// MPlayer2 — the real implementation lives in [`crate::mpl2`].
    pub use crate::mpl2::MPlayer2;

    /// MacCaption 1.0 / NCI Timed Roll Up (text) — the real implementation lives in
    /// [`crate::maccaption_nci`]. `NciCaption` is a binary `.cap` format and is
    /// exposed via [`crate::binary_formats::NciCaption`].
    pub use crate::maccaption_nci::{MacCaption10, NciTimedRollUpCaptions};

    /// TMPlayer — the real implementation lives in [`crate::tmplayer`].
    pub use crate::tmplayer::TmPlayer;

    /// LRC lyrics — the real implementation lives in [`crate::lrc`].
    pub use crate::lrc::Lrc;

    /// LRC lyrics with a three-digit millisecond fraction and LRC lyrics
    /// without end times — the real implementations live in
    /// [`crate::lrc_variants`].
    pub use crate::lrc_variants::{Lrc3DigitsMs, LrcNoEndTime};

    /// The period and colon SoftNi variants — the real implementations live
    /// in [`crate::softni`].
    pub use crate::softni::{SoftNiSub, SoftNicolonSub};

    /// SAMI variants — the base reader/writer lives in [`crate::sami`];
    /// `SamiModern` and `SamiAvDicPlayer` live in
    /// [`crate::legacy_misc_formats_e2`].
    pub use crate::sami::{Sami, SamiYouTube};

    /// Wave 15 pack E2 — the real implementations live in
    /// [`crate::legacy_misc_formats_e2`]. `SamiModern` and `SamiAvDicPlayer`
    /// are registered; `FinalDraftTemplate2`, `Idx` and `Smil30` are
    /// implemented and tested but absent from (or commented out of) the active
    /// C# registry, so they stay unregistered.
    pub use crate::legacy_misc_formats_e2::{
        FinalDraftTemplate2, Idx, SamiAvDicPlayer, SamiModern, Smil30,
    };
    /// Wave 15 formats B: the transcript text formats. The real
    /// implementations live in [`crate::transcript_text_formats`].
    pub use crate::transcript_text_formats::{
        WhisperRaw, WhisperRaw2, YouTubeTranscript, YouTubeTranscriptOneLine,
    };

    /// SubViewer 2.0 — the real implementation lives in [`crate::subviewer`].
    pub use crate::subviewer::SubViewer2;

    /// EBU-TT-D — the real implementation lives in [`crate::ebuttd`].
    pub use crate::ebuttd::EbuTtD;

    /// EBU-TT Part 1 — the real implementation lives in [`crate::ebu_tt`].
    pub use crate::ebu_tt::EbuTt;

    /// RTF legacy — the real implementations live in [`crate::rtf_legacy`].
    pub use crate::rtf_legacy::{Rtf1, Rtf2};

    /// SMPTE-TT 2052 — the real implementation lives in [`crate::smpte_tt2052`].
    pub use crate::smpte_tt2052::SmpteTt2052;

    /// TTML 1.0 / DFXP — the real implementation lives in [`crate::ttml`].
    pub use crate::ttml::Ttml;

    /// DFXP Basic (`.dfxp`) and ISMT DFXP / HBO GO (`.ismt`) — the real
    /// implementations live in [`crate::dfxp_ismt`].
    pub use crate::dfxp_ismt::{DfxpBasic, IsmtDfxp};

    /// RealText — the real implementation lives in [`crate::realtime`].
    pub use crate::realtime::RealTime;

    /// Scenarist Closed Captions — the real implementation lives in [`crate::scc`].
    pub use crate::scc::ScenaristClosedCaptions;

    /// Scenarist Closed Captions on the 29.97 drop-frame clock — [`crate::scc`].
    pub use crate::scc::ScenaristClosedCaptionsDropFrame;

    /// Scenarist — the real implementation lives in [`crate::scenarist`].
    pub use crate::scenarist::Scenarist;

    /// Sony DVD Architect — the real implementation lives in
    /// [`crate::sony_dvd_architect`].
    pub use crate::sony_dvd_architect::{
        SonyDvdArchitect, SonyDvdArchitectExplicitDuration, SonyDvdArchitectLineAndDuration,
        SonyDvdArchitectLineDurationLength, SonyDvdArchitectTabs, SonyDvdArchitectWithLineNumbers,
    };

    /// Swift text format variants, ported from C# SubtitleFormats.
    pub use crate::swift_text::{
        SwiftInterchange2, SwiftText, SwiftTextLineNOAndDur, SwiftTextLineNumber,
    };

    /// Timed Text draft 2006-04 — the real implementation lives in
    /// [`crate::timed_text_drafts`].
    pub use crate::timed_text_drafts::TimedText200604;

    /// Timed Text draft 2006-10 — the real implementation lives in
    /// [`crate::timed_text_drafts`].
    pub use crate::timed_text_drafts::TimedText200610;

    /// Timed Text IMSC 1.1 — the real implementation lives in [`crate::imsc`].
    pub use crate::imsc::TimedTextImsc11;

    /// Timed Text IMSC Rosetta — the real implementation lives in [`crate::imsc`].
    pub use crate::imsc::TimedTextImscRosetta;

    /// iTunes Timed Text — the real implementation lives in
    /// [`crate::itunes_timed_text`].
    pub use crate::itunes_timed_text::ItunesTimedText;

    /// Timed Text No Namespace — the real implementation lives in [`crate::timed_text_drafts`].
    pub use crate::timed_text_drafts::TimedTextNoNs;

    /// The six Adobe Encore line layouts — the real implementation lives in
    /// [`crate::adobe_encore`].
    pub use crate::adobe_encore::{AdobeEncore, AdobeEncoreVariant};

    /// Avid Caption and Avid Caption Drop Frame — the real implementation
    /// lives in [`crate::avid_caption`].
    pub use crate::avid_caption::AvidCaption;

    /// Avid DVD — the real implementation lives in [`crate::avid_dvd`].
    pub use crate::avid_dvd::AvidDvd;

    /// Avid location markers — the real implementation lives in
    /// [`crate::avid_location_markers`].
    pub use crate::avid_location_markers::AvidLocationMarkers;

    /// Adobe Premiere markers — the real implementation lives in
    /// [`crate::premiere_markers`].
    pub use crate::premiere_markers::AdobePremiereMarkers;

    /// Adobe Premiere project XML — the real implementation lives in
    /// [`crate::premiere_prproj`].
    pub use crate::premiere_prproj::AdobePremierePrProj;

    /// JACOsub — the real implementation lives in [`crate::jacosub`].
    pub use crate::jacosub::JacoSub;

    /// Spruce Subtitle File and Spruce Subtitle With Space — the real
    /// implementation lives in [`crate::spruce`].
    pub use crate::spruce::Spruce;

    /// SubViewer 1.0 — the real implementation lives in [`crate::subviewer1`].
    pub use crate::subviewer1::SubViewer1;

    /// The eight C# `.csv` identifiers — the real implementations live in
    /// [`crate::csv_family`].
    pub use crate::csv_family::{Csv, Csv2, Csv3, Csv4, Csv5, CsvDaVinci, CsvExcel, CsvNuendo};

    /// Tsv1 and Tsv2 — the real implementations live in [`crate::tsv`].
    pub use crate::tsv::{Tsv1, Tsv2};

    /// AWS Transcribe JSON — the real implementation lives in
    /// [`crate::aws_transcribe_json`].
    pub use crate::aws_transcribe_json::AwsTranscribeJson;
    /// Belle Nuit Subtitler — the real implementation lives in
    /// [`crate::belle_nuit`].
    pub use crate::belle_nuit::BelleNuitSubtitler;
    /// CCExtractor Timed Transcript — the real implementation lives in
    /// [`crate::cc_extractor_timed_transcript`].
    pub use crate::cc_extractor_timed_transcript::CcExtractorTimedTranscript;
    /// D-Cinema interop and SMPTE XML — the real implementations live
    /// in [`crate::dcinema_xml`].
    pub use crate::dcinema_xml::{
        DCinemaInterop, DCinemaSmpte2007, DCinemaSmpte2010, DCinemaSmpte2014,
    };
    /// The five DVD Studio Pro variants — the real implementations live in
    /// [`crate::dvd_studio_pro`].
    pub use crate::dvd_studio_pro::{
        DvdStudioPro, DvdStudioProSpace, DvdStudioProSpaceGraphic, DvdStudioProSpaceOne,
        DvdStudioProSpaceOneSemicolon,
    };
    /// DVDSubtitle, DVD Subtitle System and DV Subtitle — the real
    /// implementations live in [`crate::dvd_subtitle`].
    pub use crate::dvd_subtitle::{DvSubtitle, DvdSubtitle, DvdSubtitleSystem};
    /// ELR Studio closed caption and print formats — the real implementations
    /// live in [`crate::elr_studio`].
    pub use crate::elr_studio::{ELRStudioClosedCaption, ElrPrint};
    /// EZT XML (`.eztxml`) — the real implementation lives in [`crate::eztitles`].
    pub use crate::eztitles::EZTSubtitlesProject;
    /// FAB Subtitler — the real implementation lives in [`crate::fab_subtitler`].
    pub use crate::fab_subtitler::FabSubtitler;
    /// JSON subtitle family (Wave 13) — real implementations in [`crate::json_family`].
    pub use crate::json_family::{
        JsonAeneas, JsonArchtime, JsonSubtitle, JsonTed, JsonType2, JsonType3, JsonType4,
        JsonType5, JsonType6, JsonType7, JsonType8, JsonType8b, JsonType9, JsonType10, JsonType11,
        JsonType12, JsonType13, JsonType14, JsonType15, JsonType16, JsonType17, JsonType18,
        JsonType19, JsonType20, JsonType21, JsonType22, JsonType23, JsonType24, JsonTypeOnlyLoad1,
        JsonTypeOnlyLoad2, JsonTypeOnlyLoad3, JsonTypeOnlyLoad4, JsonTypeOnlyLoad5,
        JsonTypeOnlyLoad6,
    };
    /// Line-oriented text formats ported from C# SubtitleFormats: the
    /// implementations live in their own modules under [`crate`].
    pub use crate::midway_inscriber_cgx::MidwayInscriberCGX;
    /// Wave 16 formats M2: Grid 608, InqScribe 1.1, nVivo transcript, Otter AI
    /// transcription, PE2, Smart Titler, TED Caption 2.0, Titra and Zero G.
    /// The real implementations live in [`crate::misc_formats_m2`]; TSB4 and
    /// Wincaps W32 are binary and are re-exported from [`crate::binary_formats`].
    pub use crate::misc_formats_m2::{
        Grid608, InqScribe, NVivoTranscript, OtterAi, Pe2, SmartTitler, Ted20, Titra, ZeroG,
    };
    /// Legacy text formats from C# SubtitleFormats: dl/dd span, DigiBeta.
    pub use crate::misc_legacy_formats::{DigiBeta, DlDd};
    /// AQTitle, BDN Xml, Bilibili json, Caraoke Xml — Wave 12 misc pack 2.
    pub use crate::misc_p2_formats::{AQTitle, BdnXml, Bilibili, CaraokeXml};
    pub use crate::oresme::Oresme;
    pub use crate::quick_time_text::QuickTimeText;
    /// Rhozet Harmonic and Rhozet Harmonic Image — the real implementations live in
    /// [`crate::rhozet_harmonic`].
    pub use crate::rhozet_harmonic::{RhozetHarmonic, RhozetHarmonicImage};
    pub use crate::son::Son;
    pub use crate::spc::Spc;
    pub use crate::speechmatics::Speechmatics;
    pub use crate::time_codes_only2::TimeCodesOnly2;
    pub use crate::title_exchange_pro::TitleExchangePro;
    /// TMPGEnc VME — the real implementation lives in [`crate::tmpegenc_xml`].
    pub use crate::tmpegenc_xml::TmpegEncXml;
    /// TMX 1.4 — the real implementation lives in [`crate::tmx14`].
    pub use crate::tmx14::Tmx14;
    /// Transcriber XML — the real implementation lives in [`crate::transcriber_xml`].
    pub use crate::transcriber_xml::TranscriberXml;
    /// TurboTitler — the real implementation lives in [`crate::turbo_titler`].
    pub use crate::turbo_titler::TurboTitler;
    /// TwentyThree json — the real implementation lives in [`crate::twenty_three_json`].
    pub use crate::twenty_three_json::TwentyThreeJson;
    /// TwentyThree json embed — the real implementation lives in [`crate::twenty_three_json_embed`].
    pub use crate::twenty_three_json_embed::TwentyThreeJsonEmbed;
    // Wave 13 heavy formats A (text/xml). C# refs in heavy_formats_a.rs.
    pub use crate::heavy_formats_a::{
        LambdaCap, MsOfficeWorkbook, PListCaption, ProjectionSubtitleList, StructuredTitles,
        SubtitleEditorProject, TmpegEncAW5, TmpegEncText, UniversalSubtitleFormat, Utx, UtxFrames,
        VidIcelandic, Xif, Xmp, YouTubeAnnotations,
    };
    // Wave 13 heavy formats B (text). C# refs in heavy_formats_b.rs.
    pub use crate::heavy_formats_b::{MagicVideoTitler, Rdf1, RxMarker, Wsb};
    // Wave 13b heavy formats B part 2 (text). C# refs in heavy_formats_b2b.rs.
    pub use crate::heavy_formats_b2b::{
        PhoenixSubtitle, PinnacleImpression, PlayCaptionsFreeEditor,
    };
    // Wave 16 format pack E3b: OpenDVT and Oresme Docx document are text XML
    // formats; IaiSub is binary and is exported from `binary_formats` below.
    // C# refs in heavy_formats_e3b.rs.
    /// ARIB B-36 (`.1HD`/`.2hd`/`.1sd`/`.2sd`) — read-only path-reading format
    /// backed by the ARIB STD-B24 decoder in [`crate::arib_b24`].
    pub use crate::arib_b36::AribB36;
    pub use crate::heavy_formats_e3b::{OpenDvt, OresmeDocXDocument};
    /// Wave 13b image formats — the real implementations live in
    /// [`crate::image_formats`].
    pub use crate::image_formats::{
        SatBoxPng, SeImageHtmlIndex, SonicDvdProducer, SonicScenaristBitmaps, SpuImage,
        TimedTextBase64Image, TimedTextImage, WebVttThumbnail,
    };
    /// Wave 15 pack A: legacy XML/JSON subtitle formats. The real
    /// implementations live in [`crate::legacy_xml_json_formats`].
    pub use crate::legacy_xml_json_formats::{
        ESubXf, FlvCoreCuePoints, Gremots, NkhCuePoints, PodcastIndexer, TranscriptiveJson,
        TwentyThreeJsonEmbedWebSrt, VideoIndexerJson, VocapiaSplit, WistiaJson,
    };
    /// Wave 17 named formats A — the real implementations live in
    /// [`crate::named_formats_w17_a`].
    pub use crate::named_formats_w17_a::{
        AbcIViewer, AdobeAfterEffectsFtme, Cappella, CaptionAssistant, CaptionsInc,
    };
    /// Wave 17 named formats B — the real implementations live in
    /// [`crate::named_formats_w17_b`].
    pub use crate::named_formats_w17_b::{Dost, Drtic, Eeg708, Footage, Fte, GpacTtxt};
    /// Blu-ray TextST — the real implementation lives in [`crate::textst`].
    pub use crate::textst::TextSt;
    /// Wave 15 pack C: Timeline ascii/footage and the EDL marker family -
    /// the real implementations live in [`crate::timeline_edl_formats`].
    /// `TimelineMvt` and `Ultech130` are binary and exposed via
    /// [`crate::binary_formats`].
    pub use crate::timeline_edl_formats::{
        DaVinciResolveMarkerEdl, Edl, ImageLogicAutocaption, KanopyHtml, KaraokeCdgCreatorText,
        MacSub, MediaTransData, QubeMasterImport, TimelineAscii, TimelineFootageAscii,
    };
    /// CLQTT JSON, Google Play json and HoliStar Json — the real
    /// implementations live in [`crate::transcript_formats`].
    pub use crate::transcript_formats::{ClqttJson, GooglePlayJson, HollyStarJson};
    /// Ulead subtitle format — the real implementation lives in [`crate::ulead_subtitle_format`].
    pub use crate::ulead_subtitle_format::UleadSubtitleFormat;
    /// Unknown 100 — the real implementation lives in [`crate::unknown_subtitle_100`].
    pub use crate::unknown_subtitle_100::UnknownSubtitle100;
    /// Unknown 102 — the real implementation lives in [`crate::unknown_subtitle_102`].
    pub use crate::unknown_subtitle_102::UnknownSubtitle102;
    /// Unknown 37 … Unknown 47 — the real implementations live in
    /// [`crate::unknown_subtitle_batch_u1`].
    pub use crate::unknown_subtitle_batch_u1::{
        UnknownSubtitle37, UnknownSubtitle38, UnknownSubtitle39, UnknownSubtitle40,
        UnknownSubtitle41, UnknownSubtitle42, UnknownSubtitle43, UnknownSubtitle44,
        UnknownSubtitle45, UnknownSubtitle46, UnknownSubtitle47,
    };
    /// Unknown 48 … Unknown 58 — the real implementations live in
    /// [`crate::unknown_subtitle_batch_u2`].
    pub use crate::unknown_subtitle_batch_u2::{
        UnknownSubtitle48, UnknownSubtitle49, UnknownSubtitle50, UnknownSubtitle51,
        UnknownSubtitle52, UnknownSubtitle53, UnknownSubtitle54, UnknownSubtitle55,
        UnknownSubtitle56, UnknownSubtitle57, UnknownSubtitle58,
    };
    /// Wave 16 formats U3: Unknown 59 … Unknown 69. The real
    /// implementations live in [`crate::unknown_subtitle_batch_u3`].
    pub use crate::unknown_subtitle_batch_u3::{
        UnknownSubtitle59, UnknownSubtitle60, UnknownSubtitle61, UnknownSubtitle62,
        UnknownSubtitle63, UnknownSubtitle64, UnknownSubtitle65, UnknownSubtitle66,
        UnknownSubtitle67, UnknownSubtitle68, UnknownSubtitle69,
    };
    /// Unknown 70 … Unknown 80 — the real implementations live in
    /// [`crate::unknown_subtitle_batch_u4`].
    pub use crate::unknown_subtitle_batch_u4::{
        UnknownSubtitle70, UnknownSubtitle71, UnknownSubtitle72, UnknownSubtitle73,
        UnknownSubtitle74, UnknownSubtitle75, UnknownSubtitle76, UnknownSubtitle77,
        UnknownSubtitle78, UnknownSubtitle79, UnknownSubtitle80,
    };
    /// Wave 16 formats U5: Unknown 81 … Unknown 92. The real
    /// implementations live in [`crate::unknown_subtitle_batch_u5`].
    pub use crate::unknown_subtitle_batch_u5::{
        UnknownSubtitle81, UnknownSubtitle83, UnknownSubtitle84, UnknownSubtitle85,
        UnknownSubtitle86, UnknownSubtitle87, UnknownSubtitle88, UnknownSubtitle89,
        UnknownSubtitle90, UnknownSubtitle91, UnknownSubtitle92,
    };
    /// Unknown 93 … Unknown 99 and Unknown 101 — the real implementations
    /// live in [`crate::unknown_subtitle_batch_u6`].
    pub use crate::unknown_subtitle_batch_u6::{
        UnknownSubtitle93, UnknownSubtitle94, UnknownSubtitle95, UnknownSubtitle96,
        UnknownSubtitle97, UnknownSubtitle98, UnknownSubtitle99, UnknownSubtitle101,
    };
    /// Unknown 103 … Unknown 108 — the real implementations live in
    /// [`crate::unknown_subtitle_batch_u7`].
    pub use crate::unknown_subtitle_batch_u7::{
        UnknownSubtitle103, UnknownSubtitle104, UnknownSubtitle105, UnknownSubtitle106,
        UnknownSubtitle107, UnknownSubtitle108,
    };
    /// Unknown 1 … Unknown 36 — the real implementations live in
    /// [`crate::unknown_subtitles_a`].
    pub use crate::unknown_subtitles_a::{
        UnknownSubtitle1, UnknownSubtitle2, UnknownSubtitle3, UnknownSubtitle4, UnknownSubtitle5,
        UnknownSubtitle6, UnknownSubtitle7, UnknownSubtitle8, UnknownSubtitle9, UnknownSubtitle10,
        UnknownSubtitle11, UnknownSubtitle12, UnknownSubtitle13, UnknownSubtitle14,
        UnknownSubtitle15, UnknownSubtitle16, UnknownSubtitle17, UnknownSubtitle18,
        UnknownSubtitle19, UnknownSubtitle20, UnknownSubtitle21, UnknownSubtitle22,
        UnknownSubtitle23, UnknownSubtitle24, UnknownSubtitle25, UnknownSubtitle26,
        UnknownSubtitle27, UnknownSubtitle28, UnknownSubtitle29, UnknownSubtitle30,
        UnknownSubtitle31, UnknownSubtitle32, UnknownSubtitle33, UnknownSubtitle34,
        UnknownSubtitle35, UnknownSubtitle36,
    };
    /// Wave 13b XML metadata formats — the real implementations live in
    /// [`crate::xml_meta_formats`].
    pub use crate::xml_meta_formats::{
        CombinedXml, FilmEditXml, FlashXml, IssXml, NinsightXml, SmilTimesheetData, TimeXml,
        TimeXml2, TimedImagesXml, TimedText200604CData, TimedText200604Ooyala, UTSubtitleXml,
    };
}

/// The binary formats that ship with this build.
pub mod binary_formats {
    /// Avid STL — the real implementation lives in [`crate::avidstl`].
    pub use crate::avidstl::AvidStl;
    /// CANVASs SSTG1 (`.sdb`) — the real implementation lives in
    /// [`crate::canvass_sstg1`].
    pub use crate::canvass_sstg1::CanvassSstg1;
    /// CapMaker Plus — the real implementation lives in [`crate::capmaker_captionate`].
    pub use crate::capmaker_captionate::CapMakerPlus;
    /// Cavena 890 — the real implementation lives in [`crate::cavena890`].
    pub use crate::cavena890::Cavena890;
    /// Cheetah Caption and Cheetah Caption Old — the real implementations
    /// live in [`crate::cheetah`].
    pub use crate::cheetah::{CheetahCaption, CheetahCaptionOld};
    /// DVB Teletext — the real implementation lives in [`crate::dvb_teletext`].
    pub use crate::dvb_teletext::DvbTeletext;
    /// EBU STL — the real implementation lives in [`crate::ebu`].
    pub use crate::ebu::EbuStl;
    /// EZTitles binary (`.ezt`) — the real implementation lives in [`crate::eztitles`].
    pub use crate::eztitles::EZTitlesBinary;
    /// IAI subtitle (`.sub`) — the real implementation lives in
    /// [`crate::heavy_formats_e3b`].
    pub use crate::heavy_formats_e3b::IaiSub;
    /// Video CD DAT — the real implementation lives in
    /// [`crate::legacy_misc_formats_e2`].
    pub use crate::legacy_misc_formats_e2::VideoCdDat;
    /// Wave 15 pack A binary formats — the real implementations live in
    /// [`crate::legacy_xml_json_formats`].
    pub use crate::legacy_xml_json_formats::{Ayato, Chk};
    /// NCI Caption (.cap) — the real implementation lives in [`crate::maccaption_nci`].
    pub use crate::maccaption_nci::NciCaption;
    /// TSB4 (`.sub`) and Wincaps W32 (`.w32`) — the real implementations live
    /// in [`crate::misc_formats_m2`].
    pub use crate::misc_formats_m2::{Tsb4, WinCaps32};
    /// CMAF Text (`.cmft`) — the real implementation lives in
    /// [`crate::misc_legacy_formats`].
    pub use crate::misc_legacy_formats::Cmaft;
    /// PNS — the real implementation lives in [`crate::pns`].
    pub use crate::pns::Pns;
    /// Timeline mvt and Ultech 1.30 — the real implementations live in
    /// [`crate::timeline_edl_formats`].
    pub use crate::timeline_edl_formats::{TimelineMvt, Ultech130};
}

/// The binary formats this build knows about, and detection over them.
///
/// A caller holding raw file bytes asks this registry before decoding them as
/// text; an EBU STL or Avid STL file is not valid UTF-8 and would otherwise be
/// damaged by the text decoder.
pub struct BinaryFormatRegistry;

impl BinaryFormatRegistry {
    /// Build the set of binary formats.
    pub fn all() -> Vec<Box<dyn BinarySubtitleFormat>> {
        // Avid stays first: both formats share `.stl`, and the desktop picks
        // the first writer for a new file. EBU is detected by its own GSI
        // header, which Avid rejects.
        vec![
            Box::new(binary_formats::AvidStl),
            Box::new(binary_formats::EbuStl),
            // PAC (Screen Electronics) carries its own `.pac` / `.fpc`
            // extension and 21-byte header, so it cannot collide with the STL
            // pair above and is listed before the Softiture formats.
            Box::new(pac::Pac),
            Box::new(pac::PacUnicode),
            // The two Softiture/DVD Studio Pro records carry their own
            // extension and their own byte shape, so they cannot collide with
            // the formats above.
            Box::new(spt::Spt),
            Box::new(spt::Sptx),
            // DVB Teletext carries its own `.dvbttx` extension and Manzanita
            // preamble, so it cannot collide with the records above.
            Box::new(dvb_teletext::DvbTeletext),
            // The Cheetah pair shares `.cap` and is appended last so no
            // earlier format loses the writer its extension resolves to.
            // The pair is told apart by shape — the new variant's EA 22
            // scan against the old variant's EA 10 header and parse rule —
            // in the C# binary registry's order.
            Box::new(binary_formats::CheetahCaption),
            Box::new(binary_formats::CheetahCaptionOld),
            // CapMaker Plus carries its own `.cap` binary extension and marker
            // byte, so it cannot collide with the formats above.
            Box::new(binary_formats::CapMakerPlus),
            // NCI Caption (.cap) is a binary record format with CAPT magic.
            Box::new(binary_formats::NciCaption),
            // EZTitles binary carries its own `.ezt` extension and EZTZ zlib
            // magic; it is appended last so no earlier binary writer moves.
            Box::new(eztitles::EZTitlesBinary),
            // Cavena 890 carries its own `.890` extension and a distinctive
            // header shape (language IDs at bytes 146-147, font names at 187-192/246-251),
            // so it cannot collide with the formats above.  The detector checks the
            // extension, size window, language‑ID bytes and font‑name bytes before
            // scanning paragraph records, making false-claims practically impossible.
            Box::new(cavena890::Cavena890),
            // CMAF Text (.cmft) is load-only; it carries its own extension and
            // is appended after Cavena 890 so no existing binary claim moves.
            Box::new(misc_legacy_formats::Cmaft),
            // PNS carries its own `.pns` extension and distinctive byte-shape,
            // so it cannot collide with the formats above.
            Box::new(binary_formats::Pns),
            // Timeline mvt (TPF magic) and Ultech 1.30 (ULTECH magic, 512-byte
            // header) carry their own extensions and byte shapes, so they
            // cannot collide with the formats above.
            Box::new(binary_formats::TimelineMvt),
            Box::new(binary_formats::Ultech130),
            // Video CD DAT is a load-only binary format carrying its own
            // `.dat` extension and MPEG pack signature; appended last so no
            // existing binary claim moves.
            Box::new(binary_formats::VideoCdDat),
            // Wave 15 pack A binary formats: Ayato carries its own `.aya`
            // extension and CHK its own `.chk` extension; both appended last so
            // no earlier binary claim moves.
            Box::new(binary_formats::Ayato),
            Box::new(binary_formats::Chk),
            // IAI subtitle carries its own `.sub` extension and the IAI_SUBT
            // magic at byte 0, so it cannot collide with the records above;
            // appended last so no earlier binary claim or writer moves.
            Box::new(binary_formats::IaiSub),
            // Wave 16 formats M2: TSB4 (`.sub`, `TSB4` magic) and Wincaps W32
            // (`.w32`, `FCX` header) are content-detected binary containers.
            // Appended last so the `.sub` writer stays IAI subtitle.
            Box::new(binary_formats::Tsb4),
            Box::new(binary_formats::WinCaps32),
            // CANVASs SSTG1 (`.sdb`) is a read-only Jet 4 database carrying
            // its own signature; appended last so no existing binary claim
            // moves.
            Box::new(binary_formats::CanvassSstg1),
        ]
    }

    /// Format ids for every registered binary format, in registration order.
    pub fn format_ids() -> Vec<FormatId> {
        Self::all()
            .iter()
            .map(|format| FormatId::new(format.name().to_string(), format.extension().to_string()))
            .collect()
    }

    /// Look up the first binary format that claims these bytes.
    pub fn detect_best(bytes: &[u8], file_name: &str) -> Option<Box<dyn BinarySubtitleFormat>> {
        Self::all()
            .into_iter()
            .find(|format| format.is_mine_bytes(bytes, file_name))
    }
}

/// The formats that ship with the application, and the detection helpers over
/// them. This is the Rust registry; the C# `FormatRegistry` still enumerates
/// 429 identifiers, and `AUDIT/FEATURE_PARITY.md` tracks the difference.
pub struct FormatRegistry;

impl FormatRegistry {
    /// Build the set of formats this build knows about.
    ///
    /// Built once and shared: the instances are stateless, so a single registry
    /// can serve every file of a batch conversion.
    pub fn all() -> Vec<Box<dyn SubtitleFormat>> {
        vec![
            // Specific containers claim before the looser text formats: a
            // SubViewer file must not be taken for SBV just because both use a
            // `hh:mm:ss.ff,hh:mm:ss.ff` line.
            Box::new(formats::Sami),
            // EBU-TT-D is a TTML profile: its marker must win before the
            // generic TTML handler claims the document.
            Box::new(formats::EbuTtD),
            Box::new(formats::EbuTt),
            // Both Netflix profiles are TTML 1.0 documents carrying a
            // Netflix-specific marker, and both must be asked before the
            // generic TTML handler claims their namespace. They sit after the
            // EBU-TT readers, which stay first for `.xml` and keep the writer
            // a Save-As to that extension resolves to.
            Box::new(formats::NetflixTimedText),
            Box::new(formats::NetflixImsc11Japanese),
            // IMSC 1.1 and Rosetta are TTML 1.0 profiles with their own markers;
            // they must be asked before the generic TTML handler.
            Box::new(formats::TimedTextImsc11),
            Box::new(formats::TimedTextImscRosetta),
            Box::new(formats::Ttml),
            // The two early TTML drafts have their own namespaces; both generic
            // TTML handlers above reject them before this point.
            Box::new(formats::TimedText200604),
            Box::new(formats::TimedText200610),
            // Timed Text No Namespace has no xmlns; it must be asked after the
            // namespaced profiles but before the loose text fallbacks.
            Box::new(formats::TimedTextNoNs),
            // A Premiere Pro project is an XML document, so its two markers
            // must be asked before any generic XML or text reader claims it.
            Box::new(formats::AdobePremierePrProj),
            // The Final Cut Pro family in the C# registry's order: the xmeml
            // base first (it is the only one reading `<generatoritem>`), then
            // the shape readers that claim by element and any version, then
            // the versioned 1.2–1.14 readers that claim by exact root version,
            // then the two xmeml test documents and the read-only image walk.
            // The C# `FinalCutProXmlName` marker is a bare `<title`, which an
            // EBU-TT-D document can carry too; EBU-TT-D is asked earlier in
            // this list, so a distribution profile never reaches here as a
            // title.
            Box::new(formats::FinalCutProXml::new()),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::XmlXXml)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::XmlGap)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::XmlName)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::ChapterMarker)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml13)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml14)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml14Text)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::XmlCaptions)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml15)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml16)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml17)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml18)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml19)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml110)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml111)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml112)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml113)),
            Box::new(formats::FcpXml::new(formats::FcpXmlVariant::Xml114)),
            Box::new(formats::FinalCutProTestXml::new()),
            Box::new(formats::FinalCutProTest2Xml::new()),
            // The read-only image walk sits last: its C# writer is a stub, so
            // it refuses to write, and nothing else may claim a clipitem list.
            Box::new(formats::FinalCutProImage::new()),
            // Matroska chapters has its own XML root and atom markers, so it
            // cannot claim TTML or FCP XML. It stays after the existing XML
            // writers: `.xml` is shared, and the registry's first `.xml`
            // writer remains EBU-TT-D for Save As and CLI extension lookup.
            Box::new(formats::MatroskaChaptersXml),
            Box::new(formats::RealTime),
            // The non-drop reader stays first so it remains the `.scc` writer;
            // its detector refuses `;` time codes, which leaves drop-frame
            // files to the variant below.
            Box::new(formats::ScenaristClosedCaptions),
            Box::new(formats::ScenaristClosedCaptionsDropFrame),
            // Scenarist shares `.txt` with TMPlayer, whose loose
            // `HH:MM:SS:text` shape also matches a Scenarist cue line. The
            // specific reader must be asked first.
            Box::new(formats::Scenarist::new()),
            Box::new(formats::SubViewer2),
            Box::new(formats::SubViewer1),
            // A Grid 608 caption is SubRip-shaped (numbered blocks with
            // `hh:mm:ss,mmm --> hh:mm:ss,mmm` timing lines), so the SubRip
            // reader above would claim it as 15 grid rows of text. Grid 608's
            // detector is gated on a well-formed 96-column grid row, which
            // plain SubRip never carries, so it is asked first.
            Box::new(formats::Grid608),
            Box::new(formats::Srt),
            // SSA v4 registers before ASSA: ASSA's detector claims any `.ssa`
            // file, so an SSA reader placed after it would never be asked. This
            // one refuses `ScriptType: v4.00+`, which leaves those files to
            // ASSA below.
            Box::new(formats::Ssa),
            Box::new(formats::Ass),
            // Plain WebVTT stays first so it remains the `.vtt` writer (the
            // registry resolves a new file to the first format for the
            // extension); its detector refuses `WEBVTT FILE`, which leaves
            // those files to the numbered reader below.
            Box::new(formats::Vtt),
            Box::new(formats::VttWithLineNumber),
            Box::new(formats::Sbv),
            // The frame-based formats carry a marker or a shape of their own,
            // but their `hh:mm:ss:ff` times also parse as a loose TMPlayer
            // line. They must be asked before TMPlayer for detection to work.
            Box::new(formats::AvidCaption::new(false)),
            Box::new(formats::AvidCaption::new(true)),
            // Avid DVD is another `hh:mm:ss:ff` `.txt` cue list, and an Avid
            // location-marker file is another `.txt` cue list whose marker line
            // is looser still. Both must be asked before the Adobe Encore,
            // MicroDVD and TMPlayer fallbacks below.
            Box::new(formats::AvidDvd),
            Box::new(formats::AvidLocationMarkers),
            Box::new(formats::Spruce::new(false)),
            Box::new(formats::Spruce::new(true)),
            // Sony DVD Architect shares `.sub` with MicroDVD and SubViewer, and
            // its `hh:mm:ss:cs - hh:mm:ss:cs` line is also a loose TMPlayer
            // line. It is specific enough to claim before those fallbacks.
            Box::new(formats::SonyDvdArchitect),
            // Sony variants: explicit duration, tabs, and line numbers all share `.sub`
            // and use centisecond or millisecond clocks. They must be registered
            // after the base format so the base claims first for its specific shape.
            Box::new(formats::SonyDvdArchitectExplicitDuration),
            Box::new(formats::SonyDvdArchitectTabs),
            Box::new(formats::SonyDvdArchitectWithLineNumbers),
            // Line-and-duration formats use `.txt` extension and frame clocks at 23.976 fps.
            // They have a distinctive header so they won't collide with other `.txt` formats.
            Box::new(formats::SonyDvdArchitectLineAndDuration),
            Box::new(formats::SonyDvdArchitectLineDurationLength),
            Box::new(formats::JacoSub::new()),
            Box::new(formats::AdobeEncore::new(
                formats::AdobeEncoreVariant::Standard,
            )),
            Box::new(formats::AdobeEncore::new(
                formats::AdobeEncoreVariant::LineTabNewLine,
            )),
            Box::new(formats::AdobeEncore::new(
                formats::AdobeEncoreVariant::LineTabs,
            )),
            Box::new(formats::AdobeEncore::new(formats::AdobeEncoreVariant::Tabs)),
            Box::new(formats::AdobeEncore::new(
                formats::AdobeEncoreVariant::WithLineNumbers,
            )),
            Box::new(formats::AdobeEncore::new(
                formats::AdobeEncoreVariant::WithLineNumbersNtsc,
            )),
            Box::new(formats::MicroDvd),
            Box::new(formats::MPlayer2),
            // PE2's `hh:mm:ss:ff text` lines also parse as a loose TMPlayer
            // cue, so the `#PE2`-gated reader is asked before TMPlayer. It sits
            // after Scenarist (the first `.txt` writer) so Save As to `.txt`
            // still resolves to Scenarist.
            Box::new(formats::Pe2),
            Box::new(formats::TmPlayer),
            // A Premiere marker list is a CSV whose first line is a fixed
            // header, so nothing else claims it; it sits with the other plain
            // text readers.
            Box::new(formats::AdobePremiereMarkers),
            // SubUrbia is a JSON document, and YouTube chapters another `.txt`
            // cue list whose clock is looser than Scenarist's. Both are asked
            // after the existing `.txt` readers so those keep the writer the
            // shared extensions resolve to.
            Box::new(formats::SubUrbia),
            Box::new(formats::YouTubeChapters),
            // A YouTube timed text document is an XML file with its own closing
            // element, so it is claimed by that marker before any of the text
            // fallbacks below can take its `<p>` cue line for theirs.
            Box::new(formats::YouTubeTimedText),
            Box::new(formats::Lrc),
            // The C# CSV family and the TSV pair close the plain-text readers.
            // They sit last so no existing format loses a file it claims
            // today, and the `.csv` writer stays Adobe Premiere Markers
            // (registered above), so a Save As to `.csv` is unchanged. Within
            // the family the C# reader order is kept — the stricter dialects
            // (Csv2's number column, Csv3's two time columns, the header-gated
            // Excel and Nuendo) are asked before the looser ones. Tsv1 is the
            // first `.tsv` registration and therefore the `.tsv` writer;
            // Tsv2 stays reachable by name.
            Box::new(formats::Csv),
            Box::new(formats::Csv2),
            Box::new(formats::Csv3),
            Box::new(formats::Csv4),
            Box::new(formats::Csv5),
            Box::new(formats::CsvDaVinci),
            Box::new(formats::CsvExcel),
            Box::new(formats::CsvNuendo),
            Box::new(formats::Tsv1),
            Box::new(formats::Tsv2),
            // Chapter text formats are point lists: Audacity labels and OGM
            // chapters share `.txt` with the cue readers above, and FFmpeg
            // metadata chapters carry their own `.ffmeta` extension. They are
            // asked after the cue and TSV readers so those keep their claims
            // (an integer `start<TAB>end<TAB>text` row is also an Audacity
            // label) and the shared extension writer stays unchanged.
            Box::new(formats::AudacityLabels),
            Box::new(formats::FfmpegMetadataChapters),
            Box::new(formats::OgmChapters),
            // DVDSubtitle, DVD Subtitle System and DV Subtitle close the
            // registry: their shapes are distinct (`{T` blocks, `//` line
            // joins, `c 1` frame lines), and asking them last keeps the
            // shared-extension writers unchanged — the first `.sub` writer
            // stays SubViewer 2.0 and the first `.txt` writer stays
            // Scenarist.
            Box::new(formats::DvdSubtitle),
            Box::new(formats::DvdSubtitleSystem),
            Box::new(formats::DvSubtitle),
            // Wave 12 misc pack 2: appended at the end so existing extension-writer
            // lookups stay unchanged. BDN XML (.xml) is detection-only for real BDN
            // documents and must not precede existing .xml writers/readers.
            Box::new(formats::AQTitle),
            Box::new(formats::BdnXml),
            Box::new(formats::Bilibili),
            Box::new(formats::CaraokeXml),
            // The five DVD Studio Pro variants close the registry: they share
            // `.stl` with Spruce (registered above) and with the binary EBU/Avid
            // STL readers, so they are asked last and keep no existing claim.
            // Their cue-shape detectors are distinct per variant.
            Box::new(formats::DvdStudioPro),
            Box::new(formats::DvdStudioProSpace),
            Box::new(formats::DvdStudioProSpaceGraphic),
            Box::new(formats::DvdStudioProSpaceOne),
            Box::new(formats::DvdStudioProSpaceOneSemicolon),
            // Swift text format variants close the registry so existing
            // shared-extension (`.txt`) writers and detectors keep their
            // earlier claims. Line-number variants are asked before plain
            // Swift text; Interchange V2 uses its own `.sif` extension.
            Box::new(formats::SwiftTextLineNumber),
            Box::new(formats::SwiftTextLineNOAndDur),
            Box::new(formats::SwiftText),
            Box::new(formats::SwiftInterchange2),
            // Cheetah Caption ASC carries its own `.asc` extension and its
            // `** Caption Number` marker, so it is appended last: no
            // existing format loses a file it claims today, and the
            // shared-extension writer lookup is unchanged.
            Box::new(formats::CheetahCaptionAsc),
            // Edius XML and CSV marker formats are appended after the existing
            // readers so the shared `.xml` and `.csv` writers keep their first
            // registered format; detection itself is gated on Edius markers.
            Box::new(formats::Edius4Frames),
            Box::new(formats::Edius4Ms),
            Box::new(formats::EdiusMarkerList2Frames),
            Box::new(formats::EdiusMarkerList2Ms),
            Box::new(formats::EdiusMarkerList3Frames),
            Box::new(formats::EdiusMarkerList3Ms),
            // Captionate carries the `.xml` extension with `timeformat>hh:mm:ss:ff/30`;
            // Captionate MS carries the same extension with `timeformat>ms`.
            // They are asked after the existing `.xml` readers so those keep the
            // shared writer that Save As and CLI extension lookup resolve to.
            Box::new(formats::Captionate),
            Box::new(formats::CaptionateMs),
            // F4 transcript family (audiotranskription.de): plain text, RTF and
            // XML containers sharing the same `#HH:MM:SS-d#` end-time stamps.
            // Registered last so existing `.txt`/`.xml`/`.rtf` writers and
            // detections remain unchanged; detection is extension + content gated.
            Box::new(formats::F4Text),
            Box::new(formats::F4Rtf),
            Box::new(formats::F4Xml),
            Box::new(formats::RhozetHarmonic),
            Box::new(formats::RhozetHarmonicImage),
            // ELR Studio closes the registry: the print list is another loose
            // `.txt` cue list, and the closed caption container is claimed by
            // its own binary header and extensions.
            Box::new(formats::ELRStudioClosedCaption),
            Box::new(formats::ElrPrint),
            // D-Cinema interop and the SMPTE variants close the registry:
            // all are `.xml` formats with roots of their own (DCSubtitle /
            // SubtitleReel) that reject every earlier XML shape, so the
            // first `.xml` writer above (EBU-TT-D) is unchanged. The SMPTE
            // order follows C# (2007, 2010, 2014): a namespace-less
            // SubtitleReel is claimed by all three and resolves to 2007.
            Box::new(formats::DCinemaInterop),
            Box::new(formats::DCinemaSmpte2007),
            Box::new(formats::DCinemaSmpte2010),
            Box::new(formats::DCinemaSmpte2014),
            // DFXP Basic and ISMT DFXP are appended last without reordering any
            // existing entry, so existing detection/writer resolution is unchanged.
            Box::new(formats::DfxpBasic),
            Box::new(formats::IsmtDfxp),
            // MacCaption 1.0 / NCI caption family (ported from C# MacCaption10.cs,
            // NciCaption.cs, NciTimedRollUpCaptions.cs).
            Box::new(formats::MacCaption10),
            Box::new(formats::NciTimedRollUpCaptions),
            // EZT XML has a unique `.eztxml` extension and an `<EZTSubtitlesProject>`
            // marker; it is appended last so every earlier `.xml` writer stays first.
            Box::new(formats::EZTSubtitlesProject),
            // iTunes Timed Text is appended last: it shares the TTML
            // namespace with the generic TTML handler, and its `.itt`
            // extension is its own.
            Box::new(formats::ItunesTimedText),
            // The SoftNi pair and the two LRC variants close the registry in
            // the C# order. They sit at the very end so no existing format
            // loses a file it claims today and the shared `.sub` / `.lrc`
            // writers stay the ones registered above.
            Box::new(formats::SoftNiSub),
            Box::new(formats::SoftNicolonSub),
            Box::new(formats::Lrc3DigitsMs),
            Box::new(formats::LrcNoEndTime),
            Box::new(formats::TmpegEncXml),
            // Wave 12: SMPTE-TT 2052 and the RTF legacy pair close the
            // registry in the C# order; they sit at the very end so existing
            // shared-extension writers (`.xml`, `.rtf`) keep their claims.
            Box::new(formats::SmpteTt2052),
            Box::new(formats::Rtf1),
            Box::new(formats::Rtf2),
            // Wave 13 transcript pack: AWS Transcribe JSON, CCExtractor
            // Timed Transcript and the transcript formats module. They are
            // appended last so existing `.json`, `.txt`/`.ttxt` and `.xml`
            // writer lookups keep their earlier claims.
            Box::new(formats::AwsTranscribeJson),
            Box::new(formats::CcExtractorTimedTranscript),
            Box::new(formats::ClqttJson),
            Box::new(formats::GooglePlayJson),
            Box::new(formats::HollyStarJson),
            // Wave 14 line-oriented text formats: appended last so no earlier
            // shared-extension writer or detector changes. Each detector is
            // gated on its own marker (a tab-separated clock pair, an image
            // suffix, a `<time=...>` pair, a `<start> <end>` suffix, an `&`/`#`
            // cue, a `{QTtext}` header, a comma/tab clock pair or a brace
            // block), so it cannot claim an earlier format's file.
            Box::new(formats::TimeCodesOnly2),
            Box::new(formats::Son),
            Box::new(formats::MidwayInscriberCGX),
            Box::new(formats::Speechmatics),
            Box::new(formats::Spc),
            Box::new(formats::QuickTimeText),
            Box::new(formats::TitleExchangePro),
            Box::new(formats::Oresme),
            // Wave 14: FAB Subtitler stays after the line-oriented formats so
            // existing `.txt` writers keep their earlier claims.
            Box::new(formats::FabSubtitler),
            // Wave 14 F3 text formats (minimal batch): appended last so existing
            // shared-extension writer lookups remain unchanged.
            Box::new(formats::TurboTitler),
            Box::new(formats::UnknownSubtitle100),
            Box::new(formats::UnknownSubtitle102),
            Box::new(formats::UleadSubtitleFormat),
            Box::new(formats::Tmx14),
            Box::new(formats::TranscriberXml),
            Box::new(formats::TwentyThreeJson),
            Box::new(formats::TwentyThreeJsonEmbed),
            // Wave 13 heavy formats A: appended last so existing shared-extension
            // writer/detector claims stay unchanged.
            Box::new(formats::Utx),
            Box::new(formats::UtxFrames),
            Box::new(formats::VidIcelandic),
            Box::new(formats::TmpegEncText),
            Box::new(formats::TmpegEncAW5),
            Box::new(formats::StructuredTitles),
            Box::new(formats::UniversalSubtitleFormat),
            Box::new(formats::Xif),
            Box::new(formats::Xmp),
            Box::new(formats::YouTubeAnnotations),
            Box::new(formats::PListCaption),
            Box::new(formats::ProjectionSubtitleList),
            Box::new(formats::SubtitleEditorProject),
            Box::new(formats::LambdaCap),
            Box::new(formats::MsOfficeWorkbook),
            // Wave 13: JSON family formats. Appended at the end so existing
            // shared-extension (`.json`/`.txt`) writers and detectors keep
            // their earlier claims. Load-only formats are included for
            // detection/loading; their writers return a typed refusal.
            Box::new(formats::JsonAeneas),
            Box::new(formats::JsonArchtime),
            Box::new(formats::JsonTed),
            Box::new(formats::JsonSubtitle),
            Box::new(formats::JsonType2),
            Box::new(formats::JsonType3),
            Box::new(formats::JsonType4),
            Box::new(formats::JsonType5),
            Box::new(formats::JsonType6),
            Box::new(formats::JsonType7),
            Box::new(formats::JsonType8),
            Box::new(formats::JsonType8b),
            Box::new(formats::JsonType9),
            Box::new(formats::JsonType10),
            Box::new(formats::JsonType11),
            Box::new(formats::JsonType12),
            Box::new(formats::JsonType13),
            Box::new(formats::JsonType14),
            Box::new(formats::JsonType15),
            Box::new(formats::JsonType16),
            Box::new(formats::JsonType17),
            Box::new(formats::JsonType18),
            Box::new(formats::JsonType19),
            Box::new(formats::JsonType20),
            Box::new(formats::JsonType21),
            Box::new(formats::JsonType22),
            Box::new(formats::JsonType23),
            Box::new(formats::JsonType24),
            Box::new(formats::JsonTypeOnlyLoad1),
            Box::new(formats::JsonTypeOnlyLoad2),
            Box::new(formats::JsonTypeOnlyLoad3),
            Box::new(formats::JsonTypeOnlyLoad4),
            Box::new(formats::JsonTypeOnlyLoad5),
            Box::new(formats::JsonTypeOnlyLoad6),
            // Wave 13 unknown family pack A (Unknown 1 … Unknown 36): appended
            // last so every shared-extension writer and detector registered
            // above keeps its earlier claim.
            Box::new(formats::UnknownSubtitle1),
            Box::new(formats::UnknownSubtitle2),
            Box::new(formats::UnknownSubtitle3),
            Box::new(formats::UnknownSubtitle4),
            Box::new(formats::UnknownSubtitle5),
            Box::new(formats::UnknownSubtitle6),
            Box::new(formats::UnknownSubtitle7),
            Box::new(formats::UnknownSubtitle8),
            Box::new(formats::UnknownSubtitle9),
            Box::new(formats::UnknownSubtitle10),
            Box::new(formats::UnknownSubtitle11),
            Box::new(formats::UnknownSubtitle12),
            Box::new(formats::UnknownSubtitle13),
            Box::new(formats::UnknownSubtitle14),
            Box::new(formats::UnknownSubtitle15),
            Box::new(formats::UnknownSubtitle16),
            Box::new(formats::UnknownSubtitle17),
            Box::new(formats::UnknownSubtitle18),
            Box::new(formats::UnknownSubtitle19),
            Box::new(formats::UnknownSubtitle20),
            Box::new(formats::UnknownSubtitle21),
            Box::new(formats::UnknownSubtitle22),
            Box::new(formats::UnknownSubtitle23),
            Box::new(formats::UnknownSubtitle24),
            Box::new(formats::UnknownSubtitle25),
            Box::new(formats::UnknownSubtitle26),
            Box::new(formats::UnknownSubtitle27),
            Box::new(formats::UnknownSubtitle28),
            Box::new(formats::UnknownSubtitle29),
            Box::new(formats::UnknownSubtitle30),
            Box::new(formats::UnknownSubtitle31),
            Box::new(formats::UnknownSubtitle32),
            Box::new(formats::UnknownSubtitle33),
            Box::new(formats::UnknownSubtitle34),
            Box::new(formats::UnknownSubtitle35),
            Box::new(formats::UnknownSubtitle36),
            // Wave 13 heavy formats B: Magic Video Titler, WSB, Rdf1, RX marker.
            // Note: Spc is exported from spc.rs module and already registered at Wave 14.
            // Appended last so existing shared-extension (.txt, .xml) writers and detectors
            // keep their earlier claims. WSB and Rdf1 are load-only.
            Box::new(formats::MagicVideoTitler),
            Box::new(formats::Wsb),
            Box::new(formats::Rdf1),
            Box::new(formats::RxMarker),
            // Wave 13b XML/image formats: appended last so every
            // shared-extension writer and detector registered above keeps
            // its earlier claim. The C# CanvassSstg1 stays out of this
            // registry: it reads a binary Jet (Access) database this crate
            // has no parser for, and faking it would claim the wrong files.
            Box::new(formats::TimeXml),
            Box::new(formats::TimeXml2),
            Box::new(formats::UTSubtitleXml),
            Box::new(formats::FilmEditXml),
            Box::new(formats::TimedImagesXml),
            Box::new(formats::CombinedXml),
            Box::new(formats::FlashXml),
            Box::new(formats::IssXml),
            Box::new(formats::NinsightXml),
            Box::new(formats::SmilTimesheetData),
            Box::new(formats::TimedText200604CData),
            Box::new(formats::TimedText200604Ooyala),
            Box::new(formats::SpuImage),
            Box::new(formats::SeImageHtmlIndex),
            Box::new(formats::SonicDvdProducer),
            Box::new(formats::SonicScenaristBitmaps),
            Box::new(formats::SatBoxPng),
            Box::new(formats::TimedTextImage),
            Box::new(formats::TimedTextBase64Image),
            Box::new(formats::WebVttThumbnail),
            // Misc legacy text formats from C# (Wave 13 misc): appended last
            // so existing shared-extension writer/detector claims stay unchanged.
            Box::new(formats::DlDd),
            Box::new(formats::DigiBeta),
            // Wave 13b heavy formats B part 2: appended last so existing
            // shared-extension (.txt) writer and detector claims stay unchanged.
            Box::new(formats::PhoenixSubtitle),
            Box::new(formats::PinnacleImpression),
            Box::new(formats::PlayCaptionsFreeEditor),
            // Wave 15 pack C: Timeline ascii/footage, the EDL pair,
            // QubeMasterPro, MediaTransData, Kanopy Html, Image Logic
            // Autocaption, MacSub and Karaoke CDG Creator text. Appended last
            // so every earlier shared-extension writer and detector keeps its
            // claim; the DaVinci marker reader (strict `|M:` gate) is asked
            // before the generic EDL reader that shares `.edl`.
            Box::new(formats::DaVinciResolveMarkerEdl),
            Box::new(formats::Edl),
            Box::new(formats::QubeMasterImport),
            Box::new(formats::TimelineAscii),
            Box::new(formats::TimelineFootageAscii),
            Box::new(formats::MediaTransData),
            Box::new(formats::ImageLogicAutocaption),
            Box::new(formats::KanopyHtml),
            Box::new(formats::MacSub),
            Box::new(formats::KaraokeCdgCreatorText),
            // Wave 15 pack E2: the SAMI subclass variants are appended last so
            // the base SAMI reader keeps its claim on `.smi`; `SamiYouTube`
            // follows `SamiModern` so the C# precedence is preserved for a
            // closed-form `<SYNC>` document.
            Box::new(formats::SamiModern),
            Box::new(formats::SamiAvDicPlayer),
            Box::new(formats::SamiYouTube),
            // Wave 15 formats B: the transcript text formats. Appended last
            // so existing shared-extension writers and detectors keep their
            // claims; each detector is gated on its own cue shape.
            Box::new(formats::YouTubeTranscript),
            Box::new(formats::YouTubeTranscriptOneLine),
            Box::new(formats::WhisperRaw),
            Box::new(formats::WhisperRaw2),
            // Wave 15 pack A: legacy XML/JSON formats, appended last so every
            // earlier shared-extension writer and detector keeps its claim.
            Box::new(formats::ESubXf),
            Box::new(formats::FlvCoreCuePoints),
            Box::new(formats::NkhCuePoints),
            Box::new(formats::VocapiaSplit),
            Box::new(formats::VideoIndexerJson),
            Box::new(formats::TranscriptiveJson),
            Box::new(formats::WistiaJson),
            Box::new(formats::PodcastIndexer),
            Box::new(formats::Gremots),
            Box::new(formats::TwentyThreeJsonEmbedWebSrt),
            // Wave 16 format pack E3b: OpenDVT and Oresme Docx document share
            // `.xml` with the writers above, so they are appended last to keep
            // every earlier claim and the EBU-TT-D `.xml` writer unchanged.
            // Each is gated on its own marker (OpenDVT / `<w:tc>`), and the
            // Oresme reader additionally requires a row to load.
            Box::new(formats::OpenDvt),
            Box::new(formats::OresmeDocXDocument),
            // Wave 16 formats U2: Unknown 48 … Unknown 58. Appended last so
            // every earlier shared-extension (.txt, .rtf) writer and detector
            // keeps its claim; the C# registry order is preserved inside the
            // batch (Unknown 55 is asked before Unknown 58, which reads any
            // text between bracket lines).
            Box::new(formats::UnknownSubtitle48),
            Box::new(formats::UnknownSubtitle49),
            Box::new(formats::UnknownSubtitle50),
            Box::new(formats::UnknownSubtitle51),
            Box::new(formats::UnknownSubtitle52),
            Box::new(formats::UnknownSubtitle53),
            Box::new(formats::UnknownSubtitle54),
            Box::new(formats::UnknownSubtitle55),
            Box::new(formats::UnknownSubtitle56),
            Box::new(formats::UnknownSubtitle57),
            Box::new(formats::UnknownSubtitle58),
            // Wave 16 batch u6: Unknown 93 … Unknown 99 and Unknown 101,
            // appended last so every earlier shared-extension (.txt/.rtf)
            // writer and detector keeps its claim. Unknown 96 refuses
            // Unknown 97-shaped lines, mirroring the C# IsMine.
            Box::new(formats::UnknownSubtitle93),
            Box::new(formats::UnknownSubtitle94),
            Box::new(formats::UnknownSubtitle95),
            Box::new(formats::UnknownSubtitle96),
            Box::new(formats::UnknownSubtitle97),
            Box::new(formats::UnknownSubtitle98),
            Box::new(formats::UnknownSubtitle99),
            Box::new(formats::UnknownSubtitle101),
            // Wave 16 formats U5: Unknown 81 … Unknown 92, appended last so
            // every existing shared-extension writer/detector keeps its claim.
            Box::new(formats::UnknownSubtitle81),
            Box::new(formats::UnknownSubtitle83),
            Box::new(formats::UnknownSubtitle84),
            Box::new(formats::UnknownSubtitle85),
            Box::new(formats::UnknownSubtitle86),
            Box::new(formats::UnknownSubtitle87),
            Box::new(formats::UnknownSubtitle88),
            Box::new(formats::UnknownSubtitle89),
            Box::new(formats::UnknownSubtitle90),
            Box::new(formats::UnknownSubtitle91),
            Box::new(formats::UnknownSubtitle92),
            // Wave 16 formats M2: InqScribe 1.1, nVivo transcript, Otter AI,
            // Smart Titler, TED Caption 2.0, Titra and Zero G. Appended last
            // so every earlier shared-extension (`.txt`/`.tek`/`.ted`/`.zeg`)
            // writer and detector keeps its claim; Grid 608 and PE2 are
            // inserted earlier because SubRip and TMPlayer would otherwise
            // claim their files. TED Caption 2.0 reads the file itself.
            Box::new(formats::InqScribe),
            Box::new(formats::NVivoTranscript),
            Box::new(formats::OtterAi),
            Box::new(formats::SmartTitler),
            Box::new(formats::Ted20),
            Box::new(formats::Titra),
            Box::new(formats::ZeroG),
            // Wave 16 formats U3: Unknown 59 … Unknown 69, appended last so
            // every earlier shared-extension (.txt/.xml) writer and detector
            // keeps its claim. The C# registry order is preserved inside the
            // batch.
            Box::new(formats::UnknownSubtitle59),
            Box::new(formats::UnknownSubtitle60),
            Box::new(formats::UnknownSubtitle61),
            Box::new(formats::UnknownSubtitle62),
            Box::new(formats::UnknownSubtitle63),
            Box::new(formats::UnknownSubtitle64),
            Box::new(formats::UnknownSubtitle65),
            Box::new(formats::UnknownSubtitle66),
            Box::new(formats::UnknownSubtitle67),
            Box::new(formats::UnknownSubtitle68),
            Box::new(formats::UnknownSubtitle69),
            // Wave 16 formats U4: Unknown 70 … Unknown 80, appended last so
            // every existing shared-extension writer/detector keeps its claim.
            Box::new(formats::UnknownSubtitle70),
            Box::new(formats::UnknownSubtitle71),
            Box::new(formats::UnknownSubtitle72),
            Box::new(formats::UnknownSubtitle73),
            Box::new(formats::UnknownSubtitle74),
            Box::new(formats::UnknownSubtitle75),
            Box::new(formats::UnknownSubtitle76),
            Box::new(formats::UnknownSubtitle77),
            Box::new(formats::UnknownSubtitle78),
            Box::new(formats::UnknownSubtitle79),
            Box::new(formats::UnknownSubtitle80),
            // Belle Nuit Subtitler (`.stp`) is a plist-style XML document whose
            // root must be `<xmldict>`; the extension is unique, so it sits
            // last and cannot steal another format's writer or detector.
            Box::new(formats::BelleNuitSubtitler),
            // Wave 17 formats B: GpacTtxt, Dost, Drtic, Eeg708, Footage, Fte.
            // Appended last so every earlier shared-extension writer and
            // detector keeps its claim; the C# registry order is preserved
            // inside the batch. Dost and Fte are read-only (C# ToText returns
            // "Not implemented" and throws NotImplementedException).
            Box::new(formats::GpacTtxt),
            Box::new(formats::Dost),
            Box::new(formats::Drtic),
            Box::new(formats::Eeg708),
            Box::new(formats::Footage),
            Box::new(formats::Fte),
            // Wave 17 formats A: AbcIViewer, AdobeAfterEffectsFtme, Cappella,
            // CaptionAssistant, CaptionsInc. Appended last so every earlier
            // shared-extension (.xml) writer and detector keeps its claim;
            // CaptionsInc is a path-reading text format whose writer returns
            // SerializeFailed because C# ToText returns "Not supported!".
            Box::new(formats::AbcIViewer),
            Box::new(formats::AdobeAfterEffectsFtme),
            Box::new(formats::Cappella),
            Box::new(formats::CaptionAssistant),
            Box::new(formats::CaptionsInc),
            // Blu-ray TextST is a path-reading text format (the C# `TextST`
            // extends the text base and loads `.m2ts`/`.textst` by file path).
            // Appended last so no earlier writer or detector is affected; its
            // writer returns SerializeFailed because the C# ToText throws
            // NotImplementedException.
            Box::new(formats::TextSt),
            // Wave 17 formats U1: Unknown 37 … Unknown 47. Appended last so
            // every earlier shared-extension (.txt/.rtf/.xml) writer and
            // detector keeps its claim; the C# registry order is preserved
            // inside the batch.
            Box::new(formats::UnknownSubtitle37),
            Box::new(formats::UnknownSubtitle38),
            Box::new(formats::UnknownSubtitle39),
            Box::new(formats::UnknownSubtitle40),
            Box::new(formats::UnknownSubtitle41),
            Box::new(formats::UnknownSubtitle42),
            Box::new(formats::UnknownSubtitle43),
            Box::new(formats::UnknownSubtitle44),
            Box::new(formats::UnknownSubtitle45),
            Box::new(formats::UnknownSubtitle46),
            Box::new(formats::UnknownSubtitle47),
            // ARIB B-36 (`.1HD`/`.2hd`/`.1sd`/`.2sd`) — read-only path-reading
            // format. Appended after Unknown 47; its C# ToText throws
            // NotImplementedException.
            Box::new(formats::AribB36),
            // Wave 17 formats U7: Unknown 103 … Unknown 108. Appended last so
            // every earlier shared-extension (.txt/.html) writer and detector
            // keeps its claim; C# registry order is preserved inside the batch.
            Box::new(formats::UnknownSubtitle103),
            Box::new(formats::UnknownSubtitle104),
            Box::new(formats::UnknownSubtitle105),
            Box::new(formats::UnknownSubtitle106),
            Box::new(formats::UnknownSubtitle107),
            Box::new(formats::UnknownSubtitle108),
        ]
    }

    /// Format ids for every registered format, in registration order.
    pub fn format_ids() -> Vec<FormatId> {
        Self::all()
            .iter()
            .map(|format| FormatId::new(format.name().to_string(), format.extension().to_string()))
            .collect()
    }

    /// Look up the first format that claims the given lines.
    ///
    /// Returns `None` when no registered format matches; the caller then decides
    /// whether to fall back to a plain-text dump or report `FormatError::NotDetected`.
    pub fn detect_best(lines: &[String], file_name: &str) -> Option<Box<dyn SubtitleFormat>> {
        Self::all()
            .into_iter()
            .find(|f| f.is_mine(lines, file_name))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> String {
        text.to_string()
    }

    #[test]
    fn the_registry_lists_the_shipped_formats() {
        let ids = FormatRegistry::format_ids();
        assert_eq!(
            ids,
            vec![
                FormatId::new("SAMI".to_string(), "smi".to_string()),
                FormatId::new("EBU-TT-D".to_string(), "xml".to_string()),
                FormatId::new("EBU-TT".to_string(), "xml".to_string()),
                FormatId::new("Netflix Timed Text".to_string(), "dfxp".to_string()),
                FormatId::new("Netflix IMSC 1.1 Japanese".to_string(), "xml".to_string()),
                FormatId::new("Timed Text IMSC 1.1".to_string(), "xml".to_string()),
                FormatId::new("Timed Text IMSC Rosetta".to_string(), "imscr".to_string()),
                FormatId::new("Timed Text 1.0".to_string(), "ttml".to_string()),
                FormatId::new("Timed Text draft 2006-04".to_string(), "xml".to_string()),
                FormatId::new("Timed Text draft 2006-10".to_string(), "xml".to_string()),
                FormatId::new("Timed Text No Namespace".to_string(), "xml".to_string()),
                FormatId::new("Adobe Premiere PrProj Xml".to_string(), "xml".to_string()),
                FormatId::new("Final Cut Pro Xml".to_string(), "xml".to_string()),
                FormatId::new("Final Cut Pro X Xml".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Xml Gap".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml Name".to_string(), "fcpxml".to_string()),
                FormatId::new(
                    "Final Cut Pro X Chapter Marker".to_string(),
                    "fcpxml".to_string()
                ),
                FormatId::new("Final Cut Pro Xml 1.3".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.4".to_string(), "fcpxml".to_string()),
                FormatId::new(
                    "Final Cut Pro Xml 1.4 Text".to_string(),
                    "fcpxml".to_string()
                ),
                FormatId::new(
                    "Final Cut Pro Xml Captions".to_string(),
                    "fcpxml".to_string()
                ),
                FormatId::new("Final Cut Pro Xml 1.5".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.6".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.7".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.8".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.9".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.10".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.11".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.12".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.13".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Xml 1.14".to_string(), "fcpxml".to_string()),
                FormatId::new("Final Cut Pro Test Xml".to_string(), "xml".to_string()),
                FormatId::new("Final Cut Pro Test2 Xml".to_string(), "xml".to_string()),
                FormatId::new("Final Cut Pro Image".to_string(), "xml".to_string()),
                FormatId::new("Matroska chapters".to_string(), "xml".to_string()),
                FormatId::new("RealTime".to_string(), "rt".to_string()),
                FormatId::new("Scenarist Closed Captions".to_string(), "scc".to_string()),
                FormatId::new(
                    "Scenarist Closed Captions Drop Frame".to_string(),
                    "scc".to_string()
                ),
                FormatId::new("Scenarist".to_string(), "txt".to_string()),
                FormatId::new("SubViewer 2.0".to_string(), "sub".to_string()),
                FormatId::new("SubViewer 1.0".to_string(), "sub".to_string()),
                FormatId::new("Grid 608".to_string(), "g608".to_string()),
                FormatId::new("SubRip".to_string(), "srt".to_string()),
                FormatId::new("Sub Station Alpha".to_string(), "ssa".to_string()),
                FormatId::new("Advanced SubStation Alpha".to_string(), "ass".to_string()),
                FormatId::new("WebVTT".to_string(), "vtt".to_string()),
                FormatId::new(
                    "WebVTT File with line numbers".to_string(),
                    "vtt".to_string()
                ),
                FormatId::new("YouTube sbv".to_string(), "sbv".to_string()),
                FormatId::new("Avid Caption".to_string(), "txt".to_string()),
                FormatId::new("Avid Caption Drop Frame".to_string(), "txt".to_string()),
                FormatId::new("Avid DVD".to_string(), "txt".to_string()),
                FormatId::new("Avid Loc Markers".to_string(), "txt".to_string()),
                FormatId::new("Spruce Subtitle File".to_string(), "stl".to_string()),
                FormatId::new("Spruce Subtitle With Space".to_string(), "stl".to_string()),
                FormatId::new("Sony DVDArchitect".to_string(), "sub".to_string()),
                FormatId::new(
                    "Sony DVDArchitect Explicit duration".to_string(),
                    "sub".to_string()
                ),
                FormatId::new("Sony DVDArchitect Tabs".to_string(), "sub".to_string()),
                FormatId::new("Sony DVDArchitect w. line#".to_string(), "sub".to_string()),
                FormatId::new(
                    "Sony DVDArchitect line/duration".to_string(),
                    "txt".to_string()
                ),
                FormatId::new(
                    "Sony DVDArchitect line/dur/length".to_string(),
                    "txt".to_string()
                ),
                FormatId::new("JACOsub".to_string(), "jss".to_string()),
                FormatId::new("Adobe Encore".to_string(), "txt".to_string()),
                FormatId::new("Adobe Encore (line#/tabs/n)".to_string(), "txt".to_string()),
                FormatId::new("Adobe Encore (line/tabs)".to_string(), "txt".to_string()),
                FormatId::new("Adobe Encore (tabs)".to_string(), "txt".to_string()),
                FormatId::new("Adobe Encore w. line#".to_string(), "txt".to_string()),
                FormatId::new("Adobe Encore NTSC".to_string(), "txt".to_string()),
                FormatId::new("MicroDVD".to_string(), "sub".to_string()),
                FormatId::new("MPlayer2".to_string(), "txt".to_string()),
                FormatId::new("PE2".to_string(), "txt".to_string()),
                FormatId::new("TMPlayer".to_string(), "txt".to_string()),
                FormatId::new("Adobe Premiere Markers".to_string(), "csv".to_string()),
                FormatId::new("SubUrbia".to_string(), "json".to_string()),
                FormatId::new("YouTube chapters".to_string(), "txt".to_string()),
                FormatId::new("YouTube timed text srv3".to_string(), "ytt".to_string()),
                FormatId::new("LRC Lyrics".to_string(), "lrc".to_string()),
                FormatId::new("Csv".to_string(), "csv".to_string()),
                FormatId::new("Csv2".to_string(), "csv".to_string()),
                FormatId::new("Csv3".to_string(), "csv".to_string()),
                FormatId::new("Csv4".to_string(), "csv".to_string()),
                FormatId::new("Csv5".to_string(), "csv".to_string()),
                FormatId::new("Csv DaVinci".to_string(), "csv".to_string()),
                FormatId::new("Csv Excel".to_string(), "csv".to_string()),
                FormatId::new("Csv Nuendo".to_string(), "csv".to_string()),
                FormatId::new("Tsv1".to_string(), "tsv".to_string()),
                FormatId::new("Tsv2".to_string(), "tsv".to_string()),
                FormatId::new("Audacity labels".to_string(), "txt".to_string()),
                FormatId::new("FFmpeg metadata chapters".to_string(), "ffmeta".to_string()),
                FormatId::new("OGM Chapters".to_string(), "txt".to_string()),
                FormatId::new("DVDSubtitle".to_string(), "sub".to_string()),
                FormatId::new("DVD Subtitle System".to_string(), "txt".to_string()),
                FormatId::new("DV Subtitle".to_string(), "dv".to_string()),
                FormatId::new("AQTitle".to_string(), "aqt".to_string()),
                FormatId::new("BDN Xml".to_string(), "xml".to_string()),
                FormatId::new("Bilibili json".to_string(), "bcc".to_string()),
                FormatId::new("Caraoke Xml".to_string(), "crk".to_string()),
                FormatId::new("DVD Studio Pro".to_string(), "stl".to_string()),
                FormatId::new("DVD Studio Pro with space".to_string(), "stl".to_string()),
                FormatId::new(
                    "DVD Studio Pro with space (graphic)".to_string(),
                    "stl".to_string()
                ),
                FormatId::new(
                    "DVD Studio Pro with one space".to_string(),
                    "stl".to_string()
                ),
                FormatId::new(
                    "DVD Studio Pro with one space/semicolon".to_string(),
                    "stl".to_string()
                ),
                FormatId::new("Swift text line#".to_string(), "txt".to_string()),
                FormatId::new("Swift text line# +dur".to_string(), "txt".to_string()),
                FormatId::new("Swift text".to_string(), "txt".to_string()),
                FormatId::new("Swift Interchange File V2".to_string(), "sif".to_string()),
                FormatId::new("Cheetah Caption ASC".to_string(), "asc".to_string()),
                FormatId::new("Edius 4 Frames".to_string(), "xml".to_string()),
                FormatId::new("Edius 4 Ms".to_string(), "xml".to_string()),
                FormatId::new("Edius Marker List 2 Frames".to_string(), "csv".to_string()),
                FormatId::new("Edius Marker List 2 Ms".to_string(), "csv".to_string()),
                FormatId::new("Edius Marker List 3 Frames".to_string(), "csv".to_string()),
                FormatId::new("Edius Marker List 3 Ms".to_string(), "csv".to_string()),
                FormatId::new("Captionate".to_string(), "xml".to_string()),
                FormatId::new("Captionate MS".to_string(), "xml".to_string()),
                FormatId::new("F4 Text".to_string(), "txt".to_string()),
                FormatId::new("F4 Rich Text Format".to_string(), "rtf".to_string()),
                FormatId::new("F4 Xml".to_string(), "xml".to_string()),
                FormatId::new("Rhozet Harmonic".to_string(), "xml".to_string()),
                FormatId::new("Rhozet Harmonic Image".to_string(), "xml".to_string()),
                FormatId::new("ELRStudio Closed Caption".to_string(), "elr".to_string()),
                FormatId::new("ELR Studio print".to_string(), "txt".to_string()),
                FormatId::new("D-Cinema interop".to_string(), "xml".to_string()),
                FormatId::new("D-Cinema SMPTE 2007".to_string(), "xml".to_string()),
                FormatId::new("D-Cinema SMPTE 2010".to_string(), "xml".to_string()),
                FormatId::new("D-Cinema SMPTE 2014".to_string(), "xml".to_string()),
                FormatId::new("DFXP Basic".to_string(), "dfxp".to_string()),
                FormatId::new("HBO GO".to_string(), "ismt".to_string()),
                FormatId::new("MacCaption 1.0".to_string(), "mcc".to_string()),
                FormatId::new("NCI Timed Roll Up Captions".to_string(), "flc".to_string()),
                FormatId::new("EZT XML".to_string(), "eztxml".to_string()),
                FormatId::new("iTunes Timed Text".to_string(), "itt".to_string()),
                FormatId::new("SoftNi sub".to_string(), "sub".to_string()),
                FormatId::new("SoftNi colon sub".to_string(), "sub".to_string()),
                FormatId::new("LRC Lyrics ms".to_string(), "lrc".to_string()),
                FormatId::new("LRC Lyrics, no end time".to_string(), "lrc".to_string()),
                FormatId::new("TMPGEnc VME".to_string(), "xsubtitle".to_string()),
                FormatId::new("SMPTE-TT 2052".to_string(), "xml".to_string()),
                FormatId::new("RTF 1".to_string(), "rtf".to_string()),
                FormatId::new("RTF 2".to_string(), "rtf".to_string()),
                FormatId::new("AWS Transcribe".to_string(), "json".to_string()),
                FormatId::new(
                    "CCExtractor Timed Transcript".to_string(),
                    "ttxt".to_string()
                ),
                FormatId::new("CLQTT JSON".to_string(), "clqtt".to_string()),
                FormatId::new("Google Play json".to_string(), "json".to_string()),
                FormatId::new("HoliStar Json".to_string(), "json".to_string()),
                FormatId::new("Time Codes Only 2".to_string(), "txt".to_string()),
                FormatId::new("SON".to_string(), "son".to_string()),
                FormatId::new("Midway Inscriber CG-X".to_string(), "txt".to_string()),
                FormatId::new("Speechmatics".to_string(), "txt".to_string()),
                FormatId::new("DVD Junior SPC".to_string(), "spc".to_string()),
                FormatId::new("QuickTime text".to_string(), "txt".to_string()),
                FormatId::new("TitleExchange Pro".to_string(), "txt".to_string()),
                FormatId::new("Oresme".to_string(), "txt".to_string()),
                FormatId::new("FAB Subtitler".to_string(), "txt".to_string()),
                FormatId::new("TurboTitler".to_string(), "tts".to_string()),
                FormatId::new("Unknown 100".to_string(), "vid".to_string()),
                FormatId::new("Unknown 102".to_string(), "txt".to_string()),
                FormatId::new("Ulead subtitle format".to_string(), "txt".to_string()),
                FormatId::new("Translation Memory xml".to_string(), "tmx".to_string()),
                FormatId::new("Transcriber Xml".to_string(), "trs".to_string()),
                FormatId::new("TwentyThree json".to_string(), "json".to_string()),
                FormatId::new("TwentyThree json embed".to_string(), "json".to_string()),
                FormatId::new("UTX".to_string(), "utx".to_string()),
                FormatId::new("UTX (frames)".to_string(), "utx".to_string()),
                FormatId::new("Vid Icelandic".to_string(), "vid".to_string()),
                FormatId::new("Tmpeg Encoder Text".to_string(), "subtitle".to_string()),
                FormatId::new("TMPGEnc AW5".to_string(), "xsubtitle".to_string()),
                FormatId::new("Structured titles".to_string(), "txt".to_string()),
                FormatId::new("Universal Subtitle Format".to_string(), "usf".to_string()),
                FormatId::new("XIF".to_string(), "xif".to_string()),
                FormatId::new("XMP".to_string(), "xmp".to_string()),
                FormatId::new("YouTube Annotations".to_string(), "xml".to_string()),
                FormatId::new("PList Caption xml".to_string(), "caption".to_string()),
                FormatId::new("Projection Subtitle List".to_string(), "psl".to_string()),
                FormatId::new("Subtitle Editor Project".to_string(), "xml".to_string()),
                FormatId::new("Lambda Cap".to_string(), "cap".to_string()),
                FormatId::new("MS Office Workbook".to_string(), "xml".to_string()),
                // Wave 13: JSON family
                FormatId::new("JSON Aeneas".to_string(), "json".to_string()),
                FormatId::new("JSON Archtime project".to_string(), "atpj".to_string()),
                FormatId::new("JSON TED".to_string(), "json".to_string()),
                FormatId::new("JSON".to_string(), "json".to_string()),
                FormatId::new("JSON Type 2".to_string(), "json".to_string()),
                FormatId::new("JSON Type 3".to_string(), "json".to_string()),
                FormatId::new("JSON Type 4".to_string(), "json".to_string()),
                FormatId::new("JSON Type 5".to_string(), "json".to_string()),
                FormatId::new("JSON Type 6".to_string(), "json".to_string()),
                FormatId::new("JSON Type 7".to_string(), "json".to_string()),
                FormatId::new("JSON Type 8".to_string(), "json".to_string()),
                FormatId::new("JSON Type 8b".to_string(), "json".to_string()),
                FormatId::new("JSON Type 9".to_string(), "json".to_string()),
                FormatId::new("JSON Type 10".to_string(), "json".to_string()),
                FormatId::new("JSON Type 11".to_string(), "json".to_string()),
                FormatId::new("JSON Type 12".to_string(), "json".to_string()),
                FormatId::new("JSON Type 13".to_string(), "json".to_string()),
                FormatId::new("JSON Type 14".to_string(), "json".to_string()),
                FormatId::new("JSON Type 15".to_string(), "json".to_string()),
                FormatId::new("JSON Type 16".to_string(), "json".to_string()),
                FormatId::new("JSON Type 17".to_string(), "json".to_string()),
                FormatId::new("JSON Type 18".to_string(), "json".to_string()),
                FormatId::new("JSON Type 19".to_string(), "json".to_string()),
                FormatId::new("JSON Type 20".to_string(), "json".to_string()),
                FormatId::new("JSON Type 21".to_string(), "json".to_string()),
                FormatId::new("JSON Type 22".to_string(), "json".to_string()),
                FormatId::new("JSON Type 23".to_string(), "json".to_string()),
                FormatId::new("JSON Type 24".to_string(), "json".to_string()),
                FormatId::new("JSON Type Only load 1".to_string(), "json".to_string()),
                FormatId::new("JSON Type Only load 2".to_string(), "json".to_string()),
                FormatId::new("JSON Type Only load 3".to_string(), "json".to_string()),
                FormatId::new("JSON Type Only load 4".to_string(), "json".to_string()),
                FormatId::new("JSON Type Only load 5".to_string(), "json".to_string()),
                FormatId::new("JSON Type Only load 6".to_string(), "json".to_string()),
                FormatId::new("Unknown 1".to_string(), "txt".to_string()),
                FormatId::new("Unknown 2".to_string(), "txt".to_string()),
                FormatId::new("Unknown 3".to_string(), "txt".to_string()),
                FormatId::new("Unknown 4".to_string(), "sub".to_string()),
                FormatId::new("Unknown 5".to_string(), "xml".to_string()),
                FormatId::new("Unknown 6".to_string(), "titl".to_string()),
                FormatId::new("Unknown 7".to_string(), "txt".to_string()),
                FormatId::new("Unknown 8".to_string(), "txt".to_string()),
                FormatId::new("Unknown 9".to_string(), "html".to_string()),
                FormatId::new("Unknown 10".to_string(), "txt".to_string()),
                FormatId::new("Unknown 11".to_string(), "sub".to_string()),
                FormatId::new("Unknown 12".to_string(), "txt".to_string()),
                FormatId::new("Unknown 13".to_string(), "xml".to_string()),
                FormatId::new("Unknown 14".to_string(), "xml".to_string()),
                FormatId::new("Unknown 15".to_string(), "xml".to_string()),
                FormatId::new("Unknown 16".to_string(), "cip".to_string()),
                FormatId::new("Unknown 17".to_string(), "txt".to_string()),
                FormatId::new("Unknown 18".to_string(), "txt".to_string()),
                FormatId::new("Unknown 19".to_string(), "xml".to_string()),
                FormatId::new("Unknown 20".to_string(), "C".to_string()),
                FormatId::new("Unknown 21".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 22".to_string(), "txt".to_string()),
                FormatId::new("Unknown 23".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 24".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 25".to_string(), "sub".to_string()),
                FormatId::new("Unknown 26".to_string(), "txt".to_string()),
                FormatId::new("Unknown 27".to_string(), "txt".to_string()),
                FormatId::new("Unknown 28".to_string(), "xml".to_string()),
                FormatId::new("Unknown 29".to_string(), "txt".to_string()),
                FormatId::new("Unknown 30".to_string(), "asc".to_string()),
                FormatId::new("Unknown 31".to_string(), "txt".to_string()),
                FormatId::new("Unknown 32".to_string(), "txt".to_string()),
                FormatId::new("Unknown 33".to_string(), "txt".to_string()),
                FormatId::new("Unknown 34".to_string(), "txt".to_string()),
                FormatId::new("Unknown 35".to_string(), "txt".to_string()),
                FormatId::new("Unknown 36".to_string(), "txt".to_string()),
                // Wave 13 heavy formats B: Magic Video Titler, WSB, Rdf1, RX marker.
                FormatId::new("Magic Video Titler".to_string(), "mvt".to_string()),
                FormatId::new("WSB".to_string(), "wsb".to_string()),
                FormatId::new("Rdf1".to_string(), "xml".to_string()),
                FormatId::new("RX marker".to_string(), "txt".to_string()),
                FormatId::new("Xml".to_string(), "xml".to_string()),
                FormatId::new("Xml 2".to_string(), "xml".to_string()),
                FormatId::new("UT Subtitle xml".to_string(), "xml".to_string()),
                FormatId::new("Film Edit xml".to_string(), "xml".to_string()),
                FormatId::new("Timed Images XML".to_string(), "xml".to_string()),
                FormatId::new("Combined xml".to_string(), "xml".to_string()),
                FormatId::new("Flash Xml".to_string(), "xml".to_string()),
                FormatId::new("ATS ISS".to_string(), "ats".to_string()),
                FormatId::new("Ninsight Xml".to_string(), "xml".to_string()),
                FormatId::new("SMIL Timesheet".to_string(), "html".to_string()),
                FormatId::new(
                    "Timed Text draft 2006-04 CDATA".to_string(),
                    "xml".to_string(),
                ),
                FormatId::new(
                    "Timed Text draft 2006-04 Ooyala".to_string(),
                    "dfxp".to_string(),
                ),
                FormatId::new("SPU Image".to_string(), "xml".to_string()),
                FormatId::new("SE image HTML index".to_string(), "html".to_string()),
                FormatId::new("Sonic DVD Producer".to_string(), "txt".to_string()),
                FormatId::new("Sonic Scenarist Bitmaps".to_string(), "sst".to_string()),
                FormatId::new("SatBox png".to_string(), "txt".to_string()),
                FormatId::new("Timed Text Image".to_string(), "xml".to_string()),
                FormatId::new("Timed Text Base64 Image".to_string(), "xml".to_string()),
                FormatId::new("WebVTT based thumbnails".to_string(), "vtt".to_string()),
                // Wave 13 misc legacy text formats (DlDd, DigiBeta)
                FormatId::new("dl dd span".to_string(), "htm".to_string()),
                FormatId::new("DigiBeta".to_string(), "txt".to_string()),
                // Wave 13b heavy formats B part 2
                FormatId::new("Phoenix Subtitle".to_string(), "pjs".to_string()),
                FormatId::new("Pinnacle Impression".to_string(), "txt".to_string()),
                FormatId::new("Play Captions FreeEditor".to_string(), "tmm".to_string(),),
                // Wave 15 pack C: Timeline/EDL family
                FormatId::new("DaVinci Resolve Marker EDL".to_string(), "edl".to_string()),
                FormatId::new("EDL".to_string(), "edl".to_string()),
                FormatId::new("QubeMasterPro Import".to_string(), "txt".to_string()),
                FormatId::new("Timeline ascii".to_string(), "asc".to_string()),
                FormatId::new("Timeline footage ascii".to_string(), "asc".to_string()),
                FormatId::new("MediaTransData".to_string(), "imtpro".to_string()),
                FormatId::new("Image Logic Autocaption".to_string(), "rtf".to_string()),
                FormatId::new("Kanopy Html".to_string(), "html".to_string()),
                FormatId::new("MacSub".to_string(), "txt".to_string()),
                FormatId::new("Karaoke CDG Creator text".to_string(), "txt".to_string()),
                // Wave 15 pack E2
                FormatId::new("SAMI modern".to_string(), "smi".to_string()),
                FormatId::new("SAMI AVDicPlayer".to_string(), "smi".to_string()),
                FormatId::new("SAMI YouTube".to_string(), "smi".to_string()),
                // Wave 15 formats B
                FormatId::new("YouTube Transcript".to_string(), "txt".to_string()),
                FormatId::new("YouTube Transcript one line".to_string(), "txt".to_string()),
                FormatId::new("Whisper Raw".to_string(), "txt".to_string()),
                FormatId::new("Whisper Raw 2".to_string(), "txt".to_string()),
                FormatId::new("ESUB-XF".to_string(), "xml".to_string()),
                FormatId::new("FLVCoreCuePoints".to_string(), "xml".to_string()),
                FormatId::new("NkhCuePoints".to_string(), "xml".to_string()),
                FormatId::new("Vocapia Split".to_string(), "xml".to_string()),
                FormatId::new("Video Indexer Transcript".to_string(), "json".to_string()),
                FormatId::new("Transcriptive Json".to_string(), "json".to_string()),
                FormatId::new("Wistia json".to_string(), "json".to_string()),
                FormatId::new("PodcastIndexer".to_string(), "json".to_string()),
                FormatId::new("Gremots json".to_string(), "gst".to_string()),
                FormatId::new("TwentyThree json embed srt".to_string(), "json".to_string()),
                // Wave 16 format pack E3b
                FormatId::new("OpenDVT".to_string(), "xml".to_string()),
                FormatId::new("Oresme Docx document".to_string(), "xml".to_string()),
                // Wave 16 formats U2
                FormatId::new("Unknown 48".to_string(), "txt".to_string()),
                FormatId::new("Unknown 49".to_string(), "txt".to_string()),
                FormatId::new("Unknown 50".to_string(), "txt".to_string()),
                FormatId::new("Unknown 51".to_string(), "txt".to_string()),
                FormatId::new("Unknown 52".to_string(), "txt".to_string()),
                FormatId::new("Unknown 53".to_string(), "txt".to_string()),
                FormatId::new("Unknown 54".to_string(), "txt".to_string()),
                FormatId::new("Unknown 55".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 56".to_string(), "txt".to_string()),
                FormatId::new("Unknown 57".to_string(), "txt".to_string()),
                FormatId::new("Unknown 58".to_string(), "rtf".to_string()),
                // Wave 16 batch u6: Unknown 93 … Unknown 99, Unknown 101
                FormatId::new("Unknown 93".to_string(), "txt".to_string()),
                FormatId::new("Unknown 94".to_string(), "txt".to_string()),
                FormatId::new("Unknown 95".to_string(), "txt".to_string()),
                FormatId::new("Unknown 96".to_string(), "txt".to_string()),
                FormatId::new("Unknown 97".to_string(), "txt".to_string()),
                FormatId::new("Unknown 98".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 99".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 101".to_string(), "rtf".to_string()),
                // Wave 16 formats U5
                FormatId::new("Unknown 81".to_string(), "txt".to_string()),
                FormatId::new("Unknown 83".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 84".to_string(), "txt".to_string()),
                FormatId::new("Unknown 85".to_string(), "txt".to_string()),
                FormatId::new("Unknown 86".to_string(), "txt".to_string()),
                FormatId::new("Unknown 87".to_string(), "txt".to_string()),
                FormatId::new("Unknown 88".to_string(), "txt".to_string()),
                FormatId::new("Unknown 89".to_string(), "txt".to_string()),
                FormatId::new("Unknown 90".to_string(), "ctm".to_string()),
                FormatId::new("Unknown 91".to_string(), "xml".to_string()),
                FormatId::new("Unknown 92".to_string(), "xml".to_string()),
                // Wave 16 formats M2
                FormatId::new("InqScribe 1.1".to_string(), "inqscr".to_string()),
                FormatId::new("nVivo transcript".to_string(), "txt".to_string()),
                FormatId::new("Otter AI transcription".to_string(), "txt".to_string()),
                FormatId::new("Smart Titler".to_string(), "tek".to_string()),
                FormatId::new("TED Caption 2.0".to_string(), "ted".to_string()),
                FormatId::new("Titra".to_string(), "txt".to_string()),
                FormatId::new("Zero G".to_string(), "zeg".to_string()),
                // Wave 16 formats U3
                FormatId::new("Unknown 59".to_string(), "txt".to_string()),
                FormatId::new("Unknown 60".to_string(), "txt".to_string()),
                FormatId::new("Unknown 61".to_string(), "txt".to_string()),
                FormatId::new("Unknown 62".to_string(), "txt".to_string()),
                FormatId::new("Unknown 63".to_string(), "txt".to_string()),
                FormatId::new("Unknown 64".to_string(), "txt".to_string()),
                FormatId::new("Unknown 65".to_string(), "txt".to_string()),
                FormatId::new("Unknown 66".to_string(), "txt".to_string()),
                FormatId::new("Unknown 67".to_string(), "xml".to_string()),
                FormatId::new("Unknown 68".to_string(), "txt".to_string()),
                FormatId::new("Unknown 69".to_string(), "txt".to_string()),
                // Wave 16 formats U4
                FormatId::new("Unknown 70".to_string(), "txt".to_string()),
                FormatId::new("Unknown 71".to_string(), "txt".to_string()),
                FormatId::new("Unknown 72".to_string(), "txt".to_string()),
                FormatId::new("Unknown 73".to_string(), "txt".to_string()),
                FormatId::new("Unknown 74".to_string(), "txt".to_string()),
                FormatId::new("Unknown 75".to_string(), "txt".to_string()),
                FormatId::new("Unknown 76".to_string(), "xml".to_string()),
                FormatId::new("Unknown 77".to_string(), "txt".to_string()),
                FormatId::new("Unknown 78".to_string(), "xml".to_string()),
                FormatId::new("Unknown 79".to_string(), "txt".to_string()),
                FormatId::new("Unknown 80".to_string(), "txt".to_string()),
                FormatId::new("Belle Nuit Subtitler".to_string(), "stp".to_string()),
                FormatId::new("GPAC TTXT".to_string(), "ttxt".to_string()),
                FormatId::new("DOST".to_string(), "dost".to_string()),
                FormatId::new("Drtic".to_string(), "dtc".to_string()),
                FormatId::new("EEG 708".to_string(), "xml".to_string()),
                FormatId::new("Footage".to_string(), "txt".to_string()),
                FormatId::new("FTE".to_string(), "fte".to_string()),
                FormatId::new("ABC iView".to_string(), "xml".to_string()),
                FormatId::new(
                    "Adobe After Effects ft-MarkerExporter".to_string(),
                    "xml".to_string()
                ),
                FormatId::new("Cappella".to_string(), "detx".to_string()),
                FormatId::new("Caption Assistant".to_string(), "cac".to_string()),
                FormatId::new("Caption Inc".to_string(), "cin".to_string()),
                FormatId::new("Blu-ray TextST".to_string(), "m2ts".to_string()),
                FormatId::new("Unknown 37".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 38".to_string(), "txt".to_string()),
                FormatId::new("Unknown 39".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 40".to_string(), "txt".to_string()),
                FormatId::new("Unknown 41".to_string(), "txt".to_string()),
                FormatId::new("Unknown 42".to_string(), "txt".to_string()),
                FormatId::new("Unknown 43".to_string(), "xml".to_string()),
                FormatId::new("Unknown 44".to_string(), "txt".to_string()),
                FormatId::new("Unknown 45".to_string(), "rtf".to_string()),
                FormatId::new("Unknown 46".to_string(), "pst".to_string()),
                FormatId::new("Unknown 47".to_string(), "txt".to_string()),
                FormatId::new("ARIB".to_string(), "1HD".to_string()),
                FormatId::new("Unknown 103".to_string(), "txt".to_string()),
                FormatId::new("Unknown 104".to_string(), "txt".to_string()),
                FormatId::new("Unknown 105".to_string(), "html".to_string()),
                FormatId::new("Unknown 106".to_string(), "txt".to_string()),
                FormatId::new("Unknown 107".to_string(), "txt".to_string()),
                FormatId::new("Unknown 108".to_string(), "txt".to_string()),
            ],
        );
    }

    #[test]
    fn the_binary_registry_lists_its_formats_and_detects_avid_stl() {
        let ids = BinaryFormatRegistry::format_ids();
        assert_eq!(
            ids,
            vec![
                FormatId::new("Avid STL".to_string(), "stl".to_string()),
                FormatId::new("EBU STL".to_string(), "stl".to_string()),
                FormatId::new("PAC (Screen Electronics)".to_string(), "pac".to_string()),
                FormatId::new("PAC Unicode (UniPac)".to_string(), "fpc".to_string()),
                FormatId::new("spt".to_string(), "spt".to_string()),
                FormatId::new("sptx".to_string(), "sptx".to_string()),
                FormatId::new("DVB Teletext".to_string(), "dvbttx".to_string()),
                FormatId::new("Cheetah Caption".to_string(), "cap".to_string()),
                FormatId::new("Cheetah Caption Old".to_string(), "cap".to_string()),
                FormatId::new("CapMaker Plus".to_string(), "cap".to_string()),
                FormatId::new("NCI Caption".to_string(), "cap".to_string()),
                FormatId::new("EZTitles binary".to_string(), "ezt".to_string()),
                FormatId::new("Cavena 890".to_string(), "890".to_string()),
                FormatId::new("CMAF Text".to_string(), "cmft".to_string()),
                FormatId::new("PNS".to_string(), "pns".to_string()),
                FormatId::new("Timeline mvt".to_string(), "mvt".to_string()),
                FormatId::new("Ultech 1.30 Caption".to_string(), "ult".to_string()),
                FormatId::new("Video CD DAT".to_string(), "dat".to_string()),
                FormatId::new("Ayato".to_string(), "aya".to_string()),
                FormatId::new("CHK".to_string(), "chk".to_string()),
                FormatId::new("IAI subtitle".to_string(), "sub".to_string()),
                FormatId::new("TSB4".to_string(), "sub".to_string()),
                FormatId::new("Wincaps W32".to_string(), "w32".to_string()),
                FormatId::new("CANVASs SSTG1".to_string(), "sdb".to_string()),
            ],
        );

        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Avid",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let bytes = binary_formats::AvidStl
            .to_bytes(&subtitle)
            .expect("the sample writes");
        let detected = BinaryFormatRegistry::detect_best(&bytes, "a.stl")
            .expect("the Avid writer's output is detected");
        assert_eq!(detected.name(), "Avid STL");

        assert!(
            BinaryFormatRegistry::detect_best(b"not a binary subtitle", "a.stl").is_none(),
            "text is not claimed by a binary reader"
        );

        let mut ebu_subtitle = Subtitle::empty();
        ebu_subtitle.paragraphs.push(Paragraph::new(
            1,
            "EBU",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let ebu_bytes = binary_formats::EbuStl
            .to_bytes(&ebu_subtitle)
            .expect("the EBU sample writes");
        let detected = BinaryFormatRegistry::detect_best(&ebu_bytes, "a.stl")
            .expect("the EBU writer's output is detected");
        assert_eq!(detected.name(), "EBU STL");
    }

    #[test]
    fn each_new_format_is_detected_from_its_own_shape() {
        let cases: [(&str, &str, &str); 32] = [
            ("0:00:07.500,0:00:13.500\nhello", "a.sbv", "YouTube sbv"),
            ("{0}{48}hello", "a.sub", "MicroDVD"),
            ("[0][48]hello", "a.txt", "MPlayer2"),
            ("00:00:07:hello", "a.txt", "TMPlayer"),
            ("[00:07.50]hello", "a.lrc", "LRC Lyrics"),
            (
                "<SAMI><BODY><SYNC Start=1000><P>hello</BODY></SAMI>",
                "a.smi",
                "SAMI",
            ),
            (
                "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><p begin=\"1s\">hello</p></body></tt>",
                "a.ttml",
                "Timed Text 1.0",
            ),
            (
                "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ebutts=\"urn:ebu:tt:style\" ttp:timeBase=\"media\"><body><p begin=\"1s\" end=\"2s\"><span>hello</span></p></body></tt>",
                "a.xml",
                "EBU-TT-D",
            ),
            (
                "[INFORMATION]\n[SUBTITLE]\n00:00:01.00,00:00:02.00\nhello",
                "a.sub",
                "SubViewer 2.0",
            ),
            ("<Window><Time begin=\"1\" />hello", "a.rt", "RealTime"),
            (
                "Scenarist_SCC V1.0\n\n00:00:01:00\t9420 9420 94ae 94ae 9470 9470 c1c2 942f 942f",
                "a.scc",
                "Scenarist Closed Captions",
            ),
            (
                "<begin subtitles>\n00:00:01:00 00:00:03:00\nhello\n<end subtitles>",
                "a.txt",
                "Avid Caption",
            ),
            (
                "<begin subtitles>\n00:00:01;00 00:00:03;00\nhello\n<end subtitles>",
                "a.txt",
                "Avid Caption Drop Frame",
            ),
            (
                "$FontName = Arial\n$VertAlign = Bottom\n00:00:01:00,00:00:03:00,hello",
                "a.stl",
                "Spruce Subtitle File",
            ),
            (
                "$FontName = Arial\n$VertAlign = Bottom\n00:00:01:00, 00:00:03:00, hello",
                "a.stl",
                "Spruce Subtitle With Space",
            ),
            (
                "[BEGIN]\n[00:00:01]\nhello\n[00:00:02]",
                "a.sub",
                "SubViewer 1.0",
            ),
            ("0:00:01.00 0:00:02.00 D hello", "a.jss", "JACOsub"),
            ("00:00:01:00 00:00:03:00 hello", "a.txt", "Adobe Encore"),
            (
                "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ebuttm=\"urn:ebu:tt:metadata\"><head><metadata><ebuttm:documentMetadata><ebuttm:documentEbuttVersion>v1.0</ebuttm:documentEbuttVersion></ebuttm:documentMetadata></metadata></head><body><div><p begin=\"00:00:01.000\" end=\"00:00:02.000\">hello</p></div></body></tt>",
                "a.xml",
                "EBU-TT",
            ),
            (
                "<Chapters><EditionEntry><ChapterAtom><ChapterTimeStart>00:00:01.000000000</ChapterTimeStart><ChapterDisplay><ChapterString>Hello</ChapterString></ChapterDisplay></ChapterAtom></EditionEntry></Chapters>",
                "a.xml",
                "Matroska chapters",
            ),
            // The CSV family and the TSV pair. Csv4 is not here: Csv3 is
            // registered before it and claims every file Csv4 could claim,
            // which is the C# registry's own order.
            (
                "1;1000;4000;\"Hello world\"\n2;5000;8000;\"Goodbye world\"",
                "a.csv",
                "Csv",
            ),
            ("1,00:00:01:00,00:00:04:00,\"Hello world\"", "a.csv", "Csv2"),
            // The header line matters twice: TMPlayer, registered above,
            // parses a bare `dd:dd:dd:ff` cue line, and its own detection
            // then fails on this unparseable header, leaving the file to
            // Csv3 — whose fine > failed rule needs the two cues to
            // outnumber the header.
            (
                "Start time (hh:mm:ss:ff),End time (hh:mm:ss:ff),\"Line 1\",\"Line 2\"\n\
                 00:00:01:00,00:00:04:00,\"Hello world\",\"\"\n\
                 00:00:05:00,00:00:08:00,\"Goodbye world\",\"\"",
                "a.csv",
                "Csv3",
            ),
            (
                "00:00:01.00,00:00:04.00,Hello world\n00:00:05.00,00:00:08.00,Goodbye world",
                "a.csv",
                "Csv5",
            ),
            (
                "\"1\",\"00:00:01:00\",\"00:00:04:00\",\"\",\"Hello world\",\"False\"",
                "a.csv",
                "Csv DaVinci",
            ),
            (
                "\"Number\",\"Start time\",\"End time\",\"Text\",\"Actor\",\"Forced\"\n\"1\",\"00:00:01.000\",\"00:00:04.000\",\"Hello world\",\"\",\"False\"",
                "a.csv",
                "Csv Excel",
            ),
            (
                "\"Character\",\"Timecode In\",\"Timecode Out\",\"Dialogue\"\n,00:00:01:00,00:00:04:00,\"Hello world\"",
                "a.csv",
                "Csv Nuendo",
            ),
            ("1\t1000\t4000\tHello world", "a.tsv", "Tsv1"),
            ("1000\t4000\tHello world", "a.tsv", "Tsv2"),
            (
                "{\"meta\":{\"timeFormat\":\"FRAMES\"},\"events\":[{\"eventType\":\"TIMED_TEXT_EVENT\",\"start\":1,\"end\":2,\"txt\":\"x\"}]}",
                "a.clqtt",
                "CLQTT JSON",
            ),
            (
                "{\"events\":[{\"tStartMs\":1000,\"dDurationMs\":1000,\"segs\":[{\"utf8\":\"Hi\"}]}]}",
                "a.json",
                "Google Play json",
            ),
            (
                "{\"SubtitleLanguages\":[{\"SubtitleItems\":[{\"TextLines\":[\"Hi\"],\"ShowTime\":1000,\"HideTime\":2000}]}]}",
                "a.json",
                "HoliStar Json",
            ),
        ];
        for (source, file_name, expected) in cases {
            let lines: Vec<String> = source.lines().map(str::to_string).collect();
            let detected =
                FormatRegistry::detect_best(&lines, file_name).expect("a format claims the file");
            assert_eq!(detected.name(), expected, "source: {source:?}");
        }
    }

    #[test]
    fn srt_claims_a_file_with_an_arrow_line() {
        let srt = formats::Srt;
        let lines = vec![
            line("1"),
            line("00:00:01,000 --> 00:00:04,000"),
            line("Hello"),
        ];
        assert!(srt.is_mine(&lines, "a.srt"));
        assert!(!formats::Ass.is_mine(&lines, "a.srt"));
    }

    #[test]
    fn detection_picks_the_first_claiming_format() {
        let lines = vec![line("00:00:01,000 --> 00:00:04,000"), line("Hello")];
        let detected =
            FormatRegistry::detect_best(&lines, "a.srt").expect("a format claims the file");
        assert_eq!(detected.name(), "SubRip");
    }

    #[test]
    fn matroska_chapters_does_not_take_the_shared_xml_writer() {
        let writer = FormatRegistry::all()
            .into_iter()
            .find(|format| format.extension() == "xml")
            .expect("an XML writer is registered");
        assert_eq!(
            writer.name(),
            "EBU-TT-D",
            "adding a later XML format must not change extension-based writer lookup"
        );
    }

    #[test]
    fn hostile_input_never_panics_in_a_loader_or_writer() {
        // The hosted fuzzer found the ASS byte-slice panic in the fourth
        // input below. Keep a deterministic copy of that class here so a
        // regression fails `cargo test`, not only the weekly fuzz job.
        let inputs: [&[u8]; 8] = [
            b"",
            b"\0\0\0",
            b"\xff\xfe",
            b"picture:\xa7}\xf9",
            b"<SAMI><SYNC Start=\xef\xbf\xbd",
            b"\xef\xbb\xbf",
            "1\n00:00:01,000 --> 00:00:02,000\nمرحبا\n".as_bytes(),
            b"{\\an9}Dialogue: \xf0\x9f\x92\xa9",
        ];
        for bytes in inputs {
            let (document, _) = text::decode(bytes);
            let lines: Vec<String> = document.lines().map(str::to_string).collect();
            for format in FormatRegistry::all() {
                let mut subtitle = Subtitle::empty();
                if format
                    .load_subtitle(&mut subtitle, &lines, "hostile.srt")
                    .is_ok()
                {
                    let _ = format.to_text(&subtitle, "hostile".to_string());
                }
            }
        }
    }

    #[test]
    fn an_empty_subtitle_writes_no_cues() {
        let srt = formats::Srt;
        let text = srt
            .to_text(&Subtitle::empty(), "title".to_string())
            .unwrap();
        // SRT has no header; an empty subtitle is an empty document.
        // NOTE: the C# SubRip writer emits a trailing break for the last cue;
        // parity of the empty-document edge case is tracked in
        // AUDIT/SUBTITLE_FORMATS_PROGRESS.md (deferred, not yet differential).
        assert!(text.trim().is_empty());
    }
}
