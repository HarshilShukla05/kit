//! Where the audit reads pages from: the live site over HTTP, another origin, or a local build folder.

use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use url::Url;

#[derive(Debug, Default)]
pub struct Response {
    pub status: u16,
    pub body: String,
    pub elapsed: Duration,
    pub x_robots_tag: Option<String>,
    pub error: Option<String>,
}

pub trait Fetch {
    /// Fetch a URL on the audited site. `head` asks only for the status.
    fn get(&self, url: &Url, head: bool) -> Response;
}

/// Live HTTP. With `base`, requests for the site's own host go to that origin instead.
pub struct Http {
    agent: ureq::Agent,
    site: Url,
    base: Option<Url>,
}

impl Http {
    pub fn new(site: &Url, base: Option<Url>) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent("kit-seo-audit/0.1")
            .build()
            .into();
        Self { agent, site: site.clone(), base }
    }

    fn target(&self, url: &Url) -> Url {
        match &self.base {
            Some(base) if url.host_str() == self.site.host_str() => {
                let mut u = base.join(url.path()).unwrap_or_else(|_| base.clone());
                u.set_query(url.query());
                u
            }
            _ => url.clone(),
        }
    }
}

impl Fetch for Http {
    fn get(&self, url: &Url, head: bool) -> Response {
        let started = Instant::now();
        let target = self.target(url);
        let result = if head {
            self.agent.head(target.as_str()).call()
        } else {
            self.agent.get(target.as_str()).header("accept", "text/html,*/*").call()
        };
        match result {
            Ok(mut res) => {
                let status = res.status().as_u16();
                let x_robots_tag = res.headers().get("x-robots-tag").and_then(|v| v.to_str().ok()).map(str::to_owned);
                let body = if head { String::new() } else { res.body_mut().read_to_string().unwrap_or_default() };
                Response { status, body, elapsed: started.elapsed(), x_robots_tag, error: None }
            }
            Err(e) => Response { elapsed: started.elapsed(), error: Some(e.to_string()), ..Response::default() },
        }
    }
}

/// A static build folder (for example `dist/`), checked before it deploys.
pub struct Dir {
    root: PathBuf,
}

impl Dir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn resolve(&self, path: &str) -> Option<PathBuf> {
        let rel = Path::new(path.trim_start_matches('/'));
        if rel.components().any(|c| matches!(c, Component::ParentDir)) {
            return None;
        }
        let base = self.root.join(rel);
        let candidates = [base.clone(), base.join("index.html"), base.with_extension("html")];
        candidates.into_iter().find(|p| p.is_file())
    }
}

impl Fetch for Dir {
    fn get(&self, url: &Url, head: bool) -> Response {
        let started = Instant::now();
        let Some(file) = self.resolve(url.path()) else {
            return Response { status: 404, elapsed: started.elapsed(), ..Response::default() };
        };
        let body = if head { String::new() } else { std::fs::read_to_string(&file).unwrap_or_default() };
        Response { status: 200, body, elapsed: started.elapsed(), ..Response::default() }
    }
}
