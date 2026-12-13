//! Turn a site config into the files and tags a site needs. Plain text and JSON, so any stack can use them.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};

use crate::config::{EntityType, SiteConfig};
use crate::robots::SEARCH_AGENTS;

/// Entity, `WebSite` and (optional) `SoftwareApplication` as one `@graph` for the home page.
pub fn home_json_ld(cfg: &SiteConfig) -> Value {
    let e = &cfg.entity;
    let entity_id = cfg.abs(if e.kind == EntityType::Person { "/#person" } else { "/#organization" });
    let mut entity = Map::new();
    entity.insert("@type".into(), json!(e.kind.as_str()));
    entity.insert("@id".into(), json!(entity_id));
    entity.insert("name".into(), json!(e.name));
    entity.insert("url".into(), json!(cfg.url.as_str()));
    entity.insert("description".into(), json!(e.description));
    let mut opt = |k: &str, v: Option<Value>| {
        if let Some(v) = v {
            entity.insert(k.into(), v);
        }
    };
    let list = |v: &Vec<String>| (!v.is_empty()).then(|| json!(v));
    opt("alternateName", list(&e.alternate_name));
    opt("logo", e.logo.as_deref().map(|l| json!(cfg.abs(l))));
    opt("image", e.image.as_deref().map(|i| json!(cfg.abs(i))));
    opt("email", e.email.as_ref().map(|x| json!(x)));
    opt("jobTitle", e.job_title.as_ref().map(|x| json!(x)));
    opt("sameAs", list(&e.same_as));
    opt("knowsAbout", list(&e.knows_about));
    opt(
        "founder",
        e.founder.as_ref().map(|f| {
            let mut p = Map::new();
            p.insert("@type".into(), json!("Person"));
            p.insert("name".into(), json!(f.name));
            if let Some(u) = &f.url {
                p.insert("url".into(), json!(u));
            }
            if let Some(j) = &f.job_title {
                p.insert("jobTitle".into(), json!(j));
            }
            if !f.same_as.is_empty() {
                p.insert("sameAs".into(), json!(f.same_as));
            }
            Value::Object(p)
        }),
    );

    let mut graph = vec![
        Value::Object(entity),
        json!({
            "@type": "WebSite",
            "@id": cfg.abs("/#website"),
            "name": e.name,
            "url": cfg.url.as_str(),
            "publisher": { "@id": entity_id },
        }),
    ];
    if let Some(s) = &cfg.software {
        let mut app = json!({
            "@type": "SoftwareApplication",
            "@id": cfg.abs("/#software"),
            "name": s.name,
            "description": s.description,
            "url": s.url.as_deref().unwrap_or(cfg.url.as_str()),
            "applicationCategory": s.application_category,
            "publisher": { "@id": entity_id },
        });
        if !s.operating_system.is_empty() {
            app["operatingSystem"] = json!(s.operating_system.join(", "));
        }
        graph.push(app);
    }
    json!({ "@context": "https://schema.org", "@graph": graph })
}

/// `FAQPage` from question/answer pairs that are already visible on the page.
pub fn faq_json_ld(pairs: &[(String, String)]) -> Value {
    let items: Vec<_> = pairs
        .iter()
        .map(|(q, a)| json!({ "@type": "Question", "name": q, "acceptedAnswer": { "@type": "Answer", "text": a } }))
        .collect();
    json!({ "@context": "https://schema.org", "@type": "FAQPage", "mainEntity": items })
}

/// `BreadcrumbList` from (name, absolute URL) pairs.
pub fn breadcrumb_json_ld(items: &[(String, String)]) -> Value {
    let list: Vec<_> = items
        .iter()
        .enumerate()
        .map(|(i, (name, url))| json!({ "@type": "ListItem", "position": i + 1, "name": name, "item": url }))
        .collect();
    json!({ "@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": list })
}

#[derive(Debug, Default)]
pub struct RobotsOptions<'a> {
    pub disallow: &'a [String],
    /// Cloudflare content signals as (key, yes/no). Leave a key out to state no preference.
    pub content_signal: Vec<(String, bool)>,
    /// Training crawlers to block, only if the owner chooses to.
    pub block_training: &'a [&'a str],
}

