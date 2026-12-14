#!/usr/bin/env python3
"""Deterministic static site generator and parity checker for Slovobot (EN + RU)."""

from __future__ import annotations

import argparse
import html
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE_DIR = ROOT / "site"
CHANGELOG_PATH = ROOT / "CHANGELOG.md"

VERSION = "1.4.1"
RELEASE_DATE = "2026-12-14"
FIRST_PUBLISHED = "2026-12-06"

REPO_URL = "https://github.com/websanya/slovobot-pro"
BOT_ADD_URL = "https://t.me/slovobot_pro_bot?startgroup=true"
BOT_LINK_URL = "https://t.me/slovobot_pro_bot"
BASE_URL = "https://websanya.github.io/slovobot-pro/"
RU_URL = "https://websanya.github.io/slovobot-pro/ru/"
HUB_URL = "https://websanya.github.io/"
AUTHOR_SITE = "https://websanya.ru/"
AUTHOR_PERSON_ID = "https://websanya.ru/#/schema/person/d2396e7429f1981ab0b746873ae3a117"
SIBLING_EN_URL = "https://websanya.github.io/muos-observer/"
SIBLING_RU_URL = "https://websanya.github.io/muos-observer/ru/"

CSP_CONTENT = (
    "default-src 'self'; "
    "script-src 'self'; "
    "style-src 'self'; "
    "font-src 'self'; "
    "img-src 'self' data:; "
    "object-src 'none'; "
    "base-uri 'self'; "
    "form-action 'none';"
)

COMPOSE_SNIPPETS = {
    "en": """git clone https://github.com/websanya/slovobot-pro.git
cd slovobot-pro
cp .env.example .env
# Fill in POSTGRES_PASSWORD and TELOXIDE_TOKEN in .env
docker compose up -d --build""",
    "ru": """git clone https://github.com/websanya/slovobot-pro.git
cd slovobot-pro
cp .env.example .env
# Укажите POSTGRES_PASSWORD и TELOXIDE_TOKEN в .env
docker compose up -d --build""",
}

