//! Deterministic search and AI-answer audit. No LLM: same input, same report.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::config::SiteConfig;
use crate::fetch::Fetch;
use crate::page::{Page, json_ld_nodes, node_types};
use crate::robots::{Robots, SEARCH_AGENTS, TRAINING_AGENTS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Pass,
    Info,
    Warn,
    Fail,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Self::Pass => "OK",
            Self::Info => "info",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub id: String,
    pub level: Level,
    pub msg: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Counts {
    pub pass: usize,
    pub info: usize,
    pub warn: usize,
    pub fail: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub site: String,
    pub at: String,
    pub score: u32,
    pub counts: Counts,
    pub pages: usize,
    pub checks: Vec<Check>,
}

pub struct Options {
    pub max_links: usize,
    pub slow: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self { max_links: 80, slow: Duration::from_millis(1500) }
    }
}

#[derive(Default)]
struct Checks(Vec<Check>);

impl Checks {
    fn add(&mut self, id: &str, level: Level, msg: impl Into<String>, page: Option<&str>) {
        self.0.push(Check { id: id.to_owned(), level, msg: msg.into(), page: page.map(str::to_owned) });
    }
}

fn locs(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<loc>") {
        rest = &rest[start + 5..];
        let Some(end) = rest.find("</loc>") else { break };
        let v = rest[..end].trim();
        if !v.is_empty() {
            out.push(v.to_owned());
        }
        rest = &rest[end..];
    }
    out
}

fn has_file_extension(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .and_then(|last| last.rsplit_once('.'))
        .is_some_and(|(_, ext)| (2..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()))
}

