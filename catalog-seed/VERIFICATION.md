# Specula — catalog-seed verification

Verification date: 2026-11-27  
Feeds tested: 52 — 52 parsed successfully, 0 failed.

`content_type` = `feed` means the body was fetched over HTTPS and parsed
as a valid syndication feed (RSS/Atom/JSON Feed). `latest` is the newest
item publication date returned by the feed.

Reproduce with:

```

cargo run -p specula-cli -- verify-catalog --dir catalog-seed

```


## ai (16 feeds)

| id | name | url | http | type | items | latest item | tested |
|---|---|---|---|---|---|---|---|
| the-decoder | The Decoder | https://the-decoder.com/feed/ | 200 | feed | 10 | 2026-11-27 | 2026-11-27 |
| mit-tech-review-ai | MIT Technology Review — AI | https://www.technologyreview.com/topic/artificial-intelligence/feed | 200 | feed | 10 | 2026-11-25 | 2026-11-27 |
| verge-ai | The Verge — AI | https://www.theverge.com/rss/ai-artificial-intelligence/index.xml | 200 | feed | 10 | 2026-11-27 | 2026-11-27 |
| ars-technica-ai | Ars Technica — AI | https://arstechnica.com/ai/feed/ | 200 | feed | 20 | 2026-11-25 | 2026-11-27 |
| openai-news | OpenAI News | https://openai.com/news/rss.xml | 200 | feed | 1430 | 2026-11-24 | 2026-11-27 |
| deepmind-blog | Google DeepMind Blog | https://deepmind.google/blog/rss.xml | 200 | feed | 100 | 2026-11-24 | 2026-11-27 |
| google-ai-blog | Google AI Blog | https://blog.google/technology/ai/rss/ | 200 | feed | 20 | 2026-11-24 | 2026-11-27 |
| huggingface-blog | Hugging Face Blog | https://huggingface.co/blog/feed.xml | 200 | feed | 919 | 2026-11-27 | 2026-11-27 |
| import-ai | Import AI (Jack Clark) | https://importai.substack.com/feed | 200 | feed | 20 | 2026-11-23 | 2026-11-27 |
| latent-space | Latent Space | https://www.latent.space/feed | 200 | feed | 20 | 2026-11-26 | 2026-11-27 |
| interconnects | Interconnects (Nathan Lambert) | https://www.interconnects.ai/feed | 200 | feed | 20 | 2026-11-14 | 2026-11-27 |
| techcrunch-ai | TechCrunch — AI | https://techcrunch.com/category/artificial-intelligence/feed/ | 200 | feed | 20 | 2026-11-26 | 2026-11-27 |
| arxiv-ai | arXiv — Artificial Intelligence | https://export.arxiv.org/rss/cs.AI | 200 | feed | 398 | 2026-11-27 | 2026-11-27 |
| simon-willison | Simon Willison | https://simonwillison.net/atom/everything/ | 200 | feed | 30 | 2026-11-26 | 2026-11-27 |
| one-useful-thing | One Useful Thing (Ethan Mollick) | https://www.oneusefulthing.org/feed | 200 | feed | 20 | 2026-11-09 | 2026-11-27 |
| ai-snake-oil | AI Snake Oil | https://www.aisnakeoil.com/feed | 200 | feed | 20 | 2026-11-23 | 2026-11-27 |

## cybersecurity (15 feeds)

