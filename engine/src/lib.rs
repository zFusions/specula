//! Specula engine: local feed watch → dedup → score → Discord embeds.
//!
//! No UI, no network calls at import time. All entry points are explicit:
//! [`pipeline::run_cycle`] for watch cycles, [`catalog`] for seed loading,
//! [`discord::DiscordClient`] for guild management.

pub mod catalog;
pub mod config;
pub mod dedup;
pub mod discord;
pub mod discoverer;
pub mod enricher;
pub mod error;
pub mod feedback;
pub mod fetcher;
pub mod intel;
pub mod logs;
pub mod ollama;
pub mod opml;
pub mod parser;
pub mod pipeline;
pub mod provision;
pub mod renderer;
pub mod scorer;
pub mod signals;
pub mod store;
pub mod summarizer;
pub mod text;
pub mod timeutil;

pub use error::{EngineError, EngineResult};
