# Slovobot

You chat, I count.

One open-source Telegram bot replaces five separate chat bots. It groups everything into six clear modules, cleans up its own noisy replies automatically, and stays free under MIT.

Heads up: the hosted bot's in-chat replies, jokes, and profanity rules are written in Russian. Quote stickers, counters, and self-hosted forks work in any group.

- [Add to Telegram group](https://t.me/slovobot_pro_bot?startgroup=landing&admin=delete_messages)
- [Source code on GitHub](https://github.com/websanya/slovobot-pro)
- [Read the privacy policy](https://websanya.github.io/slovobot-pro/privacy-policy/)

## Up and running in 30 seconds

1. **Add to your group.** Use the button above. Telegram prompts you for admin rights right away so the bot can count messages and clean up noisy notices.
2. **Try one command.** Reply `/q` to any funny message for an instant sticker, reply `+` to rate someone, or check `/stat`.
3. **Explore on demand.** The `/` menu stays short (7 commands). Tap `/commands` whenever you want to browse a module, or `/about` to replay the overview.

## Six modules plus built-in privacy

Commands stay out of your way until you need them. Pick a module below to see what it does, or expand the full command list at the bottom.

### Stats (`#stats`)

Slovobot indexes group messages in PostgreSQL 19 so chat summaries load fast. Forwards and DMs stay out of group word counts. Edits update counts cleanly without duplicates.

Try it · Send `/stat` for the group summary, `/me` for your own contribution, or `/top` for the 20 most frequent chat words.

- Tracks total messages, photos, stickers, GIFs, videos, voice notes, and files per group.
- In a DM with the bot, `/me` aggregates your stats across shared groups.
- Word counts skip commands, links, and short filler words so `/top` stays readable.

### Reputation (`#reputation`)

Reputation rewards helpful replies without turning into score inflation. Admins can add custom words or emojis via `/rating_commands`, and emoji triggers also work as native Telegram reactions.

Try it · Reply to any message with `+`, `-`, or a score like `5/10`, then check `/rating`.

- Single `+` and `-` votes are free. Multi-point votes (`2/10` to `10/10`) spend the same points from the giver and multiply their cooldown.
- A member's balance never drops below zero.
- Admins can silence reputation reply notices with `/rating_switch` while keeping scores counted.
- Admins manage custom words and emoji reactions with `/rating_commands` and toggle notices with `/rating_switch`.

### Quotes & Stickers (`#quotes`)

Quote stickers render directly on CPU with tiny-skia and cosmic-text. There's no Chrome or Node.js sidecar, so memory stays low and rendering stays fast.

Try it · Reply `/q` to any message (or `/q 3` to chain three messages) to get a crisp WebP sticker.

- Supports glass and classic bubbles, Telegram partial quotes in an accent frame, admin badges, and Forum topic pills.
- Renders polls, voice waveforms, video notes, documents, audio tracks, albums, custom emoji, and Twemoji.
- Switch output with `/q p` (transparent PNG), `/q i` (backdrop image), `/q s` (9:16 Stories), `/q t` (text only), or `/q nr` (no reply header).
- Check the chat's most-sent stickers with `/qtop` over 7 days, 30 days, or all time. No voting required.
- Admins customize style and backdrop in `/qsettings` and manage group sticker packs with `/qs`, `/qd`, `/qpos`, and `/qpack` (including 1-click import of static packs).

### Daily Games (`#daily`)

Two independent daily rolls share one chat pool and respect the group's own IANA timezone. Anyone can opt out permanently with `/unreg`.

Try it · Join the chat pool once with `/reg`, then roll `/pidor` or `/human` once a day.

- The first draw plays three suspense lines and pings the winner. Repeat calls on the same day answer quietly without a ping.
- Generates a 512x512 die-cut WebP badge sticker on the fly with the winner's avatar, win count, and streak banner.
- Tracks doubles, hat-tricks, and longer streaks. Win both titles on the same day and the bot awards a dedicated Combo sticker.
- Browse group history and records in `/pidor_stats` and `/human_stats` by month, year, or all time.
- Admins configure timezone, active-writer vs opt-in pool mode, stickers, and enabled games in `/day_settings`.

### Challenges (`#challenges`)

Two lightweight social games add friendly pressure without spamming the chat. Every streak and crown stays strictly scoped to that group.

Try it · Check who holds the crown with `/toxic`, or start a profanity-free streak with `/nofuck_challenge`.

- Reply with the Toxic trigger to pass the crown. Backfire, contagion on downvoting the current Toxic, and crown-drop odds are configurable.
- The profanity-free challenge checks both new messages and edits against Russian morphology, transliteration, masks, and split words.
- Hardcore mode catches edits to older messages too, and admins can undo a false reset within 48 hours via `/nofuck_pardon`.
- Admins toggle hardcore checking with `/nofuck_hardcore` and pardon false hits with `/nofuck_pardon`.

### Jokes & Memes (`#fun`)

When chat slows down, grab a fresh joke from anekdot.ru, an optional AI joke, or a community-rated GIF or sticker from your own group.

Try it · Fetch a Russian joke with `/anek` (or `/anek best`), or pull a rated chat GIF with `/gif`.

- `/anek` supports `fresh`, `best`, `old`, `month`, `year`, specific years like `2004`, and keyword search.
- `/ia` generates a joke on your topic when an OpenAI-compatible API key is configured. Everything else works with zero external AI keys.
- `/gif` and `/gfi` share a server-wide GIF pool by default (`GIF_POOL_SCOPE=global`), while `/sfi` and `/sif` keep sticker pools isolated per chat.
- Admins can turn group GIF commands off or back on at any time with `/gif_off`.

### Bot & Privacy (`#core`)

Built-in controls keep chats clean and data handling explicit. Phone numbers from contacts and exact GPS coordinates from shared locations are never written to the database.

Try it · Open `/commands` for the interactive module hub, `/about` for the welcome card, or `/privacy` to inspect data rules.

- Any member can wipe all of their archived message texts in a chat with `/forget_me` while keeping aggregate counters intact.
- Admins can switch a chat to stats-only mode, wipe archived texts, or enable auto-redaction when the bot leaves via `/privacy`.
- Reputation notices and hints expire after 45 seconds by default. Interactive menus stay open for at least two minutes after the last click. Admins can change or disable chat cleanup with `/cleanup`.
- Per-chat, per-command, and per-user rate limits live in `/cooldown`, and release notes are available via `/changelog`.
- Admins open all control panels from `/service`, configure `/cooldown`, `/cleanup`, `/privacy`, and toggle release announcements with `/changelog_post`.

## Complete command reference grouped by module

| Command | Module | Who | What it does |
| --- | --- | --- | --- |
| `/stat` | Stats | Everyone | Group activity summary (messages, media counts, active authors). |
| `/me` | Stats | Everyone | Your personal stats in this group, or across shared groups in DM. |
| `/top` | Stats | Everyone | Top 20 frequent words in the group (or your lexicon in DM). |
| `/rating` | Reputation | Everyone | Group reputation leaderboard. |
| `/rating_commands` | Reputation | Everyone | View or configure custom reputation words and emoji reactions. |
| `/rating_switch` | Reputation | Admin | Toggle reputation reply notifications in the chat. |
| `/q` | Quotes & Stickers | Everyone | Render a quote WebP sticker, PNG (`/q p`), backdrop photo (`/q i`), or 9:16 Story (`/q s`). |
| `/qs` | Quotes & Stickers | Admin | Save a sticker, photo, or quote into the group sticker pack. |
| `/qd` | Quotes & Stickers | Admin | Remove a sticker from the group sticker pack. |
| `/qpack` | Quotes & Stickers | Admin | List, create, rename, switch, link, or import group sticker packs. |
| `/qpos` | Quotes & Stickers | Admin | Move a sticker to a specific position inside the pack. |
| `/qtop` | Quotes & Stickers | Everyone | Most-sent stickers and packs in the chat over 7 days, 30 days, or all time. |
| `/qsettings` | Quotes & Stickers | Admin | Configure quote bubble style, backdrop, partial quote, reply, and media options. |
| `/pidor` | Daily Games | Everyone | Run the daily Pidor of the Day roll (once per chat calendar day). |
| `/human` | Daily Games | Everyone | Run the daily Human of the Day roll (once per chat calendar day). |
| `/reg` | Daily Games | Everyone | Join the chat's daily games participant pool. |
| `/unreg` | Daily Games | Everyone | Opt out permanently from the chat's daily games pool. |
| `/pidor_stats` | Daily Games | Everyone | Leaderboard and records for `/pidor` (month, year, all time). |
| `/human_stats` | Daily Games | Everyone | Leaderboard and records for `/human` (month, year, all time). |
| `/day_settings` | Daily Games | Everyone | View or configure daily games timezone, pool mode, and stickers. |
| `/toxic` | Challenges | Everyone | Show who holds the Toxic crown in the chat. |
| `/nofuck_challenge` | Challenges | Everyone | Start or check your profanity-free streak and group records. |
| `/nofuck_hardcore` | Challenges | Admin | Toggle hardcore checking for edits of older messages. |
| `/nofuck_pardon` | Challenges | Admin | Undo a false profanity reset within 48 hours. |
| `/anek` | Jokes & Memes | Everyone | Fetch a Russian joke from anekdot.ru by category, year, or search. |
| `/ia` | Jokes & Memes | Everyone | Generate a joke with an optional OpenAI-compatible API. |
| `/gif` | Jokes & Memes | Everyone | Send an approved GIF from the shared server GIF pool. |
| `/gfi` | Jokes & Memes | Everyone | Send an unrated GIF from the shared server pool for `+`/`-` voting. |
| `/gif_off` | Jokes & Memes | Admin | Disable or re-enable GIF commands in the group. |
| `/sfi` | Jokes & Memes | Everyone | Send an unrated sticker from the chat pool. |
| `/sif` | Jokes & Memes | Everyone | Send a frequently used sticker from the chat pool. |
| `/start` | Bot & Privacy | Everyone | Show the welcome card in a group or quick guide in DM. |
| `/help` | Bot & Privacy | Everyone | Open the interactive module menu (alias for `/commands`). |
| `/commands` | Bot & Privacy | Everyone | Open the interactive module hub or jump directly to a module (`/commands quotes`). |
| `/service` | Bot & Privacy | Admin | Open the compact admin control hub. |
| `/changelog` | Bot & Privacy | Everyone | Show recent release notes inside Telegram. |
| `/changelog_post` | Bot & Privacy | Admin | Enable or disable automatic release posts in the chat. |
| `/changelog_status` | Bot & Privacy | Everyone | Check whether release announcements are enabled for this chat. |
| `/cooldown` | Bot & Privacy | Everyone | Inspect or configure per-chat, per-command, and per-user rate limits. |
| `/privacy` | Bot & Privacy | Everyone | Inspect or change text archiving, stats-only mode, and wipe-on-leave. |
| `/forget_me` | Bot & Privacy | Everyone | Immediately erase all of your archived message texts in the current chat. |
| `/about` | Bot & Privacy | Everyone | Replay the current release overview card with module buttons. |
| `/cleanup` | Bot & Privacy | Everyone | Inspect or configure the auto-delete timer for noisy bot replies. |

## Self-hosting and technical stack

You don't have to rely on the public instance. Run your own copy on any Linux VPS with Docker Compose and PostgreSQL 18 or 19.

- **Single Rust binary.** Static musl binary in a ~40 MB distroless Debian 13 image. Runs as non-root UID 10001 with a read-only root filesystem.
- **PostgreSQL 19 core.** Atomic advisory-locked daily draws, idempotent ingest, durable restart-safe cleanup queue, and streaming `pg_dump` backups.
- **Observable in production.** Structured JSON logs without secrets, Prometheus `/metrics`, `/livez` and `/readyz` probes, and optional OTLP/HTTP traces.
- **Verified supply chain.** Multi-arch amd64 and arm64 GHCR images gated by Trivy, CycloneDX SBOM artifacts, and SLSA build provenance attestations.

```sh
git clone https://github.com/websanya/slovobot-pro.git
cd slovobot-pro
cp .env.example .env
# Set POSTGRES_PASSWORD and TELOXIDE_TOKEN in .env
docker compose up -d --build
```

### Requirements

- PostgreSQL 18 or newer (the default Compose stack pins PostgreSQL 19 Alpine).
- Group Privacy disabled in BotFather (or admin rights in the group) so Telegram delivers ordinary messages for `/stat` and `/q N`.
- Optional OpenAI-compatible API key only if you want `/ia`. Every other module works offline from external AI providers.

### Honest boundaries

- No web dashboard or paid tiers. Configuration lives in `config.toml`, env vars, and Telegram admin commands.
- No cross-chat user tracking. Daily pools, profanity streaks, sticker pools, auto-cleanup timers, and privacy settings stay scoped per chat (GIFs share a server-wide pool unless `GIF_POOL_SCOPE=chat`).
- Media files aren't bulk-copied to disk. The archive keeps Telegram file IDs and fetches assets on demand for quotes.

## Open source and contributing

### Contribute on GitHub

Spotted a bug, a false positive in the profanity rules, or have an idea for a new command? Open an issue or send a pull request. Stars also help other group admins find the bot.

### Maintained by websanya

I'm Alexander Goncharov (websanya). I build and maintain Slovobot in my own time under the MIT license.

Every module stays free and open. Check the changelog on GitHub or open `/changelog` inside Telegram to follow releases.

## Frequently asked questions

### Why does the bot ask for admin rights when added?

Telegram hides ordinary group messages from regular bots unless Group Privacy is off or the bot is an admin. Admin status also enables reaction tracking and automatic cleanup of noisy bot replies.

### Does the bot spam the chat with reputation and menu messages?

Reputation notices and hints expire after 45 seconds by default. When cleanup is on, interactive menus expire after at least two minutes of inactivity. Cooldown notices have their own expiry, which can still apply when chat cleanup is off.

### Can a member erase their own archived messages?

Yes. Running `/forget_me` inside a group immediately wipes that member's archived message texts in that chat while keeping overall counters intact. Admins can also enable stats-only mode in `/privacy`.

### How do `/pidor` and `/human` avoid spam and spoilers?

Each game rolls at most once per calendar day in the group's timezone. Repeat calls on the same day reply quietly without pinging, stats hide unrevealed rolls, and `/unreg` opt-outs stick.

### Can I run Slovobot on my own server?

Yes. Clone the repo, set `POSTGRES_PASSWORD` and `TELOXIDE_TOKEN` in `.env`, and run `docker compose up -d`. Multi-arch GHCR images are published on every tagged release.
