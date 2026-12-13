# kit

Harshil's own tools, one component per folder under `components/`.
Each component is a Rust crate in one Cargo workspace, so they share one
lockfile, one lint setup and one CI run.

| Component | What it does |
| --- | --- |
| [`components/seo`](components/seo) | Search (SEO) and AI-answer (GEO) audit and fix generator for every site, with a free daily check |

## Rules for every component

- Rust, edition 2024, stable toolchain. `unsafe` is forbidden in the workspace.
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` (pedantic) and
  `cargo test` must pass. CI runs all three.
- Deterministic code does the routine work. Claude is used only for judgement
  steps, written down in the component's `prompts/` folder, to keep usage low.
- Nothing bills you by default. A component that would add a paid service says
  so in its README first.

## Add a component

```sh
cargo new --lib components/<name>   # or --bin
```

Set `[lints] workspace = true` and `edition.workspace = true` in its
`Cargo.toml`, and add a row to the table above.