CONTENT = {
    "en": {
        "lang": "en",
        "locale": "en_US",
        "locale_alt": "ru_RU",
        "asset_base": "",
        "canonical": BASE_URL,
        "alt_en": BASE_URL,
        "alt_ru": RU_URL,
        "md_href": "index.md",
        "og_image": f"{BASE_URL}og-image.png",
        "og_alt": "Slovobot open-source Telegram group bot on Rust and PostgreSQL 19 with sample daily award stickers",
        "title": "Slovobot - Open-Source Telegram Group Bot in Rust",
        "description": "Free MIT-licensed Telegram group bot in Rust on PostgreSQL 19. Message analytics, reputation votes, native quote stickers, and daily chat awards.",
        "brand": "Slovobot",
        "skip": "Skip to main content",
        "nav": [
            ("#features", "Features"),
            ("#commands", "Commands"),
            ("#self-host", "Self-host"),
            ("#support", "Open source"),
            ("#faq", "FAQ"),
        ],
        "theme_label": "Toggle color scheme",
        "eyebrow": f"MIT · Rust · PostgreSQL 19 · v{VERSION}",
        "h1": "Slovobot",
        "slogan": "You chat, I count.",
        "lead": (
            "An open-source Telegram bot for group chats written in Rust. "
            "It counts chat activity and top words, tracks plus and minus reputation, "
            "renders quote stickers natively without headless browsers, and runs daily group awards."
        ),
        "cta_add": "Add to Telegram group",
        "cta_code": "Source code on GitHub",
        "sub_cta_prefix": "Every feature is free under the MIT license. Want to back development or run your own copy?",
        "sub_cta_link": "See open-source and support options",
        "stickers": [
            {
                "src": "assets/img/sticker-pidor.webp",
                "alt": "Sample die-cut WebP sticker for the daily Pidor of the Day chat roll with winner avatar and streak badge",
                "caption": "/pidor daily roll sticker",
                "wide": True,
            },
            {
                "src": "assets/img/sticker-human.webp",
                "alt": "Sample die-cut WebP sticker for the daily Human of the Day chat roll with zip-tied golden halo",
                "caption": "/human daily award",
                "wide": False,
            },
            {
                "src": "assets/img/sticker-combo.webp",
                "alt": "Sample die-cut WebP sticker awarded when the same chat member wins both daily games on the same date",
                "caption": "Same-day double title combo",
                "wide": False,
            },
        ],
        "features_h2": "What the bot does inside a group",
        "features_intro": (
            "One container replaces three or four separate bots. "
            "Everything runs in a single static Rust binary (~40 MB distroless image) backed by PostgreSQL 19."
        ),
        "tabs": [
            {
                "id": "daily",
                "label": "Daily games",
                "heading": "Two daily rolls, one shared pool, custom WebP stickers",
                "body": (
                    "Members join once with /reg and can opt out permanently with /unreg "
                    "(admins can also switch the pool to recent active writers via /day_settings). "
                    "Both games roll independently once per chat day in the group's own IANA timezone."
                ),
                "items": [
                    "Three suspense lines followed by a real Telegram ping on the initial draw (repeat calls remind quietly without pinging).",
                    "On-the-fly 512x512 transparent WebP badge sticker composited with the winner's avatar, display name, win count, and streak badge.",
                    "Consecutive streak tracking (double, hat-trick, 4+ runs) and a dedicated combo badge when one person takes both titles on the same day.",
                    "Inline stats panels (/pidor_stats, /human_stats) switching between month, year, all time, and group records.",
                ],
            },
            {
                "id": "quotes",
                "label": "Quote stickers",
                "heading": "Native Rust quote renderer and group sticker packs",
                "body": (
                    "Reply with /q to turn one message or a range (/q 3, /q -3) into a WebP sticker, transparent PNG, backdrop photo, or 9:16 Stories card. "
                    "Rendering uses tiny-skia and cosmic-text directly on CPU with no Chrome or Node.js sidecar."
                ),
                "items": [
                    "Glass and classic bubble styles, Telegram partial quotes in an accent frame, admin role badges, and Forum topic pills.",
                    "Visual cards for polls, voice waveforms, video notes, documents, audio tracks, albums, and custom emoji plus Twemoji.",
                    "Group sticker pack management (/qs, /qd, /qpos, /qpack) matching QuotLy behavior, including 1-click import of existing static packs.",
                    "Usage leaderboard (/qtop) ranked strictly by actual sends in the chat over 7 days, 30 days, or all time.",
                ],
            },
            {
                "id": "stats",
                "label": "Stats and karma",
                "heading": "Activity stats, weighted reputation, Toxic, and profanity streaks",
                "body": (
                    "The bot indexes group messages in PostgreSQL 19 so /stat, /me, and /top answer in milliseconds. "
                    "Forwards and private chats stay out of word counts, and edits replace previous word counts cleanly."
                ),
                "items": [
                    "Reputation works through +, -, custom admin triggers, native Telegram reactions, and explicit scores from -10/10 to 10/10.",
                    "Multi-point votes spend the same amount from the giver's balance and multiply the personal cooldown, preventing score inflation.",
                    "Toxic crown game (/toxic) with configurable backfire, passive contagion on reputation drops, and knockoff odds.",
                    "Anti-profanity streak challenge (/nofuck_challenge) with Russian morphology and obfuscation rules, hardcore mode, and 48-hour admin /nofuck_pardon.",
                ],
            },
            {
                "id": "privacy",
                "label": "Privacy and control",
                "heading": "Per-chat privacy controls and predictable resource limits",
                "body": (
                    "Group chats hold real conversations, so data handling is explicit. "
                    "Phone numbers from shared contacts and exact GPS coordinates from locations are never stored in the archive."
                ),
                "items": [
                    "Any member can wipe their own stored message texts in a chat with /forget_me while keeping aggregate counters intact.",
                    "Admins can switch a group to stats-only mode, wipe archived texts on demand, or auto-redact on bot removal via /privacy.",
                    "Per-chat, per-command, and per-user cooldowns (/cooldown) stop media and command floods without silencing other chats.",
                    "All outbound sends pass through bounded per-chat queues with priority isolation so one busy group cannot stall another.",
                ],
            },
        ],
        "why_h2": "Why one Rust binary instead of five bots",
        "why_cards": [
            (
                "No paid tiers",
                "Every command, sticker pack tool, and daily game is free under the MIT license. Nothing sits behind a paywall.",
            ),
            (
                "Small runtime footprint",
                "Static musl binary in a ~40 MB distroless Debian 13 container running as non-root UID 10001 with a read-only root filesystem.",
            ),
            (
                "Built for PostgreSQL 19",
                "Atomic advisory-locked rolls, idempotent message ingest, chunked backfills, and streaming encrypted backups via pg_dump and age.",
            ),
            (
                "Observable in production",
                "JSON logs without secrets, Prometheus /metrics plus /livez and /readyz health probes, and optional OTLP/HTTP trace export.",
            ),
        ],
        "commands_h2": "Core commands",
        "commands_intro": "Commands work in groups (and /me, /top, /q work in private chats too). Admin controls are separated under /service.",
        "col_cmd": "Command",
        "col_desc": "What it does",
        "commands": [
            ("/stat, /me, /top", "Group activity overview, personal contribution, and top 20 group words."),
            ("+ / - / 5/10", "Reply to a message (or react with a configured emoji) to adjust reputation; /rating shows the table."),
            ("/q [N|-N|t|nr|p|i|s]", "Render a quote sticker, PNG, backdrop image, or 9:16 Stories card; /qs and /qpack manage group sticker packs."),
            ("/pidor, /human, /reg", "Run daily chat awards with suspense, winner ping, and a 512x512 WebP badge sticker; /pidor_stats and /human_stats show history."),
            ("/toxic, /nofuck_challenge", "Pass the Toxic crown or track personal and group profanity-free streaks (admins can pardon false hits with /nofuck_pardon)."),
            ("/anek, /ia, /gif, /sfi", "Fetch Russian jokes by category or search, optional OpenAI-compatible AI jokes, and per-chat rated GIF and sticker pools."),
            ("/privacy, /forget_me", "Control message text archiving, enable wipe-on-leave, or erase your own archived texts in the current chat."),
            ("/cooldown, /day_settings", "Admin controls for per-chat rate limits, daily game timezone, pool mode, and sticker toggle."),
        ],
        "selfhost_h2": "Self-hosting and boundaries",
        "selfhost_intro": "Run the public bot in two clicks, or deploy your own copy on any Linux VPS with Docker Compose and PostgreSQL 18 or 19.",
        "copy_btn": "Copy",
        "copied_btn": "Copied",
        "code_label": "Docker Compose quick start",
        "specs_h3": "What it needs to run",
        "specs_items": [
            "PostgreSQL 18 or newer (the default stack pins PostgreSQL 19 Alpine).",
            "Group Privacy disabled in BotFather (or admin rights in the group) so Telegram delivers regular messages for /stat and multi-message /q N.",
            "Optional OpenAI-compatible API key only if you want /ia enabled; everything else works without external AI keys.",
            "Multi-arch signed GHCR images (amd64 and arm64) with Trivy gates, CycloneDX SBOM, and SLSA build provenance.",
        ],
        "nongoals_h3": "Honest limits and non-goals",
        "nongoals_items": [
            "No web admin dashboard or multi-tenant SaaS billing. Configuration lives in config.toml, environment variables, and Telegram admin commands.",
            "No cross-chat user tracking. Daily pools, profanity streaks, media pools, and privacy rules stay strictly scoped to each chat.",
            "Media files are not bulk-mirrored to disk; the archive keeps Telegram file IDs and metadata while quote rendering fetches assets on demand.",
            "Built and copy-tuned primarily for Russian-speaking Telegram groups (UI messages and profanity morphology are in Russian).",
        ],
        "support_h2": "Open source and supporting the author",
        "support_col1_h3": "Contribute on GitHub",
        "support_col1_p1": (
            "Found a bug, a false positive in the profanity rules, or an idea for a new command? "
            "Open an issue or send a pull request in the repository. Stars also help other chat admins discover the project."
        ),
        "support_col1_cta": "Open repository",
        "support_col2_h3": "Support development",
        "support_col2_p1": (
            "I am Alexander Goncharov (websanya). I write and maintain Slovobot in my own time, and every feature stays free under MIT."
        ),
        "support_col2_p2": (
            "Boosty and Patreon pages for voluntary support (helping cover server bills and evening coding time, with zero feature paywalls) "
            "are being set up and will appear here and in GitHub Sponsors once live."
        ),
        "faq_h2": "Frequently asked questions",
        "faq": [
            (
                "Why does the bot ask for administrator rights in a group?",
                "Telegram restricts regular bots from receiving ordinary group messages unless Group Privacy is disabled or the bot is an admin. Admin status is also required for native message reaction updates and auto-deleting short cooldown notices.",
            ),
            (
                "Can a chat member delete their stored messages?",
                "Yes. Running /forget_me inside a group immediately redacts all archived message texts for that member in that chat while keeping aggregate message counters intact. Admins can also switch the entire group to stats-only mode via /privacy.",
            ),
            (
                "Is Slovobot really free, or are some commands paid?",
                "Every command is free, and the entire codebase is open source under the MIT license. Future Boosty or Patreon support tiers will never lock bot features behind a subscription.",
            ),
            (
                "How do the daily /pidor and /human games avoid spam and spoilers?",
                "Each game rolls at most once per local calendar day in the chat's configured timezone. Repeat calls on the same day reply quietly without pinging the winner, stats hide unrevealed rolls mid-suspense, and an explicit /unreg opt-out is never overwritten.",
            ),
            (
                "Can I self-host Slovobot on my own server?",
                "Yes. Clone the repository, set POSTGRES_PASSWORD and TELOXIDE_TOKEN in .env, and run docker compose up -d. Prebuilt amd64 and arm64 images are also published on GHCR for every SemVer tag.",
            ),
        ],
        "lightbox_close": "Close",
        "footer_note": f"MIT License · Made by Alexander Goncharov (websanya) · v{VERSION}",
        "footer_links": [
            (REPO_URL, "GitHub"),
            (f"{REPO_URL}/releases", "Releases"),
            (HUB_URL, "OSS Hub"),
            (AUTHOR_SITE, "websanya.ru"),
            ("llms.txt", "llms.txt"),
            ("index.md", "Markdown"),
        ],
    },
    "ru": {
        "lang": "ru",
        "locale": "ru_RU",
        "locale_alt": "en_US",
        "asset_base": "../",
        "canonical": RU_URL,
        "alt_en": BASE_URL,
        "alt_ru": RU_URL,
        "md_href": "index.md",
        "og_image": f"{BASE_URL}og-image-ru.png",
        "og_alt": "Словобот, открытый Telegram-бот для групповых чатов на Rust и PostgreSQL 19 с примерами стикеров игр дня",
        "title": "Словобот - открытый Telegram-бот для групп на Rust",
        "description": "Бесплатный Telegram-бот для групповых чатов на Rust и PostgreSQL 19. Статистика, репутация, цитаты-стикеры, игры дня и настройки приватности.",
        "brand": "Словобот",
        "skip": "Перейти к основному содержанию",
        "nav": [
            ("#features", "Возможности"),
            ("#commands", "Команды"),
            ("#self-host", "Свой сервер"),
            ("#support", "Открытый код"),
            ("#faq", "Вопросы"),
        ],
        "theme_label": "Переключить тему оформления",
        "eyebrow": f"MIT · Rust · PostgreSQL 19 · v{VERSION}",
        "h1": "Словобот",
        "slogan": "Вы болтаете, я считаю.",
        "lead": (
            "Открытый Telegram-бот для групповых чатов на Rust. "
            "Собирает статистику и частые слова, ведет репутацию по плюсам и минусам, "
            "делает стикеры из цитат прямо на CPU и раз в сутки выбирает героев дня."
        ),
        "cta_add": "Добавить в чат",
        "cta_code": "Исходный код на GitHub",
        "sub_cta_prefix": "Все функции бесплатны под лицензией MIT. Можно добавить готового бота или поднять своего.",
        "sub_cta_link": "Как помочь проекту",
        "stickers": [
            {
                "src": "../assets/img/sticker-pidor.webp",
                "alt": "Пример вырубного WebP-стикера для ежедневного розыгрыша «Пидор дня» с аватаркой победителя и плашкой серии",
                "caption": "Стикер для /pidor",
                "wide": True,
            },
            {
                "src": "../assets/img/sticker-human.webp",
                "alt": "Пример вырубного WebP-стикера для ежедневной награды «Человек дня» с золотым нимбом на стяжках",
                "caption": "Награда /human",
                "wide": False,
            },
            {
                "src": "../assets/img/sticker-combo.webp",
                "alt": "Пример вырубного WebP-стикера «Комбо дня», когда один участник берет оба титула за сутки",
                "caption": "Комбо дня (оба титула)",
                "wide": False,
            },
        ],
        "features_h2": "Что бот делает в чате",
        "features_intro": (
            "Один контейнер заменяет сразу несколько разрозненных ботов. "
            "Все крутится в одном статическом бинарнике на Rust (образ около 40 МБ) поверх PostgreSQL 19."
        ),
        "tabs": [
            {
                "id": "daily",
                "label": "Игры дня",
                "heading": "Две ежедневные игры, общий пул и вырубные стикеры с аватаркой",
                "body": (
                    "Участники вступают один раз через /reg и в любой момент выходят через /unreg "
                    "(администратор может переключить пул на активных авторов через /day_settings). "
                    "Обе игры разыгрываются независимо раз в сутки по часовому поясу чата."
                ),
                "items": [
                    "При первом розыгрыше бот шлет три сообщения саспенса и по-настоящему пингует победителя, а повторный вызов в тот же день напоминает тихо, без пинга.",
                    "На лету собирает прозрачный WebP-стикер 512x512 с аватаркой победителя, именем, числом побед и плашкой серии.",
                    "Считает дубли, хет-трики и длинные серии подряд, а если оба титула достались одному участнику, выдает отдельный стикер «Комбо дня».",
                    "Команды /pidor_stats и /human_stats показывают сводку и переключаются кнопками за месяц, год, все время и рекорды.",
                ],
            },
            {
                "id": "quotes",
                "label": "Цитаты и стикерпаки",
                "heading": "Нативный рендер цитат на Rust и стикерпаки группы",
                "body": (
                    "Ответьте командой /q на любое сообщение (или соберите цепочку через /q 3 и /q -3), чтобы получить WebP-стикер, прозрачный PNG, картинку с цветным фоном или карточку 9:16 для Stories. "
                    "Рендер идет через tiny-skia и cosmic-text без браузера и Node.js."
                ),
                "items": [
                    "Поддерживает стили glass и classic, выделяет частичные цитаты Telegram в акцентной рамке, показывает роли админов и плашки тем форумов.",
                    "Рисует опросы, голосовые с волной, видеокружки, документы, аудио, альбомы, кастомные эмодзи и Twemoji.",
                    "Админы собирают и редактируют паки чата через /qs, /qd, /qpos и /qpack как в QuotLy, а готовый статический пак можно импортировать в один клик.",
                    "Команда /qtop строит топ стикеров и паков только по реальным отправкам за 7 дней, 30 дней или все время, без голосований.",
                ],
            },
            {
                "id": "stats",
                "label": "Статистика и карма",
                "heading": "Активность, репутация, «Токсик» и серия «Без мата»",
                "body": (
                    "Бот индексирует сообщения группы в PostgreSQL 19, поэтому /stat, /me и /top отвечают без задержек. "
                    "Пересылки и личка не портят частые слова, а правки сообщений пересчитывают статистику без дублей."
                ),
                "items": [
                    "Репутация работает через «+», «-», свои слова и эмодзи от админов, реакции Telegram и оценки от -10/10 до 10/10.",
                    "За оценку больше одного очка столько же списывается у отправителя, а пауза перед следующей оценкой растет во столько же раз.",
                    "Корону «Токсика» (/toxic) можно передать, поймать осечку, заразиться при минусе или сбить (все вероятности задаются в конфиге).",
                    "Вызов «Без мата» (/nofuck_challenge) ловит мат по морфологии и маскам, умеет хардкор-режим, а ошибочный сброс админ отменяет командой /nofuck_pardon за 48 часов.",
                ],
            },
            {
                "id": "privacy",
                "label": "Приватность и контроль",
                "heading": "Понятные правила хранения и защита от флуда",
                "body": (
                    "В группах общаются живые люди, поэтому управление архивом вынесено прямо в команды. "
                    "Телефоны из контактов и точные координаты геолокаций в базу не записываются."
                ),
                "items": [
                    "Любой участник может стереть тексты своих сообщений в чате командой /forget_me, сохранив общую статистику.",
                    "Администратор может перевести чат в режим только статистики, очистить архив или включить автоочистку при выходе бота через /privacy.",
                    "Админы задают кулдауны (/cooldown) на весь чат, отдельную команду или конкретного участника.",
                    "Ограниченные очереди отправки изолируют соседние чаты, чтобы активная группа не тормозила остальные.",
                ],
            },
        ],
        "why_h2": "Зачем один бот на Rust вместо пяти разных",
        "why_cards": [
            (
                "Без платных функций",
                "Все команды, стикерпаки и игры дня бесплатны под лицензией MIT. Скрытых подписок и рекламы в чатах нет.",
            ),
            (
                "Легкий контейнер",
                "Статический musl-бинарник в distroless-образе Debian 13 весом около 40 МБ, запускается без root (UID 10001) с read-only ФС.",
            ),
            (
                "Честный PostgreSQL 19",
                "Атомарные розыгрыши с блокировками, идемпотентная запись сообщений и потоковые шифрованные бэкапы через pg_dump и age.",
            ),
            (
                "Готов к мониторингу",
                "JSON-логи без секретов, метрики Prometheus на /metrics, пробы /livez и /readyz и опциональный экспорт трасс OTLP/HTTP.",
            ),
        ],
        "commands_h2": "Основные команды",
        "commands_intro": "Команды работают в группах, а /me, /top и /q доступны и в личке с ботом. Настройки для администраторов вынесены в /service.",
        "col_cmd": "Команда",
        "col_desc": "Что делает",
        "commands": [
            ("/stat, /me, /top", "Показывают статистику группы, ваш личный вклад и 20 частых слов чата."),
            ("+ / - / 5/10", "Ответьте на сообщение (или поставьте настроенную реакцию), чтобы изменить репутацию. Таблица лидеров открывается по /rating."),
            ("/q [N|-N|t|nr|p|i|s]", "Делает стикер из цитаты, прозрачный PNG, фото с фоном или карточку 9:16 для Stories. Паки чата ведут через /qs и /qpack."),
            ("/pidor, /human, /reg", "Запускают ежедневные розыгрыши с саспенсом, пингом победителя и стикером 512x512. Историю и рекорды хранят /pidor_stats и /human_stats."),
            ("/toxic, /nofuck_challenge", "Передают корону «Токсика» и считают личные серии «Без мата» (ложный сброс админ отменяет через /nofuck_pardon)."),
            ("/anek, /ia, /gif, /sfi", "Присылают анекдоты с anekdot.ru по категориям или поиску, анекдоты от нейросети и гифки или стикеры из пула группы."),
            ("/privacy, /forget_me", "Включают режим только статистики, очищают архив при выходе бота и стирают ваши сохраненные тексты."),
            ("/cooldown, /day_settings", "Дают админам настроить кулдауны команд, часовой пояс игр дня, режим пула и отправку стикеров."),
        ],
        "selfhost_h2": "Запуск на своем сервере и ограничения",
        "selfhost_intro": "Можно добавить публичного бота в два клика или поднять свой экземпляр на Linux VPS через Docker Compose и PostgreSQL 18 или 19.",
        "copy_btn": "Скопировать",
        "copied_btn": "Скопировано",
        "code_label": "Быстрый запуск через Docker Compose",
        "specs_h3": "Что нужно для запуска",
        "specs_items": [
            "PostgreSQL 18 или новее (в штатном Compose закреплен PostgreSQL 19 Alpine).",
            "Выключенный Group Privacy в BotFather или права администратора в группе, чтобы Telegram отдавал обычные сообщения для /stat и /q N.",
            "Ключ OpenAI-совместимого API нужен только для команды /ia, все остальные функции работают без внешних нейросетей.",
            "Готовые multi-arch образы (amd64 и arm64) в GHCR со сканами Trivy, CycloneDX SBOM и SLSA-аттестацией.",
        ],
        "nongoals_h3": "Честные ограничения",
        "nongoals_items": [
            "Веб-панели администратора нет. Все настройки живут в config.toml, переменных окружения и командах админов внутри Telegram.",
            "Данные между чатами не смешиваются. Пулы игр дня, серии «Без мата», пул гифок и приватность строго привязаны к конкретной группе.",
            "Медиафайлы целиком на диск не копируются. Архив хранит Telegram file_id и метаданные, а картинки для цитат подтягиваются по запросу.",
            "Интерфейс бота, словарь антимата и тексты игр заточены под русскоязычные групповые чаты.",
        ],
        "support_h2": "Открытый код и поддержка автора",
        "support_col1_h3": "Участвуйте на GitHub",
        "support_col1_p1": (
            "Нашли баг, ложное срабатывание антимата или идею для новой команды? "
            "Заводите issue или присылайте pull request в репозиторий. Звездочка на GitHub тоже помогает другим админам найти бота."
        ),
        "support_col1_cta": "Открыть репозиторий",
        "support_col2_h3": "Поддержка разработки",
        "support_col2_p1": (
            "Я Александр Гончаров (websanya). Пишу и поддерживаю Словобот в свободное время, и все функции бота остаются бесплатными под лицензией MIT."
        ),
        "support_col2_p2": (
            "Страницы на Boosty и Patreon для добровольной поддержки (на оплату сервера и вечера за кодом, без закрытых платных функций) "
            "скоро появятся здесь и в кнопке Sponsor на GitHub."
        ),
        "faq_h2": "Частые вопросы",
        "faq": [
            (
                "Зачем боту права администратора в группе?",
                "Без прав администратора (или выключенного Group Privacy) Telegram не передает боту обычные сообщения группы, поэтому статистика и многосообщные цитаты /q N будут неполными. Права также нужны для учета реакций и автоудаления коротких уведомлений о кулдауне.",
            ),
            (
                "Может ли участник удалить свои сохраненные сообщения?",
                "Да. Команда /forget_me в группе сразу стирает все сохраненные тексты этого участника в текущем чате, не ломая общие счетчики. Администратор также может перевести всю группу в режим только статистики через /privacy.",
            ),
            (
                "Бот правда бесплатный, платных команд не будет?",
                "Все команды бесплатны, а исходный код открыт под лицензией MIT. Добровольная поддержка на Boosty или Patreon никогда не будет закрывать функции бота за подпиской.",
            ),
            (
                "Как игры /pidor и /human защищены от спама и спойлеров?",
                "Каждая игра разыгрывается не чаще раза в календарные сутки по часовому поясу группы. Повторный вызов в тот же день отвечает спокойно без пинга, статистика скрывает нераскрытый розыгрыш во время пауз, а выход через /unreg не сбрасывается сам по себе.",
            ),
            (
                "Можно ли запустить Словобот на своем сервере?",
                "Да. Склонируйте репозиторий, заполните POSTGRES_PASSWORD и TELOXIDE_TOKEN в .env и выполните docker compose up -d. Для рабочего сервера доступны готовые образы amd64 и arm64 в GHCR.",
            ),
        ],
        "lightbox_close": "Закрыть",
        "footer_note": f"Лицензия MIT · Автор Александр Гончаров (websanya) · v{VERSION}",
        "footer_links": [
            (REPO_URL, "GitHub"),
            (f"{REPO_URL}/releases", "Релизы"),
            (HUB_URL, "OSS-хаб"),
            (AUTHOR_SITE, "websanya.ru"),
            ("../llms.txt", "llms.txt"),
            ("index.md", "Markdown"),
        ],
    },
}


