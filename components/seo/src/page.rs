//! What the audit reads from one HTML page.

use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

pub struct Page {
    doc: Html,
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("static selector")
}

fn text(el: scraper::ElementRef<'_>) -> String {
    el.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Page {
    pub fn parse(html: &str) -> Self {
        Self { doc: Html::parse_document(html) }
    }

    pub fn title(&self) -> Option<String> {
        self.doc.select(&sel("head title")).next().map(text).filter(|t| !t.is_empty())
    }

    /// `<meta name=...>` or `<meta property=...>` content, case-insensitive key.
    pub fn meta(&self, key: &str) -> Option<String> {
        self.doc.select(&sel("meta")).find_map(|m| {
            let v = m.value();
            let k = v.attr("name").or_else(|| v.attr("property"))?;
            k.eq_ignore_ascii_case(key).then(|| v.attr("content").unwrap_or_default().to_owned())
        })
    }

    pub fn canonical(&self) -> Option<String> {
        self.doc.select(&sel("link[rel~=canonical]")).find_map(|l| l.value().attr("href").map(str::to_owned))
    }

    pub fn lang(&self) -> Option<String> {
        self.doc.select(&sel("html")).next().and_then(|h| h.value().attr("lang").map(str::to_owned))
    }

    pub fn h1_count(&self) -> usize {
        self.doc.select(&sel("h1")).count()
    }

    pub fn images_without_alt(&self) -> usize {
        self.doc.select(&sel("img:not([alt])")).count()
    }

    /// Parsed JSON-LD blocks; `Err` holds the parse error of a broken block.
    pub fn json_ld(&self) -> Vec<Result<Value, String>> {
        self.doc
            .select(&sel(r#"script[type="application/ld+json"]"#))
            .map(|s| serde_json::from_str(&s.inner_html()).map_err(|e| e.to_string()))
            .collect()
    }

    /// Absolute link targets without fragments; skips mailto/tel/javascript.
    pub fn links(&self, base: &Url) -> Vec<Url> {
        self.doc
            .select(&sel("a[href]"))
            .filter_map(|a| a.value().attr("href"))
            .filter(|h| !["mailto:", "tel:", "javascript:"].iter().any(|p| h.to_ascii_lowercase().starts_with(p)))
            .filter_map(|h| base.join(h).ok())
            .map(|mut u| {
                u.set_fragment(None);
                u
            })
            .collect()
    }
}

/// Flatten `@graph` and arrays into the list of typed nodes.
pub fn json_ld_nodes(blocks: &[Result<Value, String>]) -> Vec<&Value> {
    fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
        match v {
            Value::Array(items) => items.iter().for_each(|i| walk(i, out)),
            Value::Object(o) => {
                if let Some(g) = o.get("@graph") {
                    walk(g, out);
                }
                if o.contains_key("@type") {
                    out.push(v);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for b in blocks.iter().flatten() {
        walk(b, &mut out);
    }
    out
}

pub fn node_types(node: &Value) -> Vec<String> {
    match node.get("@type") {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_head_and_graph() {
        let p = Page::parse(
            r#"<html lang="en"><head><title> A &amp; B </title><meta property="og:title" content="A &amp; B"><link rel="canonical" href="/x/"><script type="application/ld+json">{"@graph":[{"@type":"Organization","sameAs":["a"]},{"@type":"WebSite"}]}</script></head><body><h1>x</h1><img src="a.png"></body></html>"#,
        );
        assert_eq!(p.title().as_deref(), Some("A & B"));
        assert_eq!(p.meta("OG:TITLE").as_deref(), Some("A & B"));
        assert_eq!(p.canonical().as_deref(), Some("/x/"));
        assert_eq!(p.lang().as_deref(), Some("en"));
        assert_eq!(p.h1_count(), 1);
        assert_eq!(p.images_without_alt(), 1);
        let blocks = p.json_ld();
        assert_eq!(json_ld_nodes(&blocks).len(), 2);
    }
}
