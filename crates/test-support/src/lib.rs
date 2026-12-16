//! Test fixtures for the workspace's network-facing crates.
//!
//! A production crate's public API should carry what the application needs
//! and nothing else: a loopback HTTP server that records requests is test
//! infrastructure, and shipping it in `cloud_providers::openai_compatible`
//! put it in every release build. It lives here instead, as a
//! `dev-dependency` of the crates whose tests need it, so a production build
//! neither compiles it nor exposes it.
//!
//! Nothing here is a mock: the server binds a real loopback socket on an
//! ephemeral port, so a test exercises the real transport, the real gate
//! classification and the real request framing, and can assert on the bytes
//! that actually arrived.

pub mod external_tools;
pub mod fake_server;

pub use external_tools::{
    MissingTool, REQUIRE_EXTERNAL_TOOLS_ENV, TEXT_BUSY_ATTEMPTS, TEXT_BUSY_BACKOFF_MS,
    external_tool_unavailable, missing_tool_decision, retry_while_text_busy,
};