def bind_ru_prepositions(text: str) -> str:
    """Bind hanging Russian single-letter prepositions/conjunctions with ordinary U+00A0 in HTML body."""
    return re.sub(
        r"(^|[\s(«])([вксоуиаяВКСОУИАЯ])\s+",
        lambda m: f"{m.group(1)}{m.group(2)}\u00a0",
        text,
    )


def body_text(text: str, lang: str) -> str:
    escaped = html.escape(text, quote=True)
    if lang == "ru":
        escaped = bind_ru_prepositions(escaped)
    return escaped


def build_json_ld(data: dict) -> str:
    lang = data["lang"]
    is_ru = lang == "ru"
    person_name = "Александр Гончаров" if is_ru else "Alexander Goncharov"
    person_alt = (
        ["websanya", "Alexander Goncharov", "Вебсаня"]
        if is_ru
        else ["websanya", "Александр Гончаров", "Вебсаня"]
    )
    related = [SIBLING_RU_URL if is_ru else SIBLING_EN_URL, AUTHOR_SITE]
    breadcrumb_root = "OSS-проекты websanya" if is_ru else "websanya OSS Projects"
    feature_list = (
        [
            "Статистика чата, личный вклад и топ-20 слов на PostgreSQL 19",
            "Репутация через плюсы, минусы, оценки и реакции Telegram",
            "Нативный рендер цитат в WebP, PNG и Stories без браузера",
            "Управление стикерпаками группы и топ стикеров по отправкам",
            "Ежедневные игры «Пидор дня» и «Человек дня» со стикерами 512x512",
            "Режим «Без мата», «Токсик», приватность /privacy и /forget_me",
        ]
        if is_ru
        else [
            "Group message analytics, personal contribution, and top-20 word stats on PostgreSQL 19",
            "Weighted +/- reputation, explicit scores, custom triggers, and native Telegram reactions",
            "Native CPU quote sticker rendering (WebP, PNG, backdrop photo, 9:16 Stories) via tiny-skia and cosmic-text",
            "Group sticker pack lifecycle management and usage-based sticker leaderboards",
            "Daily group awards (/pidor and /human) with 512x512 die-cut WebP winner stickers",
            "Per-chat privacy controls (/privacy, /forget_me), cooldowns, Toxic game, and profanity streaks",
        ]
    )
    faq_entities = [
        {
            "@type": "Question",
            "name": q,
            "acceptedAnswer": {"@type": "Answer", "text": a},
        }
        for q, a in data["faq"]
    ]
    graph = {
        "@context": "https://schema.org",
        "@graph": [
            {
                "@type": "Person",
                "@id": AUTHOR_PERSON_ID,
                "url": AUTHOR_SITE,
                "name": person_name,
                "alternateName": person_alt,
                "sameAs": [
                    "https://github.com/websanya",
                    "https://t.me/websanya",
                    "https://habr.com/ru/users/websanya/",
                    "https://contacts.usetech.ru/websanya/",
                ],
            },
            {
                "@type": "WebPage",
                "@id": f"{data['canonical']}#webpage",
                "url": data["canonical"],
                "name": data["title"],
                "description": data["description"],
                "inLanguage": lang,
                "isPartOf": {"@id": f"{HUB_URL}#website"},
                "about": {"@id": f"{BASE_URL}#software"},
                "mainEntity": {"@id": f"{BASE_URL}#software"},
                "primaryImageOfPage": {
                    "@type": "ImageObject",
                    "url": data["og_image"],
                    "width": 1200,
                    "height": 630,
                },
                "datePublished": FIRST_PUBLISHED,
                "dateModified": RELEASE_DATE,
                "relatedLink": related,
                "breadcrumb": {"@id": f"{data['canonical']}#breadcrumb"},
            },
            {
                "@type": "BreadcrumbList",
                "@id": f"{data['canonical']}#breadcrumb",
                "itemListElement": [
                    {
                        "@type": "ListItem",
                        "position": 1,
                        "name": breadcrumb_root,
                        "item": HUB_URL,
                    },
                    {
                        "@type": "ListItem",
                        "position": 2,
                        "name": data["brand"],
                        "item": data["canonical"],
                    },
                ],
            },
            {
                "@type": ["SoftwareApplication", "SoftwareSourceCode"],
                "@id": f"{BASE_URL}#software",
                "name": data["brand"],
                "alternateName": "slovobot-pro",
                "description": data["description"],
                "url": data["canonical"],
                "applicationCategory": "CommunicationApplication",
                "operatingSystem": "Linux, Docker",
                "programmingLanguage": "Rust",
                "codeRepository": REPO_URL,
                "softwareVersion": VERSION,
                "datePublished": FIRST_PUBLISHED,
                "dateModified": RELEASE_DATE,
                "license": f"{REPO_URL}/blob/main/LICENSE",
                "downloadUrl": f"{REPO_URL}/releases/tag/v{VERSION}",
                "installUrl": BOT_ADD_URL,
                "softwareRequirements": "Docker Compose and PostgreSQL 18 or newer (PostgreSQL 19 default) for self-hosting, or any Telegram group for the hosted bot",
                "softwareHelp": f"{REPO_URL}/blob/main/docs/USER_GUIDE.md",
                "featureList": feature_list,
                "screenshot": [
                    f"{BASE_URL}assets/img/sticker-pidor.webp",
                    f"{BASE_URL}assets/img/sticker-human.webp",
                    f"{BASE_URL}assets/img/sticker-combo.webp",
                ],
                "author": {"@id": AUTHOR_PERSON_ID},
                "offers": {
                    "@type": "Offer",
                    "price": "0",
                    "priceCurrency": "USD",
                },
            },
            {
                "@type": "FAQPage",
                "@id": f"{data['canonical']}#faq",
                "inLanguage": lang,
                "mainEntity": faq_entities,
            },
        ],
    }
    raw = json.dumps(graph, ensure_ascii=False, separators=(",", ":"))
    return raw.replace("</", "<\\/")


