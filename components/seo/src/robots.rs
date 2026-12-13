//! Minimal robots.txt parser with RFC 9309 group matching.

/// Crawlers that decide whether a site appears in search and AI answers. Blocking these hurts reach.
pub const SEARCH_AGENTS: &[&str] = &[
    "Googlebot",
    "Bingbot",
    "OAI-SearchBot",
    "ChatGPT-User",
    "Claude-SearchBot",
    "Claude-User",
    "PerplexityBot",
    "Perplexity-User",
    "DuckAssistBot",
];

/// Crawlers that collect model training data. Allowing or blocking these is the owner's choice.
pub const TRAINING_AGENTS: &[&str] =
    &["GPTBot", "ClaudeBot", "Google-Extended", "Applebot-Extended", "CCBot", "meta-externalagent"];

#[derive(Debug, Default)]
struct Group {
    agents: Vec<String>,
    rules: Vec<(bool, String)>,
}

#[derive(Debug, Default)]
pub struct Robots {
    groups: Vec<Group>,
    pub sitemaps: Vec<String>,
    pub content_signals: Vec<String>,
}

impl Robots {
    pub fn parse(txt: &str) -> Self {
        let mut r = Self::default();
        let mut last_was_agent = false;
        for raw in txt.lines() {
            let line = raw.split('#').next().unwrap_or_default().trim();
            let Some((key, val)) = line.split_once(':') else { continue };
            let key = key.trim().to_ascii_lowercase();
            let val = val.trim();
            if key == "user-agent" {
                if !last_was_agent || r.groups.is_empty() {
                    r.groups.push(Group::default());
                }
                if let Some(g) = r.groups.last_mut() {
                    g.agents.push(val.to_ascii_lowercase());
                }
                last_was_agent = true;
                continue;
            }
            last_was_agent = false;
            match key.as_str() {
                "sitemap" => r.sitemaps.push(val.to_owned()),
                "content-signal" => r.content_signals.push(val.to_owned()),
                "allow" | "disallow" => {
                    // An empty Disallow means "allow everything".
                    if key == "disallow" && val.is_empty() {
                        continue;
                    }
                    if let Some(g) = r.groups.last_mut() {
                        g.rules.push((key == "allow", val.to_owned()));
                    }
                }
                _ => {}
            }
        }
        r
    }

    fn group_for(&self, agent: &str) -> Option<&Group> {
        let a = agent.to_ascii_lowercase();
        self.groups
            .iter()
            .find(|g| g.agents.contains(&a))
            .or_else(|| self.groups.iter().find(|g| g.agents.iter().any(|x| x == "*")))
    }

    /// Longest matching rule wins; Allow wins a tie.
    pub fn is_allowed(&self, agent: &str, path: &str) -> bool {
        let Some(g) = self.group_for(agent) else { return true };
        let mut best: Option<(bool, usize)> = None;
        for (allow, pattern) in &g.rules {
            if !matches(pattern, path) {
                continue;
            }
            let len = pattern.len();
            match best {
                Some((_, l)) if len < l => {}
                Some((true, l)) if len == l => {}
                _ => best = Some((*allow, len)),
            }
        }
        best.is_none_or(|(allow, _)| allow)
    }
}

/// Match a robots.txt path pattern with `*` wildcards and an optional `$` end anchor.
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = pattern.strip_suffix('$').map_or((pattern, false), |p| (p, true));
    let parts: Vec<&str> = pattern.split('*').collect();
    let mut pos = 0;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            if !path.starts_with(part) {
                return false;
            }
            pos = part.len();
            continue;
        }
        match path[pos..].find(part) {
            Some(found) => pos += found + part.len(),
            None => return false,
        }
    }
    if !anchored {
        return true;
    }
    // With `$`, the last literal part must end the path.
    parts.last().is_some_and(|last| path.ends_with(last)) && (parts.len() > 1 || pos == path.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_longest_match() {
        let r = Robots::parse(
            "User-agent: *\nDisallow: /\n\nUser-agent: Googlebot\nUser-agent: Bingbot\nAllow: /\nDisallow: /api/\nContent-Signal: search=yes\nSitemap: https://x.dev/sitemap.xml",
        );
        assert!(!r.is_allowed("GPTBot", "/"));
        assert!(r.is_allowed("Bingbot", "/"));
        assert!(!r.is_allowed("Googlebot", "/api/x"));
        assert_eq!(r.sitemaps, ["https://x.dev/sitemap.xml"]);
        assert_eq!(r.content_signals.len(), 1);
    }

    #[test]
    fn wildcards_and_anchors() {
        assert!(matches("/*.pdf$", "/a/b.pdf"));
        assert!(!matches("/*.pdf$", "/a/b.pdf?x"));
        assert!(matches("/verify", "/verify/abc"));
        assert!(matches("/exact$", "/exact"));
        assert!(!matches("/exact$", "/exactly"));
    }

    #[test]
    fn no_rules_means_allowed() {
        assert!(Robots::parse("").is_allowed("Googlebot", "/"));
        assert!(Robots::parse("User-agent: *\nDisallow:").is_allowed("Googlebot", "/"));
    }
}
