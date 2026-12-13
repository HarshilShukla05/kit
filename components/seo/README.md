# kit-seo

Search (SEO) and AI-answer (GEO) audit and fix generator for every site you run.
One JSON file per site; the audit is plain Rust with no LLM, so the daily check
costs nothing and gives the same answer for the same site.

| Part | What it does | Uses Claude? |
| --- | --- | --- |
| `sites/*.json` | One config per site: URL, entity facts, profiles (`sameAs`), what the home page must carry, where the code lives | no |
| `kit-seo audit` | Checks robots.txt (search and AI-answer crawlers, `Content-Signal`), sitemap, llms.txt, title, description, canonical, noindex, Open Graph, JSON-LD (types, parse errors, `sameAs`), `<h1>`, `lang`, viewport, image alt, duplicate titles, broken internal links, slow or heavy pages | no |
| `kit-seo generate` | Writes robots.txt, llms.txt, home JSON-LD and a `<head>` example from a config | no |
| `.github/workflows/seo-audit.yml` | Daily audit at 08:00 IST; saves `reports/`; opens one issue when a check gets worse | no |
| `prompts/claude-checklist.md` | The only steps that need Claude: target searches, answer pages, a monthly review | yes |

## Use

Run from this folder.

```sh
cargo run --release -- audit                                       # every site, live
cargo run --release -- audit sites/discomp.cloud.json              # one site
cargo run --release -- audit sites/discomp.cloud.json --dir ../../../discomp-web/dist   # a build, before deploy
cargo run --release -- audit sites/discomp.cloud.json --base https://staging.discomp.cloud
cargo run --release -- generate sites/harshil.discomp.cloud.json --out out
```

Flags: `--save` writes `reports/<host>.json` and `.md`; `--compare` exits 1 when a
check got worse than the saved report; `--strict` exits 1 on any failure;
`--json` prints JSON. Score is `100 - 10 per fail - 2 per warn`.

If the home page cannot be reached at all (network error), the run is not
saved or compared, so a network blip does not open an issue.

## Add a site

1. Copy a file in `sites/` and fill in the URL, entity and `sameAs` profiles.
2. `cargo run -- audit sites/<new>.json` and fix what it lists (`generate` helps).
3. Push. The daily workflow picks it up.

## Target searches

`targetQueries` in a config lists the searches a site should win. This repo is
public, so keep a site's target list here only if you are happy for it to be
seen; otherwise keep it in a private copy of the config and pass that file to
the audit.

## Signals by choice, not by default

`generate` writes `Content-Signal: search=yes, ai-input=yes`. `ai-train` is left
out: allowing or blocking model training is the owner's call
(`--signal search,ai-input,ai-train`, or `--block-training`).

## Owner sign-ins (one time per site)

- Google Search Console: add a Domain property, verify with a DNS TXT record in
  Cloudflare, submit `/sitemap.xml`.
- Bing Webmaster Tools: import the site from Search Console. Bing also feeds
  ChatGPT search, Copilot and DuckDuckGo.