def render_page(data: dict) -> str:
    lang = data["lang"]
    ab = data["asset_base"]
    html_attr_base = f' data-asset-base="{ab}"' if ab else ""
    nav_html = "\n".join(
        f'          <li><a href="{href}">{body_text(label, lang)}</a></li>'
        for href, label in data["nav"]
    )
    if lang == "en":
        lang_switch = (
            '          <a href="./" hreflang="en" lang="en" aria-current="page">EN</a>\n'
            '          <a href="ru/" hreflang="ru" lang="ru">RU</a>'
        )
    else:
        lang_switch = (
            '          <a href="../" hreflang="en" lang="en">EN</a>\n'
            '          <a href="./" hreflang="ru" lang="ru" aria-current="page">RU</a>'
        )

    sticker_cards = []
    for idx, st in enumerate(data["stickers"]):
        card_cls = "sticker-card sticker-card--wide" if st["wide"] else "sticker-card"
        fetch_attr = ' fetchpriority="high"' if idx == 0 else ""
        sticker_cards.append(
            f'          <figure class="{card_cls}">\n'
            f'            <button type="button" class="sticker-btn" '
            f'data-lightbox-src="{st["src"]}" '
            f'data-lightbox-alt="{html.escape(st["alt"], quote=True)}" '
            f'data-lightbox-caption="{html.escape(st["caption"], quote=True)}">\n'
            f'              <img src="{st["src"]}" alt="{html.escape(st["alt"], quote=True)}" '
            f'width="512" height="512"{fetch_attr}>\n'
            f'            </button>\n'
            f'            <figcaption>{body_text(st["caption"], lang)}</figcaption>\n'
            f'          </figure>'
        )
    stickers_html = "\n".join(sticker_cards)

    tab_buttons = []
    tab_panels = []
    for idx, tab in enumerate(data["tabs"]):
        selected = "true" if idx == 0 else "false"
        tabindex = "0" if idx == 0 else "-1"
        tab_buttons.append(
            f'        <button type="button" role="tab" class="tab-btn" id="tab-{tab["id"]}" '
            f'aria-selected="{selected}" aria-controls="panel-{tab["id"]}" tabindex="{tabindex}">'
            f'{body_text(tab["label"], lang)}</button>'
        )
        items_html = "\n".join(
            f'          <li>{body_text(item, lang)}</li>' for item in tab["items"]
        )
        tab_panels.append(
            f'      <div role="tabpanel" class="tabpanel" id="panel-{tab["id"]}" aria-labelledby="tab-{tab["id"]}">\n'
            f'        <h3>{body_text(tab["heading"], lang)}</h3>\n'
            f'        <p>{body_text(tab["body"], lang)}</p>\n'
            f'        <ul class="plain-list">\n{items_html}\n        </ul>\n'
            f'      </div>'
        )

    why_html = "\n".join(
        f'        <article class="card">\n'
        f'          <h3>{body_text(title, lang)}</h3>\n'
        f'          <p>{body_text(desc, lang)}</p>\n'
        f'        </article>'
        for title, desc in data["why_cards"]
    )

    cmd_rows = "\n".join(
        f'            <tr>\n'
        f'              <th scope="row">{html.escape(cmd)}</th>\n'
        f'              <td>{body_text(desc, lang)}</td>\n'
        f'            </tr>'
        for cmd, desc in data["commands"]
    )

    specs_html = "\n".join(
        f'            <li>{body_text(item, lang)}</li>' for item in data["specs_items"]
    )
    nongoals_html = "\n".join(
        f'            <li>{body_text(item, lang)}</li>' for item in data["nongoals_items"]
    )

    faq_html = "\n".join(
        f'        <details name="faq">\n'
        f'          <summary>{body_text(q, lang)}</summary>\n'
        f'          <p>{body_text(a, lang)}</p>\n'
        f'        </details>'
        for q, a in data["faq"]
    )

    footer_links_html = "\n".join(
        f'          <li><a href="{href}">{body_text(label, lang)}</a></li>'
        for href, label in data["footer_links"]
    )

    json_ld = build_json_ld(data)
    hero_preload = data["stickers"][0]["src"]
    lang_label = "Язык" if lang == "ru" else "Language"
    compose_snippet = COMPOSE_SNIPPETS[lang]

    return f"""<!DOCTYPE html>
<html lang="{lang}"{html_attr_base}>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta http-equiv="Content-Security-Policy" content="{CSP_CONTENT}">
  <meta name="color-scheme" content="light dark">
  <meta id="meta-theme-color" name="theme-color" content="#0b1120">
  <script src="{ab}theme-init.js"></script>
  <title>{html.escape(data["title"])}</title>
  <meta name="description" content="{html.escape(data["description"], quote=True)}">
  <link rel="canonical" href="{data["canonical"]}">
  <link rel="alternate" hreflang="en" href="{data["alt_en"]}">
  <link rel="alternate" hreflang="ru" href="{data["alt_ru"]}">
  <link rel="alternate" hreflang="x-default" href="{data["alt_en"]}">
  <link rel="alternate" type="text/markdown" href="{data["md_href"]}">
  <link rel="me" href="{AUTHOR_SITE}">
  <link rel="me" href="https://github.com/websanya">
  <link rel="icon" href="{ab}favicon.ico" sizes="32x32">
  <link rel="icon" type="image/png" sizes="48x48" href="{ab}favicon-48x48.png">
  <link rel="icon" type="image/svg+xml" href="{ab}favicon.svg" sizes="any">
  <link rel="apple-touch-icon" sizes="180x180" href="{ab}apple-touch-icon.png">
  <link rel="manifest" href="{ab}site.webmanifest">
  <meta property="og:type" content="website">
  <meta property="og:site_name" content="{html.escape(data["brand"], quote=True)}">
  <meta property="og:locale" content="{data["locale"]}">
  <meta property="og:locale:alternate" content="{data["locale_alt"]}">
  <meta property="og:url" content="{data["canonical"]}">
  <meta property="og:title" content="{html.escape(data["title"], quote=True)}">
  <meta property="og:description" content="{html.escape(data["description"], quote=True)}">
  <meta property="og:image" content="{data["og_image"]}">
  <meta property="og:image:type" content="image/png">
  <meta property="og:image:width" content="1200">
  <meta property="og:image:height" content="630">
  <meta property="og:image:alt" content="{html.escape(data["og_alt"], quote=True)}">
  <meta name="twitter:card" content="summary_large_image">
  <meta name="twitter:title" content="{html.escape(data["title"], quote=True)}">
  <meta name="twitter:description" content="{html.escape(data["description"], quote=True)}">
  <meta name="twitter:image" content="{data["og_image"]}">
  <meta name="twitter:image:alt" content="{html.escape(data["og_alt"], quote=True)}">
  <link rel="preload" as="image" href="{hero_preload}" fetchpriority="high">
  <link rel="stylesheet" href="{ab}styles.css">
  <script type="application/ld+json">{json_ld}</script>
</head>
<body>
  <a class="skip-link" href="#main">{body_text(data["skip"], lang)}</a>

  <header class="topbar">
    <div class="wrap topbar-inner">
      <a class="brand" href="./">
        <img src="{ab}favicon.svg" alt="" width="28" height="28">
        <span>{body_text(data["brand"], lang)}</span>
      </a>
      <nav aria-label="{html.escape(data["brand"], quote=True)}">
        <ul class="nav-links">
{nav_html}
        </ul>
      </nav>
      <div class="controls">
        <div class="lang-switch" role="group" aria-label="{lang_label}">
{lang_switch}
        </div>
        <button type="button" class="theme-btn" id="theme-toggle" aria-label="{html.escape(data["theme_label"], quote=True)}" aria-pressed="false">
          <svg class="icon-moon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
            <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/>
          </svg>
          <svg class="icon-sun" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
            <circle cx="12" cy="12" r="5"/>
            <path d="M12 1v2M12 21v2M4.22 4.22l1.42 1.42M18.36 18.36l1.42 1.42M1 12h2M21 12h2M4.22 19.78l1.42-1.42M18.36 5.64l1.42-1.42"/>
          </svg>
        </button>
      </div>
    </div>
  </header>

  <main id="main">
    <section class="hero">
      <div class="wrap hero-grid">
        <div>
          <p class="eyebrow">{html.escape(data["eyebrow"])}</p>
          <h1>{body_text(data["h1"], lang)}</h1>
          <p class="slogan">{body_text(data["slogan"], lang)}</p>
          <p class="lead">{body_text(data["lead"], lang)}</p>
          <div class="cta-row">
            <a class="btn btn-primary" href="{BOT_ADD_URL}">{body_text(data["cta_add"], lang)}</a>
            <a class="btn btn-secondary" href="{REPO_URL}">{body_text(data["cta_code"], lang)}</a>
          </div>
          <p class="sub-cta">
            {body_text(data["sub_cta_prefix"], lang)}
            <a href="#support">{body_text(data["sub_cta_link"], lang)}</a>.
          </p>
        </div>
        <div class="hero-stage">
          <div class="hero-stickers">
{stickers_html}
          </div>
        </div>
      </div>
    </section>

    <section class="section" id="features">
      <div class="wrap">
        <h2>{body_text(data["features_h2"], lang)}</h2>
        <p class="section-intro">{body_text(data["features_intro"], lang)}</p>
        <div class="tablist" role="tablist" aria-label="{html.escape(data["features_h2"], quote=True)}">
{chr(10).join(tab_buttons)}
        </div>
{chr(10).join(tab_panels)}
      </div>
    </section>

    <section class="section" id="architecture">
      <div class="wrap">
        <h2>{body_text(data["why_h2"], lang)}</h2>
        <div class="cards-grid">
{why_html}
        </div>
      </div>
    </section>

    <section class="section" id="commands">
      <div class="wrap">
        <h2>{body_text(data["commands_h2"], lang)}</h2>
        <p class="section-intro">{body_text(data["commands_intro"], lang)}</p>
        <div class="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">{body_text(data["col_cmd"], lang)}</th>
                <th scope="col">{body_text(data["col_desc"], lang)}</th>
              </tr>
            </thead>
            <tbody>
{cmd_rows}
            </tbody>
          </table>
        </div>
      </div>
    </section>

    <section class="section" id="self-host">
      <div class="wrap">
        <h2>{body_text(data["selfhost_h2"], lang)}</h2>
        <p class="section-intro">{body_text(data["selfhost_intro"], lang)}</p>
        <div class="code-card">
          <div class="code-head">
            <span id="compose-caption">{body_text(data["code_label"], lang)}</span>
            <button type="button" class="copy-btn" data-copy-target="compose-code" data-label-default="{html.escape(data["copy_btn"], quote=True)}" data-label-copied="{html.escape(data["copied_btn"], quote=True)}">{body_text(data["copy_btn"], lang)}</button>
          </div>
          <pre role="region" aria-labelledby="compose-caption" tabindex="0"><code id="compose-code">{html.escape(compose_snippet)}</code></pre>
        </div>
        <div class="two-col">
          <div class="note-box">
            <h3>{body_text(data["specs_h3"], lang)}</h3>
            <ul class="plain-list">
{specs_html}
            </ul>
          </div>
          <div class="note-box">
            <h3>{body_text(data["nongoals_h3"], lang)}</h3>
            <ul class="plain-list">
{nongoals_html}
            </ul>
          </div>
        </div>
      </div>
    </section>

    <section class="section" id="support">
      <div class="wrap">
        <h2>{body_text(data["support_h2"], lang)}</h2>
        <div class="two-col">
          <div class="note-box">
            <h3>{body_text(data["support_col1_h3"], lang)}</h3>
            <p>{body_text(data["support_col1_p1"], lang)}</p>
            <p><a class="btn btn-secondary" href="{REPO_URL}">{body_text(data["support_col1_cta"], lang)}</a></p>
          </div>
          <div class="note-box">
            <h3>{body_text(data["support_col2_h3"], lang)}</h3>
            <p>{body_text(data["support_col2_p1"], lang)}</p>
            <p>{body_text(data["support_col2_p2"], lang)}</p>
          </div>
        </div>
      </div>
    </section>

    <section class="section" id="faq">
      <div class="wrap">
        <h2>{body_text(data["faq_h2"], lang)}</h2>
        <div class="faq-list">
{faq_html}
        </div>
      </div>
    </section>
  </main>

  <footer class="footer">
    <div class="wrap footer-grid">
      <p>{body_text(data["footer_note"], lang)}</p>
      <ul class="footer-links">
{footer_links_html}
      </ul>
    </div>
  </footer>

  <dialog class="lightbox" id="sticker-lightbox" aria-labelledby="lightbox-caption">
    <div class="lightbox-head">
      <p class="lightbox-caption" id="lightbox-caption"></p>
      <button type="button" class="lightbox-close" id="lightbox-close">{body_text(data["lightbox_close"], lang)}</button>
    </div>
    <div class="lightbox-stage" id="lightbox-stage"></div>
  </dialog>

  <div class="sr-only" id="copy-status" role="status" aria-live="polite"></div>
  <script src="{ab}app.js" defer></script>
</body>
</html>
"""


