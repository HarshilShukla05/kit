use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use clap::{Parser, Subcommand};

use kit_seo::audit::{self, Report};
use kit_seo::config::SiteConfig;
use kit_seo::fetch::{Dir, Fetch, Http};
use kit_seo::generate::{self, RobotsOptions};
use kit_seo::robots::TRAINING_AGENTS;

#[derive(Parser)]
#[command(name = "kit-seo", version, about = "Search and AI-answer audit and fixes for your sites")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Audit sites. With no files, audits every site in --sites-dir.
    Audit {
        sites: Vec<PathBuf>,
        /// Send requests for the site to another origin (for example a staging URL).
        #[arg(long, conflicts_with = "dir")]
        base: Option<url::Url>,
        /// Audit a local static build folder (for example dist/) instead of the live site.
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Write reports/<host>.json and .md.
        #[arg(long)]
        save: bool,
        /// Exit 1 if anything got worse since the saved report.
        #[arg(long)]
        compare: bool,
        /// Exit 1 if any check fails.
        #[arg(long)]
        strict: bool,
        /// Print JSON instead of Markdown.
        #[arg(long)]
        json: bool,
        #[arg(long, default_value = "sites")]
        sites_dir: PathBuf,
        #[arg(long, default_value = "reports")]
        reports_dir: PathBuf,
    },
    /// Write robots.txt, llms.txt, home JSON-LD and a <head> example for one site.
    Generate {
        site: PathBuf,
        #[arg(long, default_value = "out")]
        out: PathBuf,
        /// Content signals to state as yes. ai-train is left out unless you add it.
        #[arg(long, value_delimiter = ',', default_value = "search,ai-input")]
        signal: Vec<String>,
        /// Also block AI training crawlers. Owner's choice.
        #[arg(long)]
        block_training: bool,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn site_files(sites: Vec<PathBuf>, dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    if !sites.is_empty() {
        return Ok(sites);
    }
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    Ok(files)
}

/// A network error on the home page says nothing about the site's search health.
fn unreachable(report: &Report, cfg: &SiteConfig) -> bool {
    report
        .checks
        .iter()
        .any(|c| c.id == "page.status" && c.page.as_deref() == Some(cfg.url.path()) && c.msg.starts_with("Returned 0"))
}

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    match cli.cmd {
        Cmd::Audit { sites, base, dir, save, compare, strict, json, sites_dir, reports_dir } => {
            let files = site_files(sites, &sites_dir)?;
            if dir.is_some() && files.len() != 1 {
                anyhow::bail!("--dir audits one site; name its config file");
            }
            let (mut regressed, mut failed) = (0, 0);
            let mut summary = String::new();
            for file in files {
                let cfg = SiteConfig::load(&file)?;
                let fetch: Box<dyn Fetch> = match &dir {
                    Some(d) => Box::new(Dir::new(d)),
                    None => Box::new(Http::new(&cfg.url, base.clone())),
                };
                let report = audit::run(&cfg, fetch.as_ref(), &audit::Options::default());
                let host = cfg.host().to_owned();
                if unreachable(&report, &cfg) {
                    eprintln!("{host}: home page unreachable, so this run is not saved or compared");
                    failed += 1;
                    continue;
                }
                let json_path = reports_dir.join(format!("{host}.json"));
                let prev: Option<Report> =
                    std::fs::read_to_string(&json_path).ok().and_then(|s| serde_json::from_str(&s).ok());
                let worse = audit::regressions(prev.as_ref(), &report);
                regressed += worse.len();
                failed += report.counts.fail;
                if json {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    println!("{}", audit::to_markdown(&report));
                }
                if !worse.is_empty() {
                    let _ = writeln!(summary, "### Regressions on {host}");
                    for c in &worse {
                        let _ = writeln!(summary, "- `{}` {} {}", c.id, c.page.as_deref().unwrap_or(""), c.msg);
                    }
                    summary.push('\n');
                }
                if save {
                    std::fs::create_dir_all(&reports_dir)?;
                    std::fs::write(&json_path, serde_json::to_string_pretty(&report)? + "\n")?;
                    std::fs::write(reports_dir.join(format!("{host}.md")), audit::to_markdown(&report))?;
                }
            }
            let reg_file = reports_dir.join("REGRESSIONS.md");
            if summary.is_empty() {
                let _ = std::fs::remove_file(&reg_file);
            } else {
                print!("{summary}");
                if save {
                    std::fs::write(&reg_file, &summary)?;
                }
            }
            let bad = (compare && regressed > 0) || (strict && failed > 0);
            Ok(if bad { ExitCode::FAILURE } else { ExitCode::SUCCESS })
        }
        Cmd::Generate { site, out, signal, block_training } => {
            let cfg = SiteConfig::load(&site)?;
            let out = out.join(cfg.host());
            std::fs::create_dir_all(&out)?;
            let robots = generate::robots_txt(
                &cfg,
                &RobotsOptions {
                    disallow: &cfg.expect.noindex_paths,
                    content_signal: signal.into_iter().filter(|s| !s.is_empty()).map(|s| (s, true)).collect(),
                    block_training: if block_training { TRAINING_AGENTS } else { &[] },
                },
            );
            std::fs::write(out.join("robots.txt"), robots)?;
            std::fs::write(out.join("llms.txt"), generate::llms_txt(&cfg))?;
            let ld = generate::home_json_ld(&cfg);
            std::fs::write(out.join("home.jsonld.json"), serde_json::to_string_pretty(&ld)? + "\n")?;
            let head = generate::head_tags(&cfg, "/", &cfg.entity.name, &cfg.entity.description);
            std::fs::write(out.join("head.example.html"), format!("{head}\n{}\n", generate::ld_script(&ld)))?;
            println!("wrote {}/{{robots.txt,llms.txt,home.jsonld.json,head.example.html}}", out.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}