#[allow(clippy::too_many_lines)]
pub fn run(cfg: &SiteConfig, fetch: &dyn Fetch, opts: &Options) -> Report {
    let site = &cfg.url;
    let host = cfg.host();
    let mut c = Checks::default();
    let get = |u: &Url| fetch.get(u, false);
    let at = |p: &str| site.join(p).unwrap_or_else(|_| site.clone());

    // ---------- site level ----------
    if site.scheme() != "https" {
        c.add("site.https", Level::Fail, "Site URL is not https", None);
    }

    let robots_res = get(&at("/robots.txt"));
    let robots = if robots_res.status == 200 {
        let r = Robots::parse(&robots_res.body);
        c.add("robots.exists", Level::Pass, "robots.txt found", None);
        if r.sitemaps.is_empty() {
            c.add("robots.sitemap", Level::Warn, "robots.txt has no Sitemap line", None);
        } else {
            c.add("robots.sitemap", Level::Pass, format!("Sitemap: {}", r.sitemaps.join(", ")), None);
        }
        let blocked: Vec<_> = SEARCH_AGENTS.iter().filter(|a| !r.is_allowed(a, "/")).copied().collect();
        if blocked.is_empty() {
            c.add("robots.search-crawlers", Level::Pass, "All search and AI-answer crawlers may read the site", None);
        } else {
            let msg = format!("Search/answer crawlers blocked from the home page: {}", blocked.join(", "));
            c.add("robots.search-crawlers", Level::Fail, msg, None);
        }
        let blocked: Vec<_> = TRAINING_AGENTS.iter().filter(|a| !r.is_allowed(a, "/")).copied().collect();
        let msg = if blocked.is_empty() {
            "Training crawlers allowed".to_owned()
        } else {
            format!("Training crawlers blocked: {}", blocked.join(", "))
        };
        c.add("robots.training-crawlers", Level::Info, msg, None);
        if r.content_signals.is_empty() {
            let msg = "No Content-Signal line (search / ai-input / ai-train preferences unstated)";
            c.add("robots.content-signal", Level::Info, msg, None);
        } else {
            c.add(
                "robots.content-signal",
                Level::Pass,
                format!("Content-Signal: {}", r.content_signals.join(" | ")),
                None,
            );
        }
        r
    } else {
        c.add("robots.exists", Level::Fail, format!("robots.txt returned {}", robots_res.status), None);
        Robots::parse("")
    };

    // sitemap
    let sitemap_url = robots.sitemaps.first().and_then(|s| Url::parse(s).ok()).unwrap_or_else(|| at("/sitemap.xml"));
    let sm = get(&sitemap_url);
    let mut sitemap_urls: Vec<String> = Vec::new();
    if sm.status == 200 {
        sitemap_urls = locs(&sm.body);
        if sm.body.contains("<sitemapindex") {
            sitemap_urls = sitemap_urls
                .iter()
                .take(10)
                .filter_map(|u| Url::parse(u).ok())
                .flat_map(|u| locs(&get(&u).body))
                .collect();
        }
        let level = if sitemap_urls.is_empty() { Level::Fail } else { Level::Pass };
        c.add("sitemap.exists", level, format!("Sitemap lists {} URLs", sitemap_urls.len()), None);
        let foreign: Vec<_> = sitemap_urls
            .iter()
            .filter(|u| Url::parse(u).ok().and_then(|u| u.host_str().map(str::to_owned)).as_deref() != Some(host))
            .take(3)
            .cloned()
            .collect();
        if !foreign.is_empty() {
            c.add("sitemap.host", Level::Fail, format!("Sitemap lists other hosts: {}", foreign.join(", ")), None);
        }
        let lastmods = sm.body.matches("<lastmod>").count();
        if lastmods > 0 {
            c.add("sitemap.lastmod", Level::Pass, format!("{lastmods} URLs carry lastmod"), None);
        } else {
            c.add("sitemap.lastmod", Level::Info, "No lastmod dates", None);
        }
    } else {
        c.add("sitemap.exists", Level::Fail, format!("{sitemap_url} returned {}", sm.status), None);
    }

    // llms.txt
    let llms = get(&at("/llms.txt"));
    if llms.status == 200 {
        let body = llms.body.trim_start();
        let ok = body.strip_prefix('#').is_some_and(|r| r.starts_with(char::is_whitespace) && !r.trim().is_empty());
        if ok {
            c.add("llms.exists", Level::Pass, "llms.txt found", None);
        } else {
            c.add("llms.exists", Level::Warn, "llms.txt does not start with \"# Name\"", None);
        }
    } else {
        let level = if cfg.expect.llms_txt == Some(false) { Level::Info } else { Level::Warn };
        c.add("llms.exists", level, "No /llms.txt", None);
    }

    // ---------- pages ----------
    let max = cfg.max_pages.unwrap_or(30);
    let mut page_urls = vec![site.clone()];
    page_urls.extend(sitemap_urls.iter().filter_map(|u| Url::parse(u).ok()).filter(|u| u != site));
    page_urls.truncate(max);

    let noindex = &cfg.expect.noindex_paths;
    let mut titles: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut descs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut internal: BTreeSet<String> = BTreeSet::new();

    for page_url in &page_urls {
        let path = page_url.path().to_owned();
        let p = Some(path.as_str());
        let res = get(page_url);
        if res.status != 200 {
            let err = res.error.map_or_default(|e| format!(" ({e})"));
            c.add("page.status", Level::Fail, format!("Returned {}{err}", res.status), p);
            continue;
        }
        if res.elapsed > opts.slow {
            c.add("page.ttfb", Level::Warn, format!("Slow response: {} ms", res.elapsed.as_millis()), p);
        }
        let kb = res.body.len() / 1024;
        if kb > 300 {
            c.add("page.size", Level::Warn, format!("HTML is {kb} KB"), p);
        }
        let page = Page::parse(&res.body);

        match page.title() {
            None => c.add("page.title", Level::Fail, "Missing <title>", p),
            Some(t) => {
                let n = t.chars().count();
                if n > 65 {
                    c.add("page.title", Level::Warn, format!("Title is {n} chars (keep under ~60): \"{t}\""), p);
                }
                if n < 15 {
                    c.add("page.title", Level::Warn, format!("Title is short: \"{t}\""), p);
                }
                titles.entry(t).or_default().push(path.clone());
            }
        }

        match page.meta("description").filter(|d| !d.trim().is_empty()) {
            None => c.add("page.description", Level::Fail, "Missing meta description", p),
            Some(d) => {
                let n = d.chars().count();
                if n > 170 {
                    c.add("page.description", Level::Warn, format!("Description is {n} chars (keep 70-160)"), p);
                }
                if n < 50 {
                    c.add("page.description", Level::Warn, format!("Description is short ({n} chars)"), p);
                }
                descs.entry(d).or_default().push(path.clone());
            }
        }

        match page.canonical().and_then(|h| page_url.join(&h).ok()) {
            None => c.add("page.canonical", Level::Warn, "No canonical link", p),
            Some(canon) if canon.host_str() != Some(host) => {
                c.add("page.canonical", Level::Fail, format!("Canonical points to another host: {canon}"), p);
            }
            Some(canon) if canon.path() != path => {
                c.add("page.canonical", Level::Info, format!("Canonical points elsewhere: {}", canon.path()), p);
            }
            Some(_) => {}
        }

        let robots_meta =
            format!("{},{}", page.meta("robots").unwrap_or_default(), res.x_robots_tag.unwrap_or_default());
        let is_noindex = robots_meta.to_ascii_lowercase().contains("noindex");
        if is_noindex && !noindex.iter().any(|n| path.starts_with(n.as_str())) {
            c.add("page.noindex", Level::Fail, "Page is noindex but listed for indexing", p);
        }

        if page.lang().is_none_or(|l| l.trim().is_empty()) {
            c.add("page.lang", Level::Warn, "No <html lang>", p);
        }
        if page.meta("viewport").is_none() {
            c.add("page.viewport", Level::Warn, "No viewport meta", p);
        }
        let missing_og: Vec<_> = ["og:title", "og:description", "og:image", "og:url"]
            .into_iter()
            .filter(|k| page.meta(k).is_none())
            .collect();
        if !missing_og.is_empty() {
            c.add("page.og", Level::Warn, format!("Missing {}", missing_og.join(", ")), p);
        }
        if page.meta("twitter:card").is_none() {
            c.add("page.twitter", Level::Info, "No twitter:card", p);
        }

        let h1 = page.h1_count();
        if h1 != 1 {
            c.add("page.h1", if h1 == 0 { Level::Fail } else { Level::Warn }, format!("Found {h1} <h1>"), p);
        }

        let blocks = page.json_ld();
        let bad = blocks.iter().filter(|b| b.is_err()).count();
        if bad > 0 {
            c.add("page.jsonld", Level::Fail, format!("{bad} JSON-LD block(s) do not parse"), p);
        }
        let nodes = json_ld_nodes(&blocks);
        if nodes.is_empty() {
            c.add("page.jsonld", Level::Warn, "No structured data (JSON-LD)", p);
        }

        let no_alt = page.images_without_alt();
        if no_alt > 0 {
            c.add("page.img-alt", Level::Warn, format!("{no_alt} <img> without alt"), p);
        }

        if page_url == site {
            home_checks(cfg, &nodes, &mut c);
        }

        for l in page.links(page_url) {
            if l.host_str() == Some(host) {
                let q = l.query().map_or_default(|q| format!("?{q}"));
                internal.insert(format!("{}{q}", l.path()));
            }
        }
    }

    for (t, ps) in &titles {
        if ps.len() > 1 {
            c.add("site.dup-title", Level::Warn, format!("Same title on {}: \"{t}\"", ps.join(", ")), None);
        }
    }
    for ps in descs.values() {
        if ps.len() > 1 {
            c.add("site.dup-description", Level::Warn, format!("Same description on {}", ps.join(", ")), None);
        }
    }

    // internal links
    let to_check: Vec<_> = internal.iter().take(opts.max_links).collect();
    let mut broken = Vec::new();
    for p in &to_check {
        let u = at(p);
        let mut s = fetch.get(&u, true).status;
        // Some servers answer HEAD with 404, 405 or 501 for pages that exist: confirm with GET.
        if matches!(s, 404 | 405 | 501) {
            s = get(&u).status;
        }
        if s == 0 || s >= 400 {
            broken.push(format!("{p} ({s})"));
        }
    }
    if broken.is_empty() {
        c.add("site.links", Level::Pass, format!("{} internal links OK", to_check.len()), None);
    } else {
        c.add("site.links", Level::Fail, format!("Broken internal links: {}", broken.join(", ")), None);
    }

    let in_sitemap: BTreeSet<String> =
        sitemap_urls.iter().filter_map(|u| Url::parse(u).ok()).map(|u| u.path().to_owned()).collect();
    let orphans: Vec<_> = internal
        .iter()
        .filter(|p| {
            !p.contains('?')
                && !in_sitemap.contains(*p)
                && !has_file_extension(p)
                && !noindex.iter().any(|n| p.starts_with(n.as_str()))
        })
        .take(10)
        .cloned()
        .collect();
    if !sitemap_urls.is_empty() && !orphans.is_empty() {
        c.add("sitemap.coverage", Level::Info, format!("Linked but not in sitemap: {}", orphans.join(", ")), None);
    }

    let mut counts = Counts::default();
    for chk in &c.0 {
        match chk.level {
            Level::Pass => counts.pass += 1,
            Level::Info => counts.info += 1,
            Level::Warn => counts.warn += 1,
            Level::Fail => counts.fail += 1,
        }
    }
    let penalty = counts.fail * 10 + counts.warn * 2;
    let score = u32::try_from(100usize.saturating_sub(penalty)).unwrap_or(0);
    Report { site: site.to_string(), at: now_rfc3339(), score, counts, pages: page_urls.len(), checks: c.0 }
}