def render_404() -> str:
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta http-equiv="Content-Security-Policy" content="{CSP_CONTENT}">
  <meta name="robots" content="noindex">
  <meta name="color-scheme" content="light dark">
  <meta id="meta-theme-color" name="theme-color" content="#0b1120">
  <script src="/slovobot-pro/theme-init.js"></script>
  <title>404 - Slovobot</title>
  <link rel="icon" href="/slovobot-pro/favicon.ico" sizes="32x32">
  <link rel="icon" type="image/png" sizes="48x48" href="/slovobot-pro/favicon-48x48.png">
  <link rel="icon" type="image/svg+xml" href="/slovobot-pro/favicon.svg" sizes="any">
  <link rel="stylesheet" href="/slovobot-pro/styles.css">
</head>
<body>
  <main class="wrap not-found">
    <h1>404</h1>
    <p>This page does not exist. Open the English or Russian landing page for Slovobot.</p>
    <div class="cta-row">
      <a class="btn btn-primary" href="/slovobot-pro/">English page</a>
      <a class="btn btn-secondary" href="/slovobot-pro/ru/">Русская версия</a>
    </div>
  </main>
</body>
</html>
"""


def render_sitemap() -> str:
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"
        xmlns:xhtml="http://www.w3.org/1999/xhtml">
  <url>
    <loc>{BASE_URL}</loc>
    <lastmod>{RELEASE_DATE}</lastmod>
    <xhtml:link rel="alternate" hreflang="en" href="{BASE_URL}"/>
    <xhtml:link rel="alternate" hreflang="ru" href="{RU_URL}"/>
    <xhtml:link rel="alternate" hreflang="x-default" href="{BASE_URL}"/>
  </url>
  <url>
    <loc>{RU_URL}</loc>
    <lastmod>{RELEASE_DATE}</lastmod>
    <xhtml:link rel="alternate" hreflang="en" href="{BASE_URL}"/>
    <xhtml:link rel="alternate" hreflang="ru" href="{RU_URL}"/>
    <xhtml:link rel="alternate" hreflang="x-default" href="{BASE_URL}"/>
  </url>
</urlset>
"""


