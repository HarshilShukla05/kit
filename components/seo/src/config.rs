//! One JSON file per site in `sites/`. This is the only file you edit to add a site.

use std::path::Path;

use anyhow::Context;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum EntityType {
    Organization,
    Person,
}

impl EntityType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Organization => "Organization",
            Self::Person => "Person",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub name: String,
    pub url: Option<String>,
    pub job_title: Option<String>,
    #[serde(default)]
    pub same_as: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entity {
    #[serde(rename = "type")]
    pub kind: EntityType,
    pub name: String,
    #[serde(default)]
    pub alternate_name: Vec<String>,
    pub description: String,
    pub logo: Option<String>,
    pub image: Option<String>,
    pub email: Option<String>,
    pub job_title: Option<String>,
    pub founder: Option<Person>,
    /// Profile URLs that show this is the same entity everywhere: GitHub, `LinkedIn`, X and so on.
    #[serde(default)]
    pub same_as: Vec<String>,
    #[serde(default)]
    pub knows_about: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Software {
    pub name: String,
    pub description: String,
    pub application_category: String,
    #[serde(default)]
    pub operating_system: Vec<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Expect {
    /// JSON-LD `@type`s the home page must carry. Defaults to the entity type and `WebSite`.
    pub json_ld_types_on_home: Option<Vec<String>>,
    /// Set to false for sites that should not publish llms.txt.
    pub llms_txt: Option<bool>,
    /// Path prefixes that are meant to be noindex (owner portals, verify pages).
    #[serde(default)]
    pub noindex_paths: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Intent {
    Brand,
    Problem,
    Compare,
    #[serde(rename = "how-to")]
    HowTo,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Query {
    pub q: String,
    pub intent: Intent,
    pub page: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LlmsLink {
    pub title: String,
    pub url: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LlmsSection {
    pub title: String,
    pub links: Vec<LlmsLink>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Llms {
    pub summary: String,
    pub details: Option<String>,
    #[serde(default)]
    pub sections: Vec<LlmsSection>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Source {
    pub repo: Option<String>,
    pub host: Option<String>,
    pub deploy: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteConfig {
    /// Public URL of the home page, with trailing slash.
    pub url: url::Url,
    pub entity: Entity,
    pub software: Option<Software>,
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub expect: Expect,
    /// Max pages to audit, taken from the sitemap. The home page is always included.
    pub max_pages: Option<usize>,
    /// Searches this site should win. Used by the Claude checklist and Search Console review.
    #[serde(default)]
    pub target_queries: Vec<Query>,
    pub llms: Option<Llms>,
}

impl SiteConfig {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let raw = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        serde_json::from_str(&raw).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn host(&self) -> &str {
        self.url.host_str().unwrap_or_default()
    }

    /// Resolve a site path (or absolute URL) against the site URL.
    pub fn abs(&self, path: &str) -> String {
        self.url.join(path).map_or_else(|_| path.to_owned(), |u| u.to_string())
    }
}
