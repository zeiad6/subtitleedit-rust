//! Translate one subtitle cue through the local `llama-completion` adapter.
//!
//! The runtime and model are resolved from [`LLAMA_COMPLETION_ENV`] / `PATH`
//! and [`LLAMA_MODEL_ENV`], or named explicitly with `--binary` and `--model`.
//! Nothing leaves the machine: the adapter starts the local `llama-completion`
//! process directly, without a shell or a network client.
//!
//! Usage:
//!
//! ```text
//! SUBTITLE_RUST_LLAMA_COMPLETION=/usr/bin/llama-completion \
//! SUBTITLE_RUST_LLAMA_MODEL=/path/to/model.gguf \
//! cargo run --locked -p local-providers --example translate_local -- "Hello, my friend." ar
//! ```
//!
//! The last two positional arguments are the cue text and the target language
//! (a BCP-47 shaped code such as `ar`). The translation is printed to stdout.

use std::error::Error;
use std::path::PathBuf;

use local_providers::translation::{
    LLAMA_COMPLETION_ENV, LLAMA_MODEL_ENV, LlamaCompletion, LocalTranslation,
};

const USAGE: &str =
    "usage: translate_local [--binary <path>] [--model <path>] <text> <target-language>";

fn main() -> Result<(), Box<dyn Error>> {
    let mut binary: Option<PathBuf> = None;
    let mut model: Option<PathBuf> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut arguments = std::env::args().skip(1);

    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--binary" => {
                let Some(path) = arguments.next() else {
                    return Err("--binary needs a path".into());
                };
                binary = Some(PathBuf::from(path));
            }
            "--model" => {
                let Some(path) = arguments.next() else {
                    return Err("--model needs a path".into());
                };
                model = Some(PathBuf::from(path));
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => positional.push(argument),
        }
    }

    if positional.len() != 2 {
        return Err(USAGE.into());
    }

    let provider = match binary {
        Some(path) => LlamaCompletion::new(path),
        None => LlamaCompletion::discover()?,
    };
    let provider = match model {
        Some(path) => provider.with_model(path)?,
        None => provider,
    };

    let translated = provider.translate_text(&positional[0], &positional[1])?;
    if translated.trim().is_empty() {
        return Err("the local translation was empty".into());
    }
    println!("{translated}");
    eprintln!(
        "source: {} -> {} via {} ({})",
        LLAMA_COMPLETION_ENV,
        positional[1],
        provider.id(),
        provider.model().map_or_else(
            || LLAMA_MODEL_ENV.to_string(),
            |path| path.display().to_string()
        )
    );
    Ok(())
}