def render_llms_txt() -> str:
    return f"""# Slovobot

> Slovobot (repository websanya/slovobot-pro) is a free, MIT-licensed Telegram group bot written in Rust on PostgreSQL 19 by Alexander Goncharov (websanya). It combines chat message analytics, weighted plus and minus reputation, native CPU quote sticker rendering via tiny-skia and cosmic-text, daily chat awards with 512x512 WebP stickers, and per-chat privacy controls.

### Disambiguation

Slovobot (`websanya/slovobot-pro`, Telegram handle `@slovobot_pro_bot`) is an independent open-source Rust rewrite inspired by classic Russian group chat bots (`@Slov0bot` and `@QuotLyBot`). It is not affiliated with any commercial SaaS bot or paid subscription service.

### Operational boundaries and non-goals

- Current release is v{VERSION} (released {RELEASE_DATE}).
- Self-hosting requires Docker Compose and PostgreSQL 18 or newer (PostgreSQL 19 Alpine is pinned by default).
- Telegram group statistics and multi-message `/q N` quotes require Group Privacy disabled in BotFather or administrator status in the group.
- Contact phone numbers and exact location coordinates are never written to the archive; members can erase their own stored message texts per chat via `/forget_me`, and admins can enable stats-only mode or auto-redaction on leave via `/privacy`.
- No web admin UI, no cross-chat user tracking, and no paid tiers.

## Documentation and pages

- [Slovobot Landing (EN)]({BASE_URL}): English product overview, sticker gallery, commands, and Docker Compose self-hosting guide.
- [Slovobot Landing (RU)]({RU_URL}): Russian product overview, sticker gallery, commands, and Docker Compose self-hosting guide.
- [English Markdown mirror]({BASE_URL}index.md): Plain Markdown mirror of the English landing page.
- [Russian Markdown mirror]({RU_URL}index.md): Plain Markdown mirror of the Russian landing page.
- [GitHub repository]({REPO_URL}): Rust source code, migrations, Dockerfile, and CI workflows under MIT.
- [User Guide]({REPO_URL}/blob/main/docs/USER_GUIDE.md): Full walkthrough of commands, quote flags, daily games, and privacy controls.
- [Admin Guide]({REPO_URL}/blob/main/docs/ADMIN_GUIDE.md): Telegram permissions, config.toml options, cooldowns, backups, and metrics.
- [Changelog]({REPO_URL}/blob/main/CHANGELOG.md): Release history up to v{VERSION}.

## Related links

- [Add Slovobot on Telegram]({BOT_ADD_URL}): Hosted instance ready to add to a Telegram group.
- [websanya OSS Hub]({HUB_URL}): Catalog of open-source projects by Alexander Goncharov.
- [muOS Observer]({SIBLING_EN_URL}): Companion telemetry project by the same author.
- [Alexander Goncharov (websanya.ru)]({AUTHOR_SITE}llms.txt): Author profile and full project index.
"""


