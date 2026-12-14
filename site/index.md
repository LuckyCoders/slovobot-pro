# Slovobot

You chat, I count.

An open-source Telegram bot for group chats written in Rust. It counts chat activity and top words, tracks plus and minus reputation, renders quote stickers natively without headless browsers, and runs daily group awards.

- Add to Telegram group (https://t.me/slovobot_pro_bot?startgroup=true)
- Source code on GitHub (https://github.com/websanya/slovobot-pro)

## What the bot does inside a group

One container replaces three or four separate bots. Everything runs in a single static Rust binary (~40 MB distroless image) backed by PostgreSQL 19.

### Daily games

Members join once with /reg and can opt out permanently with /unreg (admins can also switch the pool to recent active writers via /day_settings). Both games roll independently once per chat day in the group's own IANA timezone.

- Three suspense lines followed by a real Telegram ping on the initial draw (repeat calls remind quietly without pinging).
- On-the-fly 512x512 transparent WebP badge sticker composited with the winner's avatar, display name, win count, and streak badge.
- Consecutive streak tracking (double, hat-trick, 4+ runs) and a dedicated combo badge when one person takes both titles on the same day.
- Inline stats panels (/pidor_stats, /human_stats) switching between month, year, all time, and group records.

### Quote stickers

Reply with /q to turn one message or a range (/q 3, /q -3) into a WebP sticker, transparent PNG, backdrop photo, or 9:16 Stories card. Rendering uses tiny-skia and cosmic-text directly on CPU with no Chrome or Node.js sidecar.

- Glass and classic bubble styles, Telegram partial quotes in an accent frame, admin role badges, and Forum topic pills.
- Visual cards for polls, voice waveforms, video notes, documents, audio tracks, albums, and custom emoji plus Twemoji.
- Group sticker pack management (/qs, /qd, /qpos, /qpack) matching QuotLy behavior, including 1-click import of existing static packs.
- Usage leaderboard (/qtop) ranked strictly by actual sends in the chat over 7 days, 30 days, or all time.

### Stats and karma

The bot indexes group messages in PostgreSQL 19 so /stat, /me, and /top answer in milliseconds. Forwards and private chats stay out of word counts, and edits replace previous word counts cleanly.

- Reputation works through +, -, custom admin triggers, native Telegram reactions, and explicit scores from -10/10 to 10/10.
- Multi-point votes spend the same amount from the giver's balance and multiply the personal cooldown, preventing score inflation.
- Toxic crown game (/toxic) with configurable backfire, passive contagion on reputation drops, and knockoff odds.
- Anti-profanity streak challenge (/nofuck_challenge) with Russian morphology and obfuscation rules, hardcore mode, and 48-hour admin /nofuck_pardon.

### Privacy and control

Group chats hold real conversations, so data handling is explicit. Phone numbers from shared contacts and exact GPS coordinates from locations are never stored in the archive.

- Any member can wipe their own stored message texts in a chat with /forget_me while keeping aggregate counters intact.
- Admins can switch a group to stats-only mode, wipe archived texts on demand, or auto-redact on bot removal via /privacy.
- Per-chat, per-command, and per-user cooldowns (/cooldown) stop media and command floods without silencing other chats.
- All outbound sends pass through bounded per-chat queues with priority isolation so one busy group cannot stall another.

## Core commands

Commands work in groups (and /me, /top, /q work in private chats too). Admin controls are separated under /service.

| Command | What it does |
| --- | --- |
| `/stat, /me, /top` | Group activity overview, personal contribution, and top 20 group words. |
| `+ / - / 5/10` | Reply to a message (or react with a configured emoji) to adjust reputation; /rating shows the table. |
| `/q [N|-N|t|nr|p|i|s]` | Render a quote sticker, PNG, backdrop image, or 9:16 Stories card; /qs and /qpack manage group sticker packs. |
| `/pidor, /human, /reg` | Run daily chat awards with suspense, winner ping, and a 512x512 WebP badge sticker; /pidor_stats and /human_stats show history. |
| `/toxic, /nofuck_challenge` | Pass the Toxic crown or track personal and group profanity-free streaks (admins can pardon false hits with /nofuck_pardon). |
| `/anek, /ia, /gif, /sfi` | Fetch Russian jokes by category or search, optional OpenAI-compatible AI jokes, and per-chat rated GIF and sticker pools. |
| `/privacy, /forget_me` | Control message text archiving, enable wipe-on-leave, or erase your own archived texts in the current chat. |
| `/cooldown, /day_settings` | Admin controls for per-chat rate limits, daily game timezone, pool mode, and sticker toggle. |

## Self-hosting and boundaries

Run the public bot in two clicks, or deploy your own copy on any Linux VPS with Docker Compose and PostgreSQL 18 or 19.

```sh
git clone https://github.com/websanya/slovobot-pro.git
cd slovobot-pro
cp .env.example .env
# Fill in POSTGRES_PASSWORD and TELOXIDE_TOKEN in .env
docker compose up -d --build
```

### What it needs to run

- PostgreSQL 18 or newer (the default stack pins PostgreSQL 19 Alpine).
- Group Privacy disabled in BotFather (or admin rights in the group) so Telegram delivers regular messages for /stat and multi-message /q N.
- Optional OpenAI-compatible API key only if you want /ia enabled; everything else works without external AI keys.
- Multi-arch signed GHCR images (amd64 and arm64) with Trivy gates, CycloneDX SBOM, and SLSA build provenance.

### Honest limits and non-goals

- No web admin dashboard or multi-tenant SaaS billing. Configuration lives in config.toml, environment variables, and Telegram admin commands.
- No cross-chat user tracking. Daily pools, profanity streaks, media pools, and privacy rules stay strictly scoped to each chat.
- Media files are not bulk-mirrored to disk; the archive keeps Telegram file IDs and metadata while quote rendering fetches assets on demand.
- Built and copy-tuned primarily for Russian-speaking Telegram groups (UI messages and profanity morphology are in Russian).

## Open source and supporting the author

Found a bug, a false positive in the profanity rules, or an idea for a new command? Open an issue or send a pull request in the repository. Stars also help other chat admins discover the project.

I am Alexander Goncharov (websanya). I write and maintain Slovobot in my own time, and every feature stays free under MIT.

Boosty and Patreon pages for voluntary support (helping cover server bills and evening coding time, with zero feature paywalls) are being set up and will appear here and in GitHub Sponsors once live.

## Frequently asked questions

### Why does the bot ask for administrator rights in a group?

Telegram restricts regular bots from receiving ordinary group messages unless Group Privacy is disabled or the bot is an admin. Admin status is also required for native message reaction updates and auto-deleting short cooldown notices.

### Can a chat member delete their stored messages?

Yes. Running /forget_me inside a group immediately redacts all archived message texts for that member in that chat while keeping aggregate message counters intact. Admins can also switch the entire group to stats-only mode via /privacy.

### Is Slovobot really free, or are some commands paid?

Every command is free, and the entire codebase is open source under the MIT license. Future Boosty or Patreon support tiers will never lock bot features behind a subscription.

### How do the daily /pidor and /human games avoid spam and spoilers?

Each game rolls at most once per local calendar day in the chat's configured timezone. Repeat calls on the same day reply quietly without pinging the winner, stats hide unrevealed rolls mid-suspense, and an explicit /unreg opt-out is never overwritten.

### Can I self-host Slovobot on my own server?

Yes. Clone the repository, set POSTGRES_PASSWORD and TELOXIDE_TOKEN in .env, and run docker compose up -d. Prebuilt amd64 and arm64 images are also published on GHCR for every SemVer tag.
