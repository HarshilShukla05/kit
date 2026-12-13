# The parts that need Claude (keep these short to save usage)

The audit, generators and daily check are plain code. Use Claude only for the
steps below, and give it the site config plus the latest `reports/<host>.md`
instead of letting it re-crawl the site.

## 1. Target searches (once per site, then every 2-3 months)

Prompt:
> Read `sites/<host>.json` and `reports/<host>.md`. Using web search, list 10-20
> searches this site should win: brand, problem ("how do I ..."), comparison
> ("X vs Y", "X alternative") and how-to. For each, name who ranks today and the
> one page on this site that should answer it, or "(new) /path/" if none does.
> Update `targetQueries` in the config. Do not invent search volumes; mark
> queries that Search Console data later confirms.

After Google Search Console has 4+ weeks of data, replace guesses with the
real queries from its Performance report (export CSV and paste the top 50).

## 2. Answer-style pages (one page per run)

Prompt:
> Write `/<path>/` to answer "<query>". Use the product's own docs and facts
> from the config only. Structure: H1 that repeats the question in plain words;
> a 2-3 sentence direct answer first; then steps or a comparison table; then a
> short FAQ of 3-5 real follow-up questions; then one link to the product page.
> Name alternatives honestly. No claims the product does not make. Keep the
> title under 60 characters and the description 120-155.

Rules that make pages get cited by AI answer engines:
- Lead with the answer. Engines quote the first clear sentence.
- One question per page, stated in the H1 and the URL.
- Concrete facts (numbers, platforms, limits) beat adjectives.
- Keep entity names consistent with the config (`entity.name`, product terms).
- Add the page to `llms.txt` and let the sitemap pick it up.
- Every new page and copy change goes to the owner for a yes before merge.

## 3. Monthly review (5 minutes)

> Read `reports/*.md` and the Search Console + Bing Webmaster exports. List the
> 3 changes with the most expected impact. Do not rewrite pages unasked.