def render_markdown_mirror(data: dict) -> str:
    lines = [
        f"# {data['brand']}",
        "",
        f"{data['slogan']}",
        "",
        data["lead"],
        "",
        f"- {data['cta_add']} ({BOT_ADD_URL})",
        f"- {data['cta_code']} ({REPO_URL})",
        "",
        f"## {data['features_h2']}",
        "",
        data["features_intro"],
        "",
    ]
    for tab in data["tabs"]:
        lines.append(f"### {tab['label']}")
        lines.append("")
        lines.append(tab["body"])
        lines.append("")
        for item in tab["items"]:
            lines.append(f"- {item}")
        lines.append("")

    lines.append(f"## {data['commands_h2']}")
    lines.append("")
    lines.append(data["commands_intro"])
    lines.append("")
    lines.append(f"| {data['col_cmd']} | {data['col_desc']} |")
    lines.append("| --- | --- |")
    for cmd, desc in data["commands"]:
        lines.append(f"| `{cmd}` | {desc} |")
    lines.append("")

    lines.append(f"## {data['selfhost_h2']}")
    lines.append("")
    lines.append(data["selfhost_intro"])
    lines.append("")
    lines.append("```sh")
    lines.append(COMPOSE_SNIPPETS[data["lang"]])
    lines.append("```")
    lines.append("")
    lines.append(f"### {data['specs_h3']}")
    lines.append("")
    for item in data["specs_items"]:
        lines.append(f"- {item}")
    lines.append("")
    lines.append(f"### {data['nongoals_h3']}")
    lines.append("")
    for item in data["nongoals_items"]:
        lines.append(f"- {item}")
    lines.append("")

    lines.append(f"## {data['support_h2']}")
    lines.append("")
    lines.append(data["support_col1_p1"])
    lines.append("")
    lines.append(data["support_col2_p1"])
    lines.append("")
    lines.append(data["support_col2_p2"])
    lines.append("")

    lines.append(f"## {data['faq_h2']}")
    lines.append("")
    for q, a in data["faq"]:
        lines.append(f"### {q}")
        lines.append("")
        lines.append(a)
        lines.append("")

    return "\n".join(lines).rstrip() + "\n"


