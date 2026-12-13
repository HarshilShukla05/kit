//! kit-seo: a reusable search and AI-answer audit and fix generator for any site.
//!
//! Each site is one JSON file in `sites/`. The audit is deterministic and needs no LLM;
//! Claude is used only for the judgement work in `prompts/claude-checklist.md`.

pub mod audit;
pub mod config;
pub mod fetch;
pub mod generate;
pub mod page;
pub mod robots;