fn home_checks(cfg: &SiteConfig, nodes: &[&serde_json::Value], c: &mut Checks) {
    let found: BTreeSet<String> = nodes.iter().flat_map(|n| node_types(n)).collect();
    let entity = cfg.entity.kind.as_str();
    let want =
        cfg.expect.json_ld_types_on_home.clone().unwrap_or_else(|| vec![entity.to_owned(), "WebSite".to_owned()]);
    let missing: Vec<_> = want.iter().filter(|t| !found.contains(*t)).cloned().collect();
    if missing.is_empty() {
        c.add("home.jsonld-types", Level::Pass, format!("Home has {}", want.join(", ")), None);
    } else {
        c.add("home.jsonld-types", Level::Warn, format!("Home is missing JSON-LD: {}", missing.join(", ")), None);
    }
    let same_as = nodes
        .iter()
        .find(|n| node_types(n).iter().any(|t| t == entity))
        .and_then(|n| n.get("sameAs"))
        .map_or(0, |v| v.as_array().map_or(1, Vec::len));
    if same_as > 0 {
        c.add("home.entity-sameas", Level::Pass, format!("{entity} links {same_as} profile(s) with sameAs"), None);
    } else {
        let msg = format!("No {entity} with sameAs links; AI tools cannot tie the name to its profiles");
        c.add("home.entity-sameas", Level::Warn, msg, None);
    }
}