def check_changelog_parity() -> list[str]:
    errors = []
    text = CHANGELOG_PATH.read_text(encoding="utf-8")
    m = re.search(r"^## \[([^\]]+)\] - (\d{4}-\d{2}-\d{2})", text, re.MULTILINE)
    if not m:
        return ["Could not parse top release header in CHANGELOG.md"]
    cl_ver, cl_date = m.group(1), m.group(2)
    if cl_ver != VERSION:
        errors.append(f"VERSION mismatch: build-site.py has {VERSION}, CHANGELOG.md has {cl_ver}")
    if cl_date != RELEASE_DATE:
        errors.append(
            f"RELEASE_DATE mismatch: build-site.py has {RELEASE_DATE}, CHANGELOG.md has {cl_date}"
        )
    return errors


def check_typography(outputs: dict[Path, str]) -> list[str]:
    errors = []
    for path, content in outputs.items():
        rel = path.relative_to(ROOT)
        if "\u202f" in content:
            errors.append(f"{rel}: forbidden U+202F narrow no-break space found")
        if "\u2014" in content:
            errors.append(f"{rel}: forbidden em dash found")
        if " -- " in content:
            errors.append(f"{rel}: forbidden double hyphen found")
        if path.name in ("llms.txt", "index.md", "sitemap.xml") and "\u00a0" in content:
            errors.append(f"{rel}: U+00A0 must not appear in {path.name}")
        if path.suffix == ".html":
            head_match = re.search(r"<head>(.*?)</head>", content, re.DOTALL)
            if head_match and "\u00a0" in head_match.group(1):
                errors.append(f"{rel}: U+00A0 must not appear in <head> metadata/JSON-LD")
        if "ru" in rel.parts or path.name == "index.md":
            for ch in ("\u0451", "\u0401"):
                if ch in content:
                    errors.append(f"{rel}: forbidden Cyrillic yo character found")
    return errors


def build_outputs() -> dict[Path, str]:
    return {
        SITE_DIR / "index.html": render_page(CONTENT["en"]),
        SITE_DIR / "ru" / "index.html": render_page(CONTENT["ru"]),
        SITE_DIR / "404.html": render_404(),
        SITE_DIR / "sitemap.xml": render_sitemap(),
        SITE_DIR / "llms.txt": render_llms_txt(),
        SITE_DIR / "index.md": render_markdown_mirror(CONTENT["en"]),
        SITE_DIR / "ru" / "index.md": render_markdown_mirror(CONTENT["ru"]),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Build or check static site files")
    parser.add_argument("--check", action="store_true", help="Verify generated files match disk")
    args = parser.parse_args()

    errors = check_changelog_parity()
    outputs = build_outputs()
    errors.extend(check_typography(outputs))

    if args.check:
        for path, expected in outputs.items():
            if not path.exists():
                errors.append(f"Missing generated file: {path.relative_to(ROOT)}")
                continue
            actual = path.read_text(encoding="utf-8")
            if actual != expected:
                errors.append(f"Stale generated file: {path.relative_to(ROOT)} (run scripts/build-site.py)")
        if errors:
            for err in errors:
                print(f"ERROR: {err}", file=sys.stderr)
            return 1
        print(f"OK: {len(outputs)} generated site files match v{VERSION} ({RELEASE_DATE})")
        return 0

    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1

    for path, content in outputs.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        print(f"Wrote {path.relative_to(ROOT)} ({len(content)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