pub fn robots_txt(cfg: &SiteConfig, o: &RobotsOptions<'_>) -> String {
    let mut out = String::new();
    if !o.content_signal.is_empty() {
        let parts: Vec<_> =
            o.content_signal.iter().map(|(k, v)| format!("{k}={}", if *v { "yes" } else { "no" })).collect();
        let _ = writeln!(out, "Content-Signal: {}", parts.join(", "));
    }
    let disallow = |out: &mut String| {
        out.push_str("Allow: /\n");
        for d in o.disallow {
            let _ = writeln!(out, "Disallow: {d}");
        }
        out.push('\n');
    };
    out.push_str("User-agent: *\n");
    disallow(&mut out);
    out.push_str("# Search and AI-answer crawlers: welcome\n");
    for a in SEARCH_AGENTS {
        let _ = writeln!(out, "User-agent: {a}");
    }
    disallow(&mut out);
    if !o.block_training.is_empty() {
        out.push_str("# Training crawlers: blocked by owner choice\n");
        for a in o.block_training {
            let _ = writeln!(out, "User-agent: {a}");
        }
        out.push_str("Disallow: /\n\n");
    }
    let _ = writeln!(out, "Sitemap: {}", cfg.abs("/sitemap.xml"));
    out
}

pub fn llms_txt(cfg: &SiteConfig) -> String {
    let mut out = format!("# {}\n\n", cfg.entity.name);
    let Some(l) = &cfg.llms else {
        let _ = writeln!(out, "> {}", cfg.entity.description);
        return out;
    };
    let _ = writeln!(out, "> {}\n", l.summary);
    if let Some(d) = &l.details {
        let _ = writeln!(out, "{d}\n");
    }
    for s in &l.sections {
        let _ = writeln!(out, "## {}\n", s.title);
        for k in &s.links {
            let note = k.note.as_deref().map(|n| format!(": {n}")).unwrap_or_default();
            let _ = writeln!(out, "- [{}]({}){note}", k.title, cfg.abs(&k.url));
        }
        out.push('\n');
    }
    out
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

/// The `<head>` tags for one plain HTML page.
pub fn head_tags(cfg: &SiteConfig, path: &str, title: &str, description: &str) -> String {
    let url = cfg.abs(path);
    let img = cfg.abs(cfg.entity.image.as_deref().unwrap_or("/social.png"));
    let (t, d, n) = (esc(title), esc(description), esc(&cfg.entity.name));
    [
        format!("<title>{t}</title>"),
        format!(r#"<meta name="description" content="{d}" />"#),
        format!(r#"<link rel="canonical" href="{url}" />"#),
        r#"<meta property="og:type" content="website" />"#.to_owned(),
        format!(r#"<meta property="og:site_name" content="{n}" />"#),
        format!(r#"<meta property="og:title" content="{t}" />"#),
        format!(r#"<meta property="og:description" content="{d}" />"#),
        format!(r#"<meta property="og:url" content="{url}" />"#),
        format!(r#"<meta property="og:image" content="{img}" />"#),
        r#"<meta name="twitter:card" content="summary_large_image" />"#.to_owned(),
    ]
    .join("\n")
}

/// Safe to drop inside a page: `<` is escaped so the JSON cannot close the script tag.
pub fn ld_script(data: &Value) -> String {
    format!(r#"<script type="application/ld+json">{}</script>"#, data.to_string().replace('<', "\\u003c"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::robots::Robots;

    fn cfg() -> SiteConfig {
        serde_json::from_value(json!({
            "url": "https://example.com/",
            "entity": { "type": "Organization", "name": "Ex", "description": "An example.", "sameAs": ["https://github.com/ex"] },
            "expect": { "noindexPaths": ["/api/"] }
        }))
        .unwrap()
    }

    #[test]
    fn robots_keeps_search_crawlers_in_and_api_out() {
        let c = cfg();
        let txt = robots_txt(
            &c,
            &RobotsOptions {
                disallow: &c.expect.noindex_paths,
                content_signal: vec![("search".into(), true)],
                block_training: &[],
            },
        );
        let r = Robots::parse(&txt);
        for a in SEARCH_AGENTS {
            assert!(r.is_allowed(a, "/"), "{a} should be allowed");
            assert!(!r.is_allowed(a, "/api/x"), "{a} should not read /api/");
        }
        assert_eq!(r.sitemaps, ["https://example.com/sitemap.xml"]);
        assert!(txt.starts_with("Content-Signal: search=yes\n"));
    }

    #[test]
    fn home_graph_links_publisher() {
        let v = home_json_ld(&cfg());
        let g = v["@graph"].as_array().unwrap();
        assert_eq!(g[0]["@id"], "https://example.com/#organization");
        assert_eq!(g[1]["publisher"]["@id"], g[0]["@id"]);
        assert_eq!(g[0]["sameAs"][0], "https://github.com/ex");
    }

    #[test]
    fn script_cannot_break_out() {
        assert!(!ld_script(&json!({ "x": "</script>" })).contains("</script>\""));
    }
}