| id | name | url | http | type | items | latest item | tested |
|---|---|---|---|---|---|---|---|
| krebs | Krebs on Security | https://krebsonsecurity.com/feed/ | 200 | feed | 10 | 2026-11-21 | 2026-11-27 |
| the-hacker-news | The Hacker News | https://feeds.feedburner.com/TheHackersNews | 200 | feed | 50 | 2026-11-27 | 2026-11-27 |
| bleepingcomputer | BleepingComputer | https://www.bleepingcomputer.com/feed/ | 200 | feed | 15 | 2026-11-27 | 2026-11-27 |
| securityweek | SecurityWeek | https://www.securityweek.com/feed/ | 200 | feed | 10 | 2026-11-27 | 2026-11-27 |
| dark-reading | Dark Reading | https://www.darkreading.com/rss.xml | 200 | feed | 50 | 2026-11-27 | 2026-11-27 |
| the-record | The Record (Recorded Future) | https://therecord.media/feed | 200 | feed | 5 | 2026-11-27 | 2026-11-27 |
| cisa-advisories | CISA Cybersecurity Advisories | https://www.cisa.gov/cybersecurity-advisories/all.xml | 200 | feed | 30 | 2026-11-27 | 2026-11-27 |
| schneier-security | Schneier on Security | https://www.schneier.com/feed/ | 200 | feed | 10 | 2026-11-27 | 2026-11-27 |
| graham-cluley | Graham Cluley | https://www.grahamcluley.com/feed/ | 200 | feed | 20 | 2026-11-26 | 2026-11-27 |
| dfir-report | The DFIR Report | https://thedfirreport.com/feed/ | 200 | feed | 10 | 2026-08-24 | 2026-11-27 |
| unit42 | Palo Alto Unit 42 | https://unit42.paloaltonetworks.com/feed/ | 200 | feed | 15 | 2026-11-25 | 2026-11-27 |
| project-zero | Google Project Zero | https://googleprojectzero.blogspot.com/feeds/posts/default | 200 | feed | 10 | 2026-11-23 | 2026-11-27 |
| volexity | Volexity | https://www.volexity.com/feed/ | 200 | feed | 10 | 2026-10-16 | 2026-11-27 |
| risky-biz | Risky Business | https://risky.biz/rss.xml | 200 | feed | 10 | 2026-11-26 | 2026-11-27 |
| sans-isc | SANS Internet Storm Center | https://isc.sans.edu/rssfeed.xml | 200 | feed | 10 | 2026-11-25 | 2026-11-27 |

## development (11 feeds)

| id | name | url | http | type | items | latest item | tested |
|---|---|---|---|---|---|---|---|
| hacker-news | Hacker News | https://news.ycombinator.com/rss | 200 | feed | 30 | 2026-11-27 | 2026-11-27 |
| lobsters | Lobsters | https://lobste.rs/rss | 200 | feed | 25 | 2026-11-27 | 2026-11-27 |
| the-new-stack | The New Stack | https://thenewstack.io/feed/ | 200 | feed | 26 | 2026-11-27 | 2026-11-27 |
| smashing-magazine | Smashing Magazine | https://www.smashingmagazine.com/feed/ | 200 | feed | 40 | 2026-11-17 | 2026-11-27 |
| infoq | InfoQ | https://feed.infoq.com/ | 200 | feed | 15 | 2026-11-27 | 2026-11-27 |
| changelog | Changelog | https://changelog.com/feed | 200 | feed | 50 | 2026-11-24 | 2026-11-27 |
| cloudflare-blog | Cloudflare Blog | https://blog.cloudflare.com/rss/ | 200 | feed | 20 | 2026-11-25 | 2026-11-27 |
| nodejs-blog | Node.js Blog | https://nodejs.org/en/feed/blog.xml | 200 | feed | 1076 | 2026-11-26 | 2026-11-27 |
| rust-blog | Rust Blog | https://blog.rust-lang.org/feed.xml | 200 | feed | 10 | 2026-11-27 | 2026-11-27 |
| python-blog | Python Insider | https://blog.python.org/feeds/posts/default | 200 | feed | 50 | 2026-11-16 | 2026-11-27 |
| react-blog | React Blog | https://react.dev/rss.xml | 200 | feed | 24 | 2026-09-09 | 2026-11-27 |

## open_source (8 feeds)

| id | name | url | http | type | items | latest item | tested |
|---|---|---|---|---|---|---|---|
| lwn-net | LWN.net | https://lwn.net/headlines/rss | 200 | feed | 15 | 2026-11-27 | 2026-11-27 |
| phoronix | Phoronix | https://www.phoronix.com/rss.php | 200 | feed | 32 | 2026-11-27 | 2026-11-27 |
| its-foss | It's FOSS | https://itsfoss.com/feed/ | 200 | feed | 15 | 2026-11-27 | 2026-11-27 |
| omg-ubuntu | OMG! Ubuntu | https://www.omgubuntu.co.uk/feed | 200 | feed | 18 | 2026-11-27 | 2026-11-27 |
| 9to5linux | 9to5Linux | https://9to5linux.com/feed | 200 | feed | 10 | 2026-11-27 | 2026-11-27 |
| fedoramagazine | Fedora Magazine | https://fedoramagazine.org/feed/ | 200 | feed | 10 | 2026-11-27 | 2026-11-27 |
| redhat-blog | Red Hat Blog | https://www.redhat.com/en/blog/rss.xml | 200 | feed | 10 | 2026-11-27 | 2026-11-27 |
| ubuntu-blog | Ubuntu Blog (Canonical) | https://canonical.com/blog/feed | 200 | feed | 12 | 2026-11-27 | 2026-11-27 |