/// Checks that got worse since the last report: a new warn or fail, or warn turned fail.
pub fn regressions(prev: Option<&Report>, cur: &Report) -> Vec<Check> {
    let Some(prev) = prev else { return Vec::new() };
    let mut before: HashMap<(String, Option<String>), Level> = HashMap::new();
    for chk in &prev.checks {
        let e = before.entry((chk.id.clone(), chk.page.clone())).or_insert(chk.level);
        *e = (*e).max(chk.level);
    }
    cur.checks
        .iter()
        .filter(|chk| matches!(chk.level, Level::Warn | Level::Fail) && chk.id != "page.ttfb")
        .filter(|chk| chk.level > before.get(&(chk.id.clone(), chk.page.clone())).copied().unwrap_or(Level::Pass))
        .cloned()
        .collect()
}

pub fn to_markdown(r: &Report) -> String {
    let mut out = format!(
        "## {} — score {}/100\n{} pages · {} fail · {} warn · {} info · {}\n\n",
        r.site, r.score, r.pages, r.counts.fail, r.counts.warn, r.counts.info, r.at
    );
    for lvl in [Level::Fail, Level::Warn, Level::Info] {
        for chk in r.checks.iter().filter(|x| x.level == lvl) {
            let page = chk.page.as_deref().map_or_default(|p| format!(" {p}"));
            let _ = writeln!(out, "- **{}** `{}`{page}: {}", lvl.label(), chk.id, chk.msg);
        }
    }
    out
}

/// UTC timestamp without a date crate (civil-from-days, Howard Hinnant).
fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chk(id: &str, level: Level) -> Check {
        Check { id: id.into(), level, msg: String::new(), page: None }
    }

    fn report(checks: Vec<Check>) -> Report {
        Report { site: String::new(), at: String::new(), score: 0, counts: Counts::default(), pages: 0, checks }
    }

    #[test]
    fn finds_only_new_or_worse_problems() {
        let prev = report(vec![chk("a", Level::Warn), chk("b", Level::Pass)]);
        let cur = report(vec![
            chk("a", Level::Warn),
            chk("b", Level::Fail),
            chk("c", Level::Warn),
            chk("page.ttfb", Level::Warn),
        ]);
        let ids: Vec<_> = regressions(Some(&prev), &cur).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["b", "c"]);
        assert!(regressions(None, &cur).is_empty());
    }

    #[test]
    fn reads_sitemap_locs_and_extensions() {
        assert_eq!(locs("<url><loc> https://a/ </loc></url><loc>https://a/b</loc>"), ["https://a/", "https://a/b"]);
        assert!(has_file_extension("/icon-512.png"));
        assert!(!has_file_extension("/blog/v1.0-release/"));
    }

    #[test]
    fn timestamp_shape() {
        let t = now_rfc3339();
        assert_eq!(t.len(), 20);
        assert!(t.ends_with('Z'));
    }
}
