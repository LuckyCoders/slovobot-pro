#!/usr/bin/env python3
"""Deterministic static site generator and integrity checker for Slovobot (EN + RU)."""

from __future__ import annotations

import argparse
import html
import json
import re
import struct
import sys
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE_DIR = ROOT / "site"
CARGO_PATH = ROOT / "Cargo.toml"
CHANGELOG_PATH = ROOT / "CHANGELOG.md"
MODULES_PATH = SITE_DIR / "modules.json"

VERSION = "1.4.3"
RELEASE_DATE = "2026-12-14"
PRIVACY_UPDATED = "2026-12-14"
FIRST_PUBLISHED = "2026-12-06"

REPO_URL = "https://github.com/websanya/slovobot-pro"
BOT_ADD_URL = "https://t.me/slovobot_pro_bot?startgroup=landing&admin=delete_messages"
BOT_LINK_URL = "https://t.me/slovobot_pro_bot"
BASE_URL = "https://websanya.github.io/slovobot-pro/"
RU_URL = "https://websanya.github.io/slovobot-pro/ru/"
PRIVACY_EN_URL = f"{BASE_URL}privacy-policy/"
PRIVACY_RU_URL = f"{RU_URL}privacy-policy/"
HUB_URL = "https://websanya.github.io/"
AUTHOR_SITE = "https://websanya.ru/"
AUTHOR_PERSON_ID = (
    "https://websanya.ru/#/schema/person/d2396e7429f1981ab0b746873ae3a117"
)
SIBLING_EN_URL = "https://websanya.github.io/muos-observer/"
SIBLING_RU_URL = "https://websanya.github.io/muos-observer/ru/"

CSP_CONTENT = (
    "default-src 'self'; "
    "script-src 'self'; "
    "style-src 'self'; "
    "font-src 'self'; "
    "img-src 'self'; "
    "object-src 'none'; "
    "base-uri 'self'; "
    "form-action 'none';"
)

COMPOSE_SNIPPETS = {
    "en": """git clone https://github.com/websanya/slovobot-pro.git
cd slovobot-pro
cp .env.example .env
# Set POSTGRES_PASSWORD and TELOXIDE_TOKEN in .env
docker compose up -d --build""",
    "ru": """git clone https://github.com/websanya/slovobot-pro.git
cd slovobot-pro
cp .env.example .env
# Укажите POSTGRES_PASSWORD и TELOXIDE_TOKEN в .env
docker compose up -d --build""",
}

MODULE_DETAILS = {
    "en": {
        "stats": {
            "try_now": "Send `/stat` for the group summary, `/me` for your own contribution, or `/top` for the 20 most frequent chat words.",
            "body": (
                "Slovobot indexes group messages in PostgreSQL 19 so chat summaries load fast. "
                "Forwards and DMs stay out of group word counts. Edits update counts cleanly without duplicates."
            ),
            "items": [
                "Tracks total messages, photos, stickers, GIFs, videos, voice notes, and files per group.",
                "In a DM with the bot, `/me` aggregates your stats across shared groups.",
                "Word counts skip commands, links, and short filler words so `/top` stays readable.",
            ],
            "admin_note": None,
        },
        "reputation": {
            "try_now": "Reply to any message with `+`, `-`, or a score like `5/10`, then check `/rating`.",
            "body": (
                "Reputation rewards helpful replies without turning into score inflation. "
                "Admins can add custom words or emojis via `/rating_commands`, and emoji triggers also work as native Telegram reactions."
            ),
            "items": [
                "Single `+` and `-` votes are free. Multi-point votes (`2/10` to `10/10`) spend the same points from the giver and multiply their cooldown.",
                "A member's balance never drops below zero.",
                "Admins can silence reputation reply notices with `/rating_switch` while keeping scores counted.",
            ],
            "admin_note": "Admins manage custom words and emoji reactions with `/rating_commands` and toggle notices with `/rating_switch`.",
        },
        "quotes": {
            "try_now": "Reply `/q` to any message (or `/q 3` to chain three messages) to get a crisp WebP sticker.",
            "body": (
                "Quote stickers render directly on CPU with tiny-skia and cosmic-text. "
                "There's no Chrome or Node.js sidecar, so memory stays low and rendering stays fast."
            ),
            "items": [
                "Supports glass and classic bubbles, Telegram partial quotes in an accent frame, admin badges, and Forum topic pills.",
                "Renders polls, voice waveforms, video notes, documents, audio tracks, albums, custom emoji, and Twemoji.",
                "Switch output with `/q p` (transparent PNG), `/q i` (backdrop image), `/q s` (9:16 Stories), `/q t` (text only), or `/q nr` (no reply header).",
                "Check the chat's most-sent stickers with `/qtop` over 7 days, 30 days, or all time. No voting required.",
            ],
            "admin_note": "Admins customize style and backdrop in `/qsettings` and manage group sticker packs with `/qs`, `/qd`, `/qpos`, and `/qpack` (including 1-click import of static packs).",
        },
        "daily": {
            "try_now": "Join the chat pool once with `/reg`, then roll `/pidor` or `/human` once a day.",
            "body": (
                "Two independent daily rolls share one chat pool and respect the group's own IANA timezone. "
                "Anyone can opt out permanently with `/unreg`."
            ),
            "items": [
                "The first draw plays three suspense lines and pings the winner. Repeat calls on the same day answer quietly without a ping.",
                "Generates a 512x512 die-cut WebP badge sticker on the fly with the winner's avatar, win count, and streak banner.",
                "Tracks doubles, hat-tricks, and longer streaks. Win both titles on the same day and the bot awards a dedicated Combo sticker.",
                "Browse group history and records in `/pidor_stats` and `/human_stats` by month, year, or all time.",
            ],
            "admin_note": "Admins configure timezone, active-writer vs opt-in pool mode, stickers, and enabled games in `/day_settings`.",
        },
        "challenges": {
            "try_now": "Check who holds the crown with `/toxic`, or start a profanity-free streak with `/nofuck_challenge`.",
            "body": (
                "Two lightweight social games add friendly pressure without spamming the chat. "
                "Every streak and crown stays strictly scoped to that group."
            ),
            "items": [
                "Reply with the Toxic trigger to pass the crown. Backfire, contagion on downvoting the current Toxic, and crown-drop odds are configurable.",
                "The profanity-free challenge checks both new messages and edits against Russian morphology, transliteration, masks, and split words.",
                "Hardcore mode catches edits to older messages too, and admins can undo a false reset within 48 hours via `/nofuck_pardon`.",
            ],
            "admin_note": "Admins toggle hardcore checking with `/nofuck_hardcore` and pardon false hits with `/nofuck_pardon`.",
        },
        "fun": {
            "try_now": "Fetch a Russian joke with `/anek` (or `/anek best`), or pull a rated chat GIF with `/gif`.",
            "body": (
                "When chat slows down, grab a fresh joke from anekdot.ru, an optional AI joke, or a community-rated GIF or sticker from your own group."
            ),
            "items": [
                "`/anek` supports `fresh`, `best`, `old`, `month`, `year`, specific years like `2004`, and keyword search.",
                "`/ia` generates a joke on your topic when an OpenAI-compatible API key is configured. Everything else works with zero external AI keys.",
                "`/gif` and `/gfi` share a server-wide GIF pool by default (`GIF_POOL_SCOPE=global`), while `/sfi` and `/sif` keep sticker pools isolated per chat.",
            ],
            "admin_note": "Admins can turn group GIF commands off or back on at any time with `/gif_off`.",
        },
        "core": {
            "try_now": "Open `/commands` for the interactive module hub, `/about` for the welcome card, or `/privacy` to inspect data rules.",
            "body": (
                "Built-in controls keep chats clean and data handling explicit. "
                "Phone numbers from contacts and exact GPS coordinates from shared locations are never written to the database."
            ),
            "items": [
                "Any member can wipe all of their archived message texts in a chat with `/forget_me` while keeping aggregate counters intact.",
                "Admins can switch a chat to stats-only mode, wipe archived texts, or enable auto-redaction when the bot leaves via `/privacy`.",
                "Reputation notices and hints expire after 45 seconds by default. Interactive menus stay open for at least two minutes after the last click. Admins can change or disable chat cleanup with `/cleanup`.",
                "Per-chat, per-command, and per-user rate limits live in `/cooldown`, and release notes are available via `/changelog`.",
            ],
            "admin_note": "Admins open all control panels from `/service`, configure `/cooldown`, `/cleanup`, `/privacy`, and toggle release announcements with `/changelog_post`.",
        },
    },
    "ru": {
        "stats": {
            "try_now": "Отправьте `/stat` для общей сводки чата, `/me` для личного вклада или `/top` для 20 частых слов.",
            "body": (
                "Словобот индексирует сообщения группы в PostgreSQL 19, поэтому отчеты открываются без задержек. "
                "Пересылки и личка не портят частые слова, а правки сообщений пересчитывают статистику без дублей."
            ),
            "items": [
                "Считает сообщения, фото, стикеры, гифки, видео, голосовые и файлы в группе.",
                "В личке с ботом команда `/me` собирает сводку по всем общим чатам.",
                "Словарь пропускает команды, ссылки и служебные слова, поэтому `/top` остается живым.",
            ],
            "admin_note": None,
        },
        "reputation": {
            "try_now": "Ответьте на сообщение `+`, `-` или оценкой вроде `5/10`, а таблицу посмотрите по `/rating`.",
            "body": (
                "Репутация поощряет полезные ответы и защищена от накрутки. "
                "Админы добавляют свои слова и эмодзи через `/rating_commands`, причем эмодзи работают и как реакции Telegram."
            ),
            "items": [
                "Обычные `+` и `-` бесплатны. За оценку от `2/10` до `10/10` столько же списывается у отправителя, а его пауза растет во столько же раз.",
                "Баланс участника не уходит ниже нуля.",
                "Админы могут отключить уведомления о плюсах командой `/rating_switch`, сохранив сам подсчет.",
            ],
            "admin_note": "Админы задают свои слова и реакции через `/rating_commands` и переключают уведомления через `/rating_switch`.",
        },
        "quotes": {
            "try_now": "Ответьте `/q` на сообщение (или `/q 3` для цепочки из трех постов), чтобы получить WebP-стикер.",
            "body": (
                "Цитаты рендерятся прямо на CPU через tiny-skia и cosmic-text. "
                "Боту не нужны Chrome и Node.js, поэтому он легкий и отвечает быстро."
            ),
            "items": [
                "Поддерживает стили glass и classic, частичное цитирование Telegram в акцентной рамке, роли админов и темы форумов.",
                "Рисует опросы, голосовые с волной, видеокружки, документы, аудио, альбомы, кастомные эмодзи и Twemoji.",
                "Форматы по флагам `/q p` (прозрачный PNG), `/q i` (картинка с фоном), `/q s` (карточка 9:16 для Stories), `/q t` (только текст), `/q nr` (без ответа).",
                "Команда `/qtop` показывает частые стикеры и паки группы по реальным отправкам за 7 дней, 30 дней или все время.",
            ],
            "admin_note": "Админы настраивают оформление в `/qsettings` и ведут стикерпаки чата через `/qs`, `/qd`, `/qpos` и `/qpack` (включая импорт готового статического пака в один клик).",
        },
        "daily": {
            "try_now": "Вступите в пул один раз командой `/reg` и запускайте `/pidor` или `/human` раз в сутки.",
            "body": (
                "Два независимых ежедневных розыгрыша используют общий пул и идут по часовому поясу группы. "
                "Выйти из списка можно в любой момент через `/unreg`."
            ),
            "items": [
                "При первом розыгрыше бот шлет три строки саспенса и по-настоящему пингует победителя. Повторный вызов за тот же день напоминает тихо, без пинга.",
                "На лету собирает прозрачный WebP-стикер 512x512 с аватаркой победителя, счетом побед и плашкой серии.",
                "Отмечает дубли, хет-трики и длинные серии, а если оба титула достались одному участнику, выдает стикер «Комбо дня».",
                "Сводка и рекорды открываются по `/pidor_stats` и `/human_stats` с кнопками за месяц, год и все время.",
            ],
            "admin_note": "Админы настраивают часовой пояс, режим пула (регистрация или активные авторы), стикеры и состав игр в `/day_settings`.",
        },
        "challenges": {
            "try_now": "Узнайте, у кого корона, по `/toxic` или начните личную серию по `/nofuck_challenge`.",
            "body": (
                "Две легкие механики держат чат в тонусе и не пересекаются между разными группами. "
                "Каждая серия и корона привязаны к конкретному чату."
            ),
            "items": [
                "Ответ «Токсик» передает или перехватывает корону. Шансы осечки, заражения при минусе текущему токсику и сброса настраиваются.",
                "Вызов «Без мата» проверяет новые сообщения и правки по русской морфологии, транслиту, маскам и словам через пробел.",
                "Хардкор-режим ловит правки старых сообщений, а ошибочный сброс админ отменяет командой `/nofuck_pardon` в течение 48 часов.",
            ],
            "admin_note": "Админы включают хардкор-режим через `/nofuck_hardcore` и отменяют ложный сброс через `/nofuck_pardon`.",
        },
        "fun": {
            "try_now": "Запросите анекдот командой `/anek` (или `/anek best`) либо гифку из пула группы по `/gif`.",
            "body": (
                "Когда в чате затишье, бот принесет свежий анекдот с anekdot.ru, шутку от нейросети или гифку из коллекции вашей группы."
            ),
            "items": [
                "`/anek` понимает категории `fresh`, `best`, `old`, `month`, `year`, конкретный год вроде `2004` и поиск по теме.",
                "`/ia` придумывает анекдот по теме, если задан ключ OpenAI-совместимого API. Все остальные функции работают без внешних нейросетей.",
                "`/gif` и `/gfi` работают из общего пула гифок на весь сервер (`GIF_POOL_SCOPE=global`), а стикеры `/sfi` и `/sif` остаются отдельными для каждого чата.",
            ],
            "admin_note": "Админы отключают и возвращают гифки в группе командой `/gif_off`.",
        },
        "core": {
            "try_now": "Откройте `/commands` для выбора модуля кнопками, `/about` для обзорной карточки или `/privacy` для проверки настроек архива.",
            "body": (
                "Управление данными и чистотой чата вынесено прямо в команды. "
                "Телефоны из контактов и точные координаты геолокаций в базу не записываются."
            ),
            "items": [
                "Любой участник может стереть тексты своих сообщений в чате командой `/forget_me`, не ломая общую статистику.",
                "Админы могут перевести чат в режим только статистики, очистить архив или включить автоочистку при выходе бота через `/privacy`.",
                "Подсказки и уведомления о репутации удаляются через 45 секунд по умолчанию. Меню остаются в чате минимум две минуты после последнего нажатия. Админ может настроить или отключить автоочистку через `/cleanup`.",
                "Кулдауны на чат, команду или участника задаются в `/cooldown`, а список обновлений доступен по `/changelog`.",
            ],
            "admin_note": "Админы открывают служебную панель по `/service`, настраивают `/cooldown`, `/cleanup`, `/privacy` и рассылку релизов через `/changelog_post`.",
        },
    },
}

COMMAND_DESCRIPTIONS = {
    "en": {
        "stat": "Group activity summary (messages, media counts, active authors).",
        "me": "Your personal stats in this group, or across shared groups in DM.",
        "top": "Top 20 frequent words in the group (or your lexicon in DM).",
        "rating": "Group reputation leaderboard.",
        "rating_commands": "View or configure custom reputation words and emoji reactions.",
        "rating_switch": "Toggle reputation reply notifications in the chat.",
        "q": "Render a quote WebP sticker, PNG (`/q p`), backdrop photo (`/q i`), or 9:16 Story (`/q s`).",
        "qtop": "Most-sent stickers and packs in the chat over 7 days, 30 days, or all time.",
        "qsettings": "Configure quote bubble style, backdrop, partial quote, reply, and media options.",
        "qs": "Save a sticker, photo, or quote into the group sticker pack.",
        "qd": "Remove a sticker from the group sticker pack.",
        "qpos": "Move a sticker to a specific position inside the pack.",
        "qpack": "List, create, rename, switch, link, or import group sticker packs.",
        "pidor": "Run the daily Pidor of the Day roll (once per chat calendar day).",
        "human": "Run the daily Human of the Day roll (once per chat calendar day).",
        "reg": "Join the chat's daily games participant pool.",
        "unreg": "Opt out permanently from the chat's daily games pool.",
        "pidor_stats": "Leaderboard and records for `/pidor` (month, year, all time).",
        "human_stats": "Leaderboard and records for `/human` (month, year, all time).",
        "day_settings": "View or configure daily games timezone, pool mode, and stickers.",
        "toxic": "Show who holds the Toxic crown in the chat.",
        "nofuck_challenge": "Start or check your profanity-free streak and group records.",
        "nofuck_hardcore": "Toggle hardcore checking for edits of older messages.",
        "nofuck_pardon": "Undo a false profanity reset within 48 hours.",
        "anek": "Fetch a Russian joke from anekdot.ru by category, year, or search.",
        "ia": "Generate a joke with an optional OpenAI-compatible API.",
        "gif": "Send an approved GIF from the shared server GIF pool.",
        "gfi": "Send an unrated GIF from the shared server pool for `+`/`-` voting.",
        "gif_off": "Disable or re-enable GIF commands in the group.",
        "sfi": "Send an unrated sticker from the chat pool.",
        "sif": "Send a frequently used sticker from the chat pool.",
        "start": "Show the welcome card in a group or quick guide in DM.",
        "about": "Replay the current release overview card with module buttons.",
        "help": "Open the interactive module menu (alias for `/commands`).",
        "commands": "Open the interactive module hub or jump directly to a module (`/commands quotes`).",
        "service": "Open the compact admin control hub.",
        "privacy": "Inspect or change text archiving, stats-only mode, and wipe-on-leave.",
        "forget_me": "Immediately erase all of your archived message texts in the current chat.",
        "cooldown": "Inspect or configure per-chat, per-command, and per-user rate limits.",
        "cleanup": "Inspect or configure the auto-delete timer for noisy bot replies.",
        "changelog": "Show recent release notes inside Telegram.",
        "changelog_status": "Check whether release announcements are enabled for this chat.",
        "changelog_post": "Enable or disable automatic release posts in the chat.",
    },
    "ru": {
        "stat": "Общая статистика группы (сообщения, медиа и активные авторы).",
        "me": "Ваш личный вклад в группе или сводка по общим чатам в личке.",
        "top": "20 частых слов группы (или ваш личный словарь в личке).",
        "rating": "Таблица лидеров репутации группы.",
        "rating_commands": "Показать или настроить свои слова и эмодзи-реакции для оценок.",
        "rating_switch": "Включить или выключить уведомления о репутации в чате.",
        "q": "Стикер из цитаты, PNG (`/q p`), картинка с фоном (`/q i`) или Stories (`/q s`).",
        "qtop": "Самые частые стикеры и паки группы за 7 дней, 30 дней или все время.",
        "qsettings": "Настройки стиля цитат, фона, частичной цитаты, ответа и медиа.",
        "qs": "Сохранить стикер, фото или цитату в стикерпак группы.",
        "qd": "Удалить стикер из стикерпака группы.",
        "qpos": "Переместить стикер на выбранную позицию в паке.",
        "qpack": "Список, создание, переименование, привязка и импорт паков чата.",
        "pidor": "Ежедневный розыгрыш «Пидор дня» (раз в сутки по поясу чата).",
        "human": "Ежедневный розыгрыш «Человек дня» (раз в сутки по поясу чата).",
        "reg": "Вступить в пул участников ежедневных розыгрышей.",
        "unreg": "Выйти из пула ежедневных розыгрышей.",
        "pidor_stats": "Статистика и рекорды `/pidor` (месяц, год, все время).",
        "human_stats": "Статистика и рекорды `/human` (месяц, год, все время).",
        "day_settings": "Посмотреть или настроить пояс, режим пула и стикеры игр дня.",
        "toxic": "Показать, у кого сейчас корона «Токсика».",
        "nofuck_challenge": "Запустить или проверить серию «Без мата» и рекорды чата.",
        "nofuck_hardcore": "Переключить хардкор-проверку правок старых сообщений.",
        "nofuck_pardon": "Отменить ошибочный сброс серии «Без мата» за 48 часов.",
        "anek": "Случайный анекдот с anekdot.ru по категории, году или поиску.",
        "ia": "Анекдот от нейросети (если настроен OpenAI-совместимый API).",
        "gif": "Отправить одобренную гифку из общего пула гифок сервера.",
        "gfi": "Показать неоцененную гифку из общего пула сервера для голосования `+` и `-`.",
        "gif_off": "Отключить или вернуть команды гифок в чате.",
        "sfi": "Показать неоцененный стикер из пула чата.",
        "sif": "Показать популярный стикер из пула чата.",
        "start": "Показать обзорную карточку в группе или справку в личке.",
        "about": "Повторно показать приветствие бота с актуальным списком модулей.",
        "help": "Открыть интерактивное меню модулей (алиас `/commands`).",
        "commands": "Открыть интерактивный хаб модулей или конкретный модуль (`/commands quotes`).",
        "service": "Открыть компактную панель администратора.",
        "privacy": "Посмотреть или изменить режим архива, только статистику и очистку при выходе.",
        "forget_me": "Сразу стереть все ваши сохраненные тексты в текущем чате.",
        "cooldown": "Посмотреть или задать кулдауны на чат, команду или участника.",
        "cleanup": "Посмотреть или задать таймер автоудаления шумных сообщений бота.",
        "changelog": "Показать заметки о последних релизах прямо в Telegram.",
        "changelog_status": "Проверить статус рассылки уведомлений о релизах.",
        "changelog_post": "Включить или выключить автопубликацию новых релизов.",
    },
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
        "privacy_href": "privacy-policy/",
        "md_href": "index.md",
        "og_image": f"{BASE_URL}og-image.png",
        "og_alt": "Slovobot open-source Telegram group bot with sample quote and daily award stickers",
        "title": "Slovobot, an Open-Source Telegram Bot for Group Chats",
        "description": "Free MIT-licensed Telegram group bot. Modular stats, reputation votes, native quote stickers, daily awards, auto-cleanup, and privacy controls.",
        "brand": "Slovobot",
        "skip": "Skip to main content",
        "nav_label": "Primary navigation",
        "lang_label": "Language",
        "nav": [
            ("#start", "Quick start"),
            ("#modules", "Modules"),
            ("#self-host", "Self-host"),
            ("#support", "Open source"),
            ("#faq", "FAQ"),
        ],
        "theme_label_dark": "Switch to dark theme",
        "theme_label_light": "Switch to light theme",
        "eyebrow": f"Free · MIT · Open Source · v{VERSION}",
        "h1": "Slovobot",
        "slogan": "You chat, I count.",
        "lead": (
            "One open-source Telegram bot replaces five separate chat bots. "
            "It groups everything into six clear modules, cleans up its own noisy replies automatically, and stays free under MIT."
        ),
        "cta_add": "Add to Telegram group",
        "cta_code": "Source code on GitHub",
        "sub_cta_prefix": "Contact phone numbers and GPS locations are never stored. Any member can erase their texts with `/forget_me`.",
        "sub_cta_privacy": "Read the privacy policy",
        "sub_cta_selfhost": "or run your own copy",
        "lang_notice": "Heads up: the hosted bot's in-chat replies, jokes, and profanity rules are written in Russian. Quote stickers, counters, and self-hosted forks work in any group.",
        "zoom_prefix": "Enlarge image",
        "stickers": [
            {
                "src": "assets/img/sticker-quote.webp",
                "alt": "Native Rust glass-style multi-message quote sticker with admin badge and forum topic pill",
                "caption": "Native `/q` glass quote sticker",
                "wide": True,
                "width": 512,
                "height": 246,
            },
            {
                "src": "assets/img/sticker-human.webp",
                "alt": "Die-cut WebP sticker for the daily Human of the Day award with winner avatar and streak banner",
                "caption": "`/human` daily award sticker",
                "wide": False,
                "width": 512,
                "height": 512,
            },
            {
                "src": "assets/img/sticker-combo.webp",
                "alt": "Die-cut WebP sticker awarded when one member wins both daily chat games on the same date",
                "caption": "Same-day combo award",
                "wide": False,
                "width": 512,
                "height": 512,
            },
        ],
        "start_h2": "Up and running in 30 seconds",
        "start_steps": [
            (
                "1",
                "Add to your group",
                "Use the button above. Telegram prompts you for admin rights right away so the bot can count messages and clean up noisy notices.",
            ),
            (
                "2",
                "Try one command",
                "Reply `/q` to any funny message for an instant sticker, reply `+` to rate someone, or check `/stat`.",
            ),
            (
                "3",
                "Explore on demand",
                "The `/` menu stays short (7 commands). Tap `/commands` whenever you want to browse a module, or `/about` to replay the overview.",
            ),
        ],
        "modules_h2": "Six modules plus built-in privacy",
        "modules_intro": "Commands stay out of your way until you need them. Pick a module below to see what it does, or expand the full command list at the bottom.",
        "try_label": "Try it",
        "admin_summary": "Admin controls for this module",
        "drawer_summary": "Show complete reference (all {count} commands)",
        "drawer_caption": "Complete command reference grouped by module",
        "col_module": "Module",
        "col_cmd": "Command",
        "col_role": "Who",
        "col_desc": "What it does",
        "role_all": "Everyone",
        "role_admin": "Admin",
        "selfhost_h2": "Self-hosting and technical stack",
        "selfhost_intro": "You don't have to rely on the public instance. Run your own copy on any Linux VPS with Docker Compose and PostgreSQL 18 or 19.",
        "why_cards": [
            (
                "Single Rust binary",
                "Static musl binary in a ~40 MB distroless Debian 13 image. Runs as non-root UID 10001 with a read-only root filesystem.",
            ),
            (
                "PostgreSQL 19 core",
                "Atomic advisory-locked daily draws, idempotent ingest, durable restart-safe cleanup queue, and streaming `pg_dump` backups.",
            ),
            (
                "Observable in production",
                "Structured JSON logs without secrets, Prometheus `/metrics`, `/livez` and `/readyz` probes, and optional OTLP/HTTP traces.",
            ),
            (
                "Verified supply chain",
                "Multi-arch amd64 and arm64 GHCR images gated by Trivy, CycloneDX SBOM artifacts, and SLSA build provenance attestations.",
            ),
        ],
        "copy_btn": "Copy",
        "copied_btn": "Copied",
        "copy_err_btn": "Copy failed",
        "code_label": "Docker Compose quick start",
        "specs_h3": "Requirements",
        "specs_items": [
            "PostgreSQL 18 or newer (the default Compose stack pins PostgreSQL 19 Alpine).",
            "Group Privacy disabled in BotFather (or admin rights in the group) so Telegram delivers ordinary messages for `/stat` and `/q N`.",
            "Optional OpenAI-compatible API key only if you want `/ia`. Every other module works offline from external AI providers.",
        ],
        "nongoals_h3": "Honest boundaries",
        "nongoals_items": [
            "No web dashboard or paid tiers. Configuration lives in `config.toml`, env vars, and Telegram admin commands.",
            "No cross-chat user tracking. Daily pools, profanity streaks, sticker pools, auto-cleanup timers, and privacy settings stay scoped per chat (GIFs share a server-wide pool unless `GIF_POOL_SCOPE=chat`).",
            "Media files aren't bulk-copied to disk. The archive keeps Telegram file IDs and fetches assets on demand for quotes.",
        ],
        "support_h2": "Open source and contributing",
        "support_col1_h3": "Contribute on GitHub",
        "support_col1_p1": (
            "Spotted a bug, a false positive in the profanity rules, or have an idea for a new command? "
            "Open an issue or send a pull request. Stars also help other group admins find the bot."
        ),
        "support_col1_cta": "Open repository",
        "support_col2_h3": "Maintained by websanya",
        "support_col2_p1": (
            "I'm Alexander Goncharov (websanya). I build and maintain Slovobot in my own time under the MIT license."
        ),
        "support_col2_p2": (
            "Every module stays free and open. Check the changelog on GitHub or open `/changelog` inside Telegram to follow releases."
        ),
        "faq_h2": "Frequently asked questions",
        "faq": [
            (
                "Why does the bot ask for admin rights when added?",
                "Telegram hides ordinary group messages from regular bots unless Group Privacy is off or the bot is an admin. Admin status also enables reaction tracking and automatic cleanup of noisy bot replies.",
            ),
            (
                "Does the bot spam the chat with reputation and menu messages?",
                "Reputation notices and hints expire after 45 seconds by default. When cleanup is on, interactive menus expire after at least two minutes of inactivity. Cooldown notices have their own expiry, which can still apply when chat cleanup is off.",
            ),
            (
                "Can a member erase their own archived messages?",
                "Yes. Running `/forget_me` inside a group immediately wipes that member's archived message texts in that chat while keeping overall counters intact. Admins can also enable stats-only mode in `/privacy`.",
            ),
            (
                "How do `/pidor` and `/human` avoid spam and spoilers?",
                "Each game rolls at most once per calendar day in the group's timezone. Repeat calls on the same day reply quietly without pinging, stats hide unrevealed rolls, and `/unreg` opt-outs stick.",
            ),
            (
                "Can I run Slovobot on my own server?",
                "Yes. Clone the repo, set `POSTGRES_PASSWORD` and `TELOXIDE_TOKEN` in `.env`, and run `docker compose up -d`. Multi-arch GHCR images are published on every tagged release.",
            ),
        ],
        "lightbox_close": "Close",
        "footer_note": f"MIT License · Alexander Goncharov (websanya) · v{VERSION}",
        "footer_links": [
            (REPO_URL, "GitHub"),
            (f"{REPO_URL}/releases", "Releases"),
            ("privacy-policy/", "Privacy"),
            (HUB_URL, "OSS Hub"),
            (AUTHOR_SITE, "websanya.ru"),
            ("llms.txt", "llms.txt"),
            ("index.md", "Markdown"),
        ],
        "software_req": "Docker Compose and PostgreSQL 18 or newer for self-hosting, or any Telegram group for the hosted bot",
    },
    "ru": {
        "lang": "ru",
        "locale": "ru_RU",
        "locale_alt": "en_US",
        "asset_base": "../",
        "canonical": RU_URL,
        "alt_en": BASE_URL,
        "alt_ru": RU_URL,
        "privacy_href": "privacy-policy/",
        "md_href": "index.md",
        "og_image": f"{BASE_URL}og-image-ru.png",
        "og_alt": "Словобот, открытый Telegram-бот для групповых чатов с примерами стикеров игр дня",
        "title": "Словобот, бесплатный Telegram-бот для групповых чатов",
        "description": "Бесплатный Telegram-бот для групп. Статистика, репутация, цитаты-стикеры, игры дня, автоочистка чата и настройки приватности.",
        "brand": "Словобот",
        "skip": "Перейти к основному содержанию",
        "nav_label": "Основная навигация",
        "lang_label": "Язык",
        "nav": [
            ("#start", "Старт"),
            ("#modules", "Модули"),
            ("#self-host", "Свой сервер"),
            ("#support", "Открытый код"),
            ("#faq", "Вопросы"),
        ],
        "theme_label_dark": "Включить темную тему",
        "theme_label_light": "Включить светлую тему",
        "eyebrow": f"Бесплатно · MIT · Открытый код · v{VERSION}",
        "h1": "Словобот",
        "slogan": "Вы болтаете, я считаю.",
        "lead": (
            "Один открытый Telegram-бот заменяет сразу пять разрозненных ботов. "
            "Все функции разложены по шести модулям, шумные ответы удаляются сами, а исходный код открыт под MIT."
        ),
        "cta_add": "Добавить в чат",
        "cta_code": "Исходный код на GitHub",
        "sub_cta_prefix": "Номера из контактов и GPS-координаты геолокаций не сохраняются. Свои тексты любой участник стирает командой `/forget_me`.",
        "sub_cta_privacy": "Политика приватности",
        "sub_cta_selfhost": "или запуск на своем сервере",
        "lang_notice": "",
        "zoom_prefix": "Увеличить стикер",
        "stickers": [
            {
                "src": "../assets/img/sticker-pidor.webp",
                "alt": "Пример вырубного WebP-стикера для ежедневного розыгрыша «Пидор дня» с аватаркой победителя и плашкой серии",
                "caption": "Стикер для `/pidor`",
                "wide": True,
                "width": 512,
                "height": 512,
            },
            {
                "src": "../assets/img/sticker-human.webp",
                "alt": "Пример вырубного WebP-стикера для ежедневной награды «Человек дня» с аватаркой и серией побед",
                "caption": "Награда `/human`",
                "wide": False,
                "width": 512,
                "height": 512,
            },
            {
                "src": "../assets/img/sticker-combo.webp",
                "alt": "Пример вырубного WebP-стикера «Комбо дня», когда один участник берет оба титула за сутки",
                "caption": "Комбо дня (оба титула)",
                "wide": False,
                "width": 512,
                "height": 512,
            },
        ],
        "start_h2": "Старт за 30 секунд",
        "start_steps": [
            (
                "1",
                "Добавьте бота в группу",
                "Нажмите кнопку выше. Telegram сразу предложит выдать права админа, чтобы бот видел сообщения и сам подтирал служебный шум.",
            ),
            (
                "2",
                "Попробуйте одну команду",
                "Ответьте `/q` на смешное сообщение ради стикера, поставьте `+` ответом на пост или проверьте `/stat`.",
            ),
            (
                "3",
                "Открывайте модули по запросу",
                "В меню `/` только 7 главных команд. Нужны подробности? Жмите `/commands` или пересмотрите приветствие через `/about`.",
            ),
        ],
        "modules_h2": "Шесть модулей и встроенная приватность",
        "modules_intro": "Бот не заваливает чат стеной команд. Выберите нужный модуль ниже, а полный список команд спрятан в справочнике внизу раздела.",
        "try_label": "Попробуйте",
        "admin_summary": "Команды для администраторов модуля",
        "drawer_summary": "Показать полный справочник (все {count} команды)",
        "drawer_caption": "Полный справочник команд по модулям",
        "col_module": "Модуль",
        "col_cmd": "Команда",
        "col_role": "Кому",
        "col_desc": "Что делает",
        "role_all": "Всем",
        "role_admin": "Админам",
        "selfhost_h2": "Запуск на своем сервере и стек",
        "selfhost_intro": "Не обязательно зависеть от публичного экземпляра. Поднимите своего бота на любом Linux VPS через Docker Compose и PostgreSQL 18 или 19.",
        "why_cards": [
            (
                "Один бинарник на Rust",
                "Статический musl-бинарник в distroless-образе Debian 13 весом около 40 МБ. Работает без root (UID 10001) с read-only ФС.",
            ),
            (
                "База на PostgreSQL 19",
                "Атомарные розыгрыши с блокировками, идемпотентный прием сообщений, очередь автоочистки и потоковые бэкапы через `pg_dump`.",
            ),
            (
                "Готов к мониторингу",
                "JSON-логи без секретов, метрики Prometheus на `/metrics`, пробы `/livez` и `/readyz`, опциональные трассы OTLP/HTTP.",
            ),
            (
                "Проверенная сборка",
                "Готовые образы amd64 и arm64 в GHCR со сканами Trivy, CycloneDX SBOM и SLSA-аттестацией сборки.",
            ),
        ],
        "copy_btn": "Скопировать",
        "copied_btn": "Скопировано",
        "copy_err_btn": "Не удалось",
        "code_label": "Быстрый запуск через Docker Compose",
        "specs_h3": "Что нужно для запуска",
        "specs_items": [
            "PostgreSQL 18 или новее (в штатном Compose закреплен PostgreSQL 19 Alpine).",
            "Выключенный Group Privacy в BotFather или права администратора в группе, чтобы Telegram отдавал обычные сообщения для `/stat` и `/q N`.",
            "Ключ OpenAI-совместимого API нужен только для `/ia`. Все остальные модули работают без внешних нейросетей.",
        ],
        "nongoals_h3": "Честные ограничения",
        "nongoals_items": [
            "Веб-панели и платных подписок нет. Настройки живут в `config.toml`, переменных окружения и командах админов в Telegram.",
            "Сквозного трекинга пользователей нет. Игры дня, серии, стикерпул, автоочистка и приватность привязаны к конкретной группе (общий по умолчанию только пул гифок, его можно переключить на `GIF_POOL_SCOPE=chat`).",
            "Медиафайлы целиком на диск не копируются. Архив хранит Telegram `file_id` и подтягивает картинки по запросу.",
        ],
        "support_h2": "Открытый код и участие",
        "support_col1_h3": "Помогайте на GitHub",
        "support_col1_p1": (
            "Нашли баг, ложное срабатывание антимата или идею для новой команды? "
            "Заводите issue или присылайте pull request. Звездочка на GitHub помогает другим админам найти бота."
        ),
        "support_col1_cta": "Открыть репозиторий",
        "support_col2_h3": "Автор и лицензия",
        "support_col2_p1": (
            "Я Александр Гончаров (websanya). Пишу и поддерживаю Словобот в свободное время под лицензией MIT."
        ),
        "support_col2_p2": (
            "Все модули бесплатны и открыты. За обновлениями удобно следить в релизах на GitHub или командой `/changelog` прямо в чате."
        ),
        "faq_h2": "Частые вопросы",
        "faq": [
            (
                "Зачем боту права администратора в группе?",
                "Без прав админа (или выключенного Group Privacy) Telegram скрывает от бота обычные сообщения группы. Права также нужны для учета реакций и автоудаления служебного шума.",
            ),
            (
                "Бот не будет засорять чат уведомлениями и меню?",
                "Подсказки и уведомления о репутации удаляются через 45 секунд по умолчанию. При включенной автоочистке меню удаляются не раньше чем через две минуты бездействия. У уведомлений о кулдауне свой таймер, который может работать и при выключенной автоочистке.",
            ),
            (
                "Может ли участник стереть свои сохраненные тексты?",
                "Да. Команда `/forget_me` в группе сразу стирает все сохраненные тексты этого участника в текущем чате, не ломая общие счетчики. Админ также может включить режим только статистики в `/privacy`.",
            ),
            (
                "Как `/pidor` и `/human` защищены от спама и спойлеров?",
                "Каждая игра разыгрывается не чаще раза в сутки по часовому поясу группы. Повторный вызов в тот же день отвечает тихо без пинга, статистика скрывает идущий розыгрыш, а выход по `/unreg` не сбрасывается.",
            ),
            (
                "Можно ли поднять Словобот на своем сервере?",
                "Да. Склонируйте репозиторий, заполните `POSTGRES_PASSWORD` и `TELOXIDE_TOKEN` в `.env` и выполните `docker compose up -d`. Для рабочего сервера есть готовые образы amd64 и arm64 в GHCR.",
            ),
        ],
        "lightbox_close": "Закрыть",
        "footer_note": f"Лицензия MIT · Александр Гончаров (websanya) · v{VERSION}",
        "footer_links": [
            (REPO_URL, "GitHub"),
            (f"{REPO_URL}/releases", "Релизы"),
            ("privacy-policy/", "Приватность"),
            (HUB_URL, "OSS-хаб"),
            (AUTHOR_SITE, "websanya.ru"),
            ("../llms.txt", "llms.txt"),
            ("index.md", "Markdown"),
        ],
        "software_req": "Docker Compose и PostgreSQL 18 или новее для своего сервера, либо любая группа Telegram для публичного бота",
    },
}

PRIVACY_CONTENT = {
    "en": {
        "lang": "en",
        "locale": "en_US",
        "locale_alt": "ru_RU",
        "asset_base": "../",
        "home_href": "../",
        "canonical": PRIVACY_EN_URL,
        "alt_en": PRIVACY_EN_URL,
        "alt_ru": PRIVACY_RU_URL,
        "title": "Privacy Policy for Slovobot Telegram Bot",
        "description": "What data the hosted Slovobot Telegram bot stores, what it never collects, how /forget_me and /privacy work, and how to contact the operator.",
        "brand": "Slovobot",
        "skip": "Skip to main content",
        "nav_label": "Primary navigation",
        "lang_label": "Language",
        "theme_label_dark": "Switch to dark theme",
        "theme_label_light": "Switch to light theme",
        "back_home": "Back to Slovobot",
        "h1": "Privacy Policy",
        "updated": f"Last updated {PRIVACY_UPDATED} (Slovobot v{VERSION})",
        "sections": [
            (
                "1. Scope and operator",
                [
                    "This policy covers the hosted Telegram bot `@slovobot_pro_bot` operated by Alexander Goncharov (`websanya`). If you run your own self-hosted copy from GitHub, your server operator controls that database.",
                    "Contact the operator directly via [Telegram](https://t.me/websanya) for privacy or full data-deletion requests. Use [GitHub Security Advisories](https://github.com/websanya/slovobot-pro/security) only for security vulnerability reports.",
                ],
            ),
            (
                "2. What the bot stores",
                [
                    "To compute group statistics, word counts, reputation, daily games, and multi-message `/q` quotes, the bot stores Telegram chat IDs, user IDs, display names/usernames, message metadata, message texts (when archiving is enabled for the group), and Telegram `file_id` references.",
                    "Media files are not bulk-mirrored to disk. Assets for quote stickers are fetched from Telegram on demand and kept only briefly in bounded cache. GIFs shared in groups feed the server-wide GIF pool (`GIF_POOL_SCOPE=global`), while stickers stay scoped per chat.",
                ],
            ),
            (
                "3. Third-party processors and what is never stored",
                [
                    "Phone numbers from shared Telegram contacts and exact GPS coordinates from shared locations are stripped and never written to PostgreSQL. Plain-text messages remain subject to group archiving unless stats-only mode is enabled.",
                    "All bot traffic passes through Telegram Bot API. If the optional `/ia` command is configured with an OpenAI-compatible API key, only the prompt topic sent to `/ia` is forwarded to that configured model provider. The bot does not sell data or run ad trackers.",
                ],
            ),
            (
                "4. Your controls inside Telegram",
                [
                    "Any chat member can run `/forget_me` in a group to immediately erase all of their archived message texts in that chat while preserving aggregate counters. User ID and display name records for counters can be removed by contacting the operator.",
                    "Group administrators can run `/privacy` to switch the chat to stats-only mode (stopping text archiving), wipe archived message texts for the chat on demand, or enable automatic archive redaction if the bot is removed from the group.",
                    "Admins can also control how quickly noisy bot replies disappear via `/cleanup`.",
                ],
            ),
            (
                "5. Retention, backups, and logs",
                [
                    "Data stays in PostgreSQL for the lifetime of the chat unless cleared via `/forget_me`, `/privacy`, or bot removal with auto-cleanup enabled. Encrypted backups exist solely for disaster recovery and rotate out on the host's retention schedule (previously archived texts remain in old snapshots until those snapshots expire).",
                    "Container logs are capped (`10 MB x 3` rotated files) and record structured operational events without secrets or message bodies.",
                ],
            ),
        ],
    },
    "ru": {
        "lang": "ru",
        "locale": "ru_RU",
        "locale_alt": "en_US",
        "asset_base": "../../",
        "home_href": "../",
        "canonical": PRIVACY_RU_URL,
        "alt_en": PRIVACY_EN_URL,
        "alt_ru": PRIVACY_RU_URL,
        "title": "Политика приватности Telegram-бота Словобот",
        "description": "Какие данные хранит публичный бот Словобот, что он никогда не записывает, как работают команды /forget_me и /privacy и как связаться с автором.",
        "brand": "Словобот",
        "skip": "Перейти к основному содержанию",
        "nav_label": "Основная навигация",
        "lang_label": "Язык",
        "theme_label_dark": "Включить темную тему",
        "theme_label_light": "Включить светлую тему",
        "back_home": "На главную Словобот",
        "h1": "Политика приватности",
        "updated": f"Обновлено {PRIVACY_UPDATED} (Словобот v{VERSION})",
        "sections": [
            (
                "1. Область действия и оператор",
                [
                    "Эта политика относится к публичному Telegram-боту `@slovobot_pro_bot`, который поддерживает Александр Гончаров (`websanya`). Если вы запускаете собственный экземпляр из репозитория на GitHub, за хранение данных отвечает владелец вашего сервера.",
                    "По вопросам приватности и полного удаления данных пишите оператору в [Telegram](https://t.me/websanya). Раздел [безопасности на GitHub](https://github.com/websanya/slovobot-pro/security) предназначен только для сообщений об уязвимостях.",
                ],
            ),
            (
                "2. Какие данные бот хранит",
                [
                    "Для работы статистики, топа слов, репутации, игр дня и цитат `/q` бот сохраняет идентификаторы чата и пользователей Telegram, отображаемые имена и юзернеймы, метаданные сообщений, тексты сообщений (если в группе включен архив) и идентификаторы `file_id` в Telegram.",
                    "Медиафайлы целиком на диск не скачиваются. Картинки для цитат подтягиваются из Telegram по запросу и лежат только в ограниченном кэше. Гифки из групп пополняют общий серверный пул (`GIF_POOL_SCOPE=global`), а стикеры остаются привязанными к конкретному чату.",
                ],
            ),
            (
                "3. Сторонние сервисы и что бот никогда не записывает",
                [
                    "Номера телефонов из пересланных контактов и точные GPS-координаты геолокаций отбрасываются и в базу PostgreSQL не попадают. Обычные текстовые сообщения попадают в архив чата, пока админ не включил режим только статистики.",
                    "Весь обмен идет через Telegram Bot API. Если на сервере настроен ключ OpenAI-совместимого API для команды `/ia`, стороннему провайдеру передается только текст темы из вызова `/ia`. Бот не продает данные и не использует рекламные трекеры.",
                ],
            ),
            (
                "4. Управление данными прямо в Telegram",
                [
                    "Любой участник может выполнить `/forget_me` в группе и сразу стереть все свои сохраненные тексты в этом чате, сохранив общие счетчики. Полное удаление записи `user_id` и отображаемого имени выполняется по запросу оператору.",
                    "Администратор чата может через `/privacy` перевести группу в режим только статистики (без сохранения текстов), очистить архив текстов по запросу или включить автоматическую очистку архива при удалении бота из группы.",
                    "Время жизни шумных служебных сообщений бота в чате регулируется командой `/cleanup`.",
                ],
            ),
            (
                "5. Сроки хранения, бэкапы и логи",
                [
                    "Данные хранятся в PostgreSQL, пока чат пользуется ботом или пока их не удалят через `/forget_me`, `/privacy` либо удаление бота с включенной автоочисткой. Шифрованные бэкапы нужны только для восстановления после сбоев и удаляются по ротации хоста (удаленные через `/forget_me` тексты исчезают из старых снимков по мере их истечения).",
                    "Логи контейнера ограничены по объему (`10 МБ x 3` файла) и содержат только технические события без секретов и текстов переписки.",
                ],
            ),
        ],
    },
}


def load_modules() -> dict:
    return json.loads(MODULES_PATH.read_text(encoding="utf-8"))


def bind_ru_prepositions(text: str) -> str:
    """Bind hanging Russian single-letter prepositions with U+00A0 in visible HTML body."""
    return re.sub(
        r"(?<![^\s(«\u00a0])([вксоуиаяВКСОУИАЯ]) +",
        lambda m: f"{m.group(1)}\u00a0",
        text,
    )


def format_inline_code(text: str, lang: str) -> str:
    """Escape HTML, convert Markdown links and backtick spans, and bind RU prepositions."""
    token_re = re.compile(r"(`[^`]+`|\[[^\]]+\]\(https://[^)\s]+\))")
    parts = token_re.split(text)
    out = []
    for part in parts:
        if len(part) >= 2 and part.startswith("`") and part.endswith("`"):
            out.append(f"<code>{html.escape(part[1:-1], quote=True)}</code>")
        elif part.startswith("[") and "](" in part and part.endswith(")"):
            label, url = part[1:-1].split("](", 1)
            safe_label = html.escape(label, quote=True)
            if lang == "ru":
                safe_label = bind_ru_prepositions(safe_label)
            out.append(f'<a href="{html.escape(url, quote=True)}">{safe_label}</a>')
        else:
            escaped = html.escape(part, quote=True)
            if lang == "ru":
                escaped = bind_ru_prepositions(escaped)
            out.append(escaped)
    return "".join(out)


def body_text(text: str, lang: str) -> str:
    return format_inline_code(text, lang)


def md_cell(value: str) -> str:
    return value.replace("|", r"\|").replace("\n", " ")


def build_json_ld(data: dict, modules_data: dict) -> str:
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
    feature_list = [
        f"{m['title_ru'] if is_ru else m['title_en']}: {m['short_ru'] if is_ru else m['short_en']}"
        for m in modules_data["modules"]
    ]
    faq_entities = [
        {
            "@type": "Question",
            "name": q.replace("`", ""),
            "acceptedAnswer": {"@type": "Answer", "text": a.replace("`", "")},
        }
        for q, a in data["faq"]
    ]
    software_id = f"{data['canonical']}#software"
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
                "about": {"@id": software_id},
                "mainEntity": {"@id": software_id},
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
                "@id": software_id,
                "name": data["brand"],
                "alternateName": "slovobot-pro",
                "description": data["description"],
                "url": data["canonical"],
                "sameAs": REPO_URL,
                "inLanguage": lang,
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
                "softwareRequirements": data["software_req"],
                "softwareHelp": {
                    "@type": "CreativeWork",
                    "url": f"{REPO_URL}/blob/main/docs/USER_GUIDE.md",
                    "inLanguage": "ru",
                },
                "featureList": feature_list,
                "screenshot": [
                    f"{BASE_URL}{st['src'].removeprefix('../')}"
                    for st in data["stickers"]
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


def render_header(
    brand: str,
    nav_label: str,
    lang_label: str,
    asset_base: str,
    home_href: str,
    nav_items: list[tuple[str, str]],
    lang: str,
    en_href: str,
    ru_href: str,
    theme_dark: str,
    theme_light: str,
) -> str:
    nav_html = "\n".join(
        f'          <li><a href="{href}">{body_text(label, lang)}</a></li>'
        for href, label in nav_items
    )
    en_cur = ' aria-current="page"' if lang == "en" else ""
    ru_cur = ' aria-current="page"' if lang == "ru" else ""
    return f"""  <header class="topbar">
    <div class="wrap topbar-inner">
      <a class="brand" href="{home_href}">
        <img src="{asset_base}favicon.svg" alt="" width="28" height="28">
        <span>{body_text(brand, lang)}</span>
      </a>
      <nav aria-label="{html.escape(nav_label, quote=True)}">
        <ul class="nav-links">
{nav_html}
        </ul>
      </nav>
      <div class="controls">
        <div class="lang-switch" role="group" aria-label="{html.escape(lang_label, quote=True)}">
          <a href="{en_href}" hreflang="en" lang="en"{en_cur}>EN</a>
          <a href="{ru_href}" hreflang="ru" lang="ru"{ru_cur}>RU</a>
        </div>
        <button type="button" class="theme-btn" id="theme-toggle" aria-label="{html.escape(theme_dark, quote=True)}" data-label-dark="{html.escape(theme_dark, quote=True)}" data-label-light="{html.escape(theme_light, quote=True)}">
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
  </header>"""


def render_page(data: dict, modules_data: dict) -> str:
    lang = data["lang"]
    ab = data["asset_base"]
    html_attr_base = f' data-asset-base="{ab}"' if ab else ""
    en_href = "./" if lang == "en" else "../"
    ru_href = "ru/" if lang == "en" else "./"

    header_html = render_header(
        brand=data["brand"],
        nav_label=data["nav_label"],
        lang_label=data["lang_label"],
        asset_base=ab,
        home_href="./",
        nav_items=data["nav"],
        lang=lang,
        en_href=en_href,
        ru_href=ru_href,
        theme_dark=data["theme_label_dark"],
        theme_light=data["theme_label_light"],
    )

    sticker_cards = []
    for idx, st in enumerate(data["stickers"]):
        card_cls = "sticker-card sticker-card--wide" if st["wide"] else "sticker-card"
        fetch_attr = ' fetchpriority="high"' if idx == 0 else ""
        caption_plain = st["caption"].replace("`", "")
        btn_label = f"{data['zoom_prefix']} ({caption_plain})"
        sticker_cards.append(
            f'          <figure class="{card_cls}">\n'
            f'            <button type="button" class="sticker-btn" aria-haspopup="dialog" '
            f'aria-label="{html.escape(btn_label, quote=True)}" '
            f'data-lightbox-src="{st["src"]}" '
            f'data-lightbox-width="{st["width"]}" '
            f'data-lightbox-height="{st["height"]}" '
            f'data-lightbox-alt="{html.escape(st["alt"], quote=True)}" '
            f'data-lightbox-caption="{html.escape(caption_plain, quote=True)}">\n'
            f'              <img src="{st["src"]}" alt="{html.escape(st["alt"], quote=True)}" '
            f'width="{st["width"]}" height="{st["height"]}"{fetch_attr}>\n'
            f"            </button>\n"
            f"            <figcaption>{body_text(st['caption'], lang)}</figcaption>\n"
            f"          </figure>"
        )
    stickers_html = "\n".join(sticker_cards)

    steps_html = "\n".join(
        f'          <article class="step-card">\n'
        f'            <span class="step-num" aria-hidden="true">{num}</span>\n'
        f"            <h3>{body_text(title, lang)}</h3>\n"
        f"            <p>{body_text(desc, lang)}</p>\n"
        f"          </article>"
        for num, title, desc in data["start_steps"]
    )

    jump_cards = []
    module_cards = []
    all_cmd_rows = []
    details_map = MODULE_DETAILS[lang]
    desc_map = COMMAND_DESCRIPTIONS[lang]

    for mod in modules_data["modules"]:
        mid = mod["id"]
        title = mod["title_ru"] if lang == "ru" else mod["title_en"]
        short = mod["short_ru"] if lang == "ru" else mod["short_en"]
        icon = mod["icon"]
        det = details_map[mid]

        jump_cards.append(
            f'          <a class="module-jump-card" href="#{mid}">\n'
            f'            <span class="module-jump-title">{html.escape(icon)} {body_text(title, lang)}</span>\n'
            f'            <span class="module-jump-desc">{body_text(short, lang)}</span>\n'
            f"          </a>"
        )

        items_html = "\n".join(
            f"              <li>{body_text(item, lang)}</li>" for item in det["items"]
        )
        admin_block = ""
        if det["admin_note"]:
            admin_block = (
                f'\n            <details class="module-admin-note">\n'
                f"              <summary><span>{body_text(data['admin_summary'], lang)}</span></summary>\n"
                f"              <p>{body_text(det['admin_note'], lang)}</p>\n"
                f"            </details>"
            )

        module_cards.append(
            f'          <article class="module-card" id="{mid}">\n'
            f'            <div class="module-head">\n'
            f"              <h3>{html.escape(icon)} {body_text(title, lang)}</h3>\n"
            f"            </div>\n"
            f"            <p>{body_text(det['body'], lang)}</p>\n"
            f'            <p class="module-try"><strong>{body_text(data["try_label"], lang)}</strong> · {body_text(det["try_now"], lang)}</p>\n'
            f'            <ul class="plain-list">\n{items_html}\n            </ul>{admin_block}\n'
            f"          </article>"
        )

        for cmd_obj in mod["commands"]:
            cname = cmd_obj["name"]
            role_label = (
                data["role_admin"] if cmd_obj["admin_only"] else data["role_all"]
            )
            cdesc = desc_map[cname]
            all_cmd_rows.append(
                f'                <tr id="cmd-{cname}">\n'
                f'                  <th scope="row">/{html.escape(cname)}</th>\n'
                f"                  <td>{body_text(title, lang)}</td>\n"
                f"                  <td>{body_text(role_label, lang)}</td>\n"
                f"                  <td>{body_text(cdesc, lang)}</td>\n"
                f"                </tr>"
            )

    why_html = "\n".join(
        f'          <article class="card">\n'
        f"            <h3>{body_text(title, lang)}</h3>\n"
        f"            <p>{body_text(desc, lang)}</p>\n"
        f"          </article>"
        for title, desc in data["why_cards"]
    )

    specs_html = "\n".join(
        f"            <li>{body_text(item, lang)}</li>" for item in data["specs_items"]
    )
    nongoals_html = "\n".join(
        f"            <li>{body_text(item, lang)}</li>"
        for item in data["nongoals_items"]
    )

    faq_html = "\n".join(
        f'        <details name="faq">\n'
        f"          <summary><span>{body_text(q, lang)}</span></summary>\n"
        f"          <p>{body_text(a, lang)}</p>\n"
        f"        </details>"
        for q, a in data["faq"]
    )

    footer_links_html = "\n".join(
        f'          <li><a href="{href}">{body_text(label, lang)}</a></li>'
        for href, label in data["footer_links"]
    )

    lang_notice_html = (
        f'\n          <p class="lang-notice">{body_text(data["lang_notice"], lang)}</p>'
        if data["lang_notice"]
        else ""
    )

    total_cmds = sum(len(m["commands"]) for m in modules_data["modules"])
    drawer_summary_text = data["drawer_summary"].format(count=total_cmds)
    json_ld = build_json_ld(data, modules_data)
    hero_preload = data["stickers"][0]["src"]
    compose_snippet = COMPOSE_SNIPPETS[lang]

    return f"""<!DOCTYPE html>
<html lang="{lang}"{html_attr_base}>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta http-equiv="Content-Security-Policy" content="{CSP_CONTENT}">
  <meta name="color-scheme" content="light dark">
  <meta name="theme-color" content="#f8fafc" media="(prefers-color-scheme: light)">
  <meta id="meta-theme-color" name="theme-color" content="#0b1120" media="(prefers-color-scheme: dark)">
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

{header_html}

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
            <a href="{data["privacy_href"]}">{body_text(data["sub_cta_privacy"], lang)}</a>
            <a href="#self-host">{body_text(data["sub_cta_selfhost"], lang)}</a>.
          </p>{lang_notice_html}
        </div>
        <div class="hero-stage">
          <div class="hero-stickers">
{stickers_html}
          </div>
        </div>
      </div>
    </section>

    <section class="section" id="start">
      <div class="wrap">
        <h2>{body_text(data["start_h2"], lang)}</h2>
        <div class="steps-grid">
{steps_html}
        </div>
      </div>
    </section>

    <section class="section" id="modules">
      <div class="wrap">
        <h2>{body_text(data["modules_h2"], lang)}</h2>
        <p class="section-intro">{body_text(data["modules_intro"], lang)}</p>
        <div class="module-jump-grid">
{chr(10).join(jump_cards)}
        </div>
        <div class="modules-stack">
{chr(10).join(module_cards)}
        </div>
        <details class="commands-drawer" id="all-commands">
          <summary><span>{body_text(drawer_summary_text, lang)}</span></summary>
          <div class="table-wrap" role="region" aria-labelledby="all-cmd-caption" tabindex="0">
            <table>
              <caption id="all-cmd-caption">{body_text(data["drawer_caption"], lang)}</caption>
              <thead>
                <tr>
                  <th scope="col">{body_text(data["col_cmd"], lang)}</th>
                  <th scope="col">{body_text(data["col_module"], lang)}</th>
                  <th scope="col">{body_text(data["col_role"], lang)}</th>
                  <th scope="col">{body_text(data["col_desc"], lang)}</th>
                </tr>
              </thead>
              <tbody>
{chr(10).join(all_cmd_rows)}
              </tbody>
            </table>
          </div>
        </details>
      </div>
    </section>

    <section class="section" id="self-host">
      <div class="wrap">
        <h2>{body_text(data["selfhost_h2"], lang)}</h2>
        <p class="section-intro">{body_text(data["selfhost_intro"], lang)}</p>
        <div class="cards-grid">
{why_html}
        </div>
        <div class="code-card">
          <div class="code-head">
            <span id="compose-caption">{body_text(data["code_label"], lang)}</span>
            <button type="button" class="copy-btn" data-copy-target="compose-code" data-label-default="{html.escape(data["copy_btn"], quote=True)}" data-label-copied="{html.escape(data["copied_btn"], quote=True)}" data-label-error="{html.escape(data["copy_err_btn"], quote=True)}">{body_text(data["copy_btn"], lang)}</button>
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

  <dialog class="lightbox" id="sticker-lightbox" closedby="any" aria-labelledby="lightbox-caption">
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


def render_privacy_page(pdata: dict) -> str:
    lang = pdata["lang"]
    ab = pdata["asset_base"]
    en_href = "./" if lang == "en" else "../../privacy-policy/"
    ru_href = "../ru/privacy-policy/" if lang == "en" else "./"

    header_html = render_header(
        brand=pdata["brand"],
        nav_label=pdata["nav_label"],
        lang_label=pdata["lang_label"],
        asset_base=ab,
        home_href=pdata["home_href"],
        nav_items=[(pdata["home_href"], pdata["back_home"]), (REPO_URL, "GitHub")],
        lang=lang,
        en_href=en_href,
        ru_href=ru_href,
        theme_dark=pdata["theme_label_dark"],
        theme_light=pdata["theme_label_light"],
    )

    sec_blocks = []
    for heading, paragraphs in pdata["sections"]:
        p_html = "\n".join(f"      <p>{body_text(p, lang)}</p>" for p in paragraphs)
        sec_blocks.append(f"      <h2>{body_text(heading, lang)}</h2>\n{p_html}")

    return f"""<!DOCTYPE html>
<html lang="{lang}" data-asset-base="{ab}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta http-equiv="Content-Security-Policy" content="{CSP_CONTENT}">
  <meta name="color-scheme" content="light dark">
  <meta name="theme-color" content="#f8fafc" media="(prefers-color-scheme: light)">
  <meta id="meta-theme-color" name="theme-color" content="#0b1120" media="(prefers-color-scheme: dark)">
  <script src="{ab}theme-init.js"></script>
  <title>{html.escape(pdata["title"])}</title>
  <meta name="description" content="{html.escape(pdata["description"], quote=True)}">
  <link rel="canonical" href="{pdata["canonical"]}">
  <link rel="alternate" hreflang="en" href="{pdata["alt_en"]}">
  <link rel="alternate" hreflang="ru" href="{pdata["alt_ru"]}">
  <link rel="alternate" hreflang="x-default" href="{pdata["alt_en"]}">
  <link rel="icon" href="{ab}favicon.ico" sizes="32x32">
  <link rel="icon" type="image/png" sizes="48x48" href="{ab}favicon-48x48.png">
  <link rel="icon" type="image/svg+xml" href="{ab}favicon.svg" sizes="any">
  <link rel="apple-touch-icon" sizes="180x180" href="{ab}apple-touch-icon.png">
  <link rel="manifest" href="{ab}site.webmanifest">
  <link rel="stylesheet" href="{ab}styles.css">
</head>
<body>
  <a class="skip-link" href="#main">{body_text(pdata["skip"], lang)}</a>

{header_html}

  <main id="main">
    <article class="wrap policy-article">
      <h1>{body_text(pdata["h1"], lang)}</h1>
      <p class="sub-cta">{body_text(pdata["updated"], lang)}</p>
{chr(10).join(sec_blocks)}
    </article>
  </main>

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
  <meta name="theme-color" content="#f8fafc" media="(prefers-color-scheme: light)">
  <meta id="meta-theme-color" name="theme-color" content="#0b1120" media="(prefers-color-scheme: dark)">
  <script src="/slovobot-pro/theme-init.js"></script>
  <title>404, Slovobot</title>
  <link rel="icon" href="/slovobot-pro/favicon.ico" sizes="32x32">
  <link rel="icon" type="image/png" sizes="48x48" href="/slovobot-pro/favicon-48x48.png">
  <link rel="icon" type="image/svg+xml" href="/slovobot-pro/favicon.svg" sizes="any">
  <link rel="stylesheet" href="/slovobot-pro/styles.css">
</head>
<body>
  <main class="wrap not-found">
    <h1>404</h1>
    <p>This page doesn't exist. Open the English or Russian Slovobot page below.</p>
    <p lang="ru">Такой страницы нет. Выберите английскую или русскую версию сайта Словобот.</p>
    <div class="cta-row">
      <a class="btn btn-primary" href="/slovobot-pro/" hreflang="en" lang="en">English page</a>
      <a class="btn btn-secondary" href="/slovobot-pro/ru/" hreflang="ru" lang="ru">Русская версия</a>
    </div>
  </main>
</body>
</html>
"""


def render_sitemap() -> str:
    pairs = [
        (BASE_URL, RU_URL, RELEASE_DATE),
        (PRIVACY_EN_URL, PRIVACY_RU_URL, PRIVACY_UPDATED),
    ]
    blocks = []
    for en_url, ru_url, lastmod in pairs:
        for loc in (en_url, ru_url):
            blocks.append(
                f"""  <url>
    <loc>{loc}</loc>
    <lastmod>{lastmod}</lastmod>
    <xhtml:link rel="alternate" hreflang="en" href="{en_url}"/>
    <xhtml:link rel="alternate" hreflang="ru" href="{ru_url}"/>
    <xhtml:link rel="alternate" hreflang="x-default" href="{en_url}"/>
  </url>"""
            )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"\n'
        '        xmlns:xhtml="http://www.w3.org/1999/xhtml">\n'
        + "\n".join(blocks)
        + "\n</urlset>\n"
    )


def render_llms_txt(modules_data: dict) -> str:
    total_cmds = sum(len(m["commands"]) for m in modules_data["modules"])
    return f"""# Slovobot

> Slovobot (repository websanya/slovobot-pro) is a free, MIT-licensed Telegram group bot written in Rust on PostgreSQL 19 by Alexander Goncharov (websanya). It organizes {total_cmds} commands into six modules plus a core privacy and auto-cleanup layer, combining analytics, reputation, native CPU quote stickers, daily group awards, challenges, and jokes.

### Disambiguation

Slovobot (`websanya/slovobot-pro`, Telegram handle `@slovobot_pro_bot`) is an independent open-source Rust rewrite inspired by classic Russian group chat bots (`@Slov0bot` and `@QuotLyBot`). It is not affiliated with any commercial SaaS bot or paid subscription service.

### Operational boundaries and non-goals

- Current release is v{VERSION} (released {RELEASE_DATE}).
- Self-hosting requires Docker Compose and PostgreSQL 18 or newer (PostgreSQL 19 Alpine is pinned by default).
- Group statistics and multi-message `/q N` quotes require Group Privacy disabled in BotFather or administrator rights in the group.
- Contact phone numbers and exact GPS coordinates are never stored; `/forget_me` erases a member's archived texts per chat, `/privacy` controls archiving, and `/cleanup` sets the auto-delete timer for noisy bot replies (45 seconds by default).
- In-chat replies and profanity morphology of the hosted bot are in Russian; no web dashboard, no cross-chat tracking, and no paid tiers.

## Documentation and pages

- [Slovobot Landing (EN)]({BASE_URL}): English overview, 6+1 modules, sticker gallery, and Docker Compose setup.
- [Slovobot Landing (RU)]({RU_URL}): Russian overview, 6+1 modules, sticker gallery, and Docker Compose setup.
- [Privacy Policy (EN)]({PRIVACY_EN_URL}): Data stored, data never collected, and `/forget_me` plus `/privacy` controls.
- [Privacy Policy (RU)]({PRIVACY_RU_URL}): Russian privacy policy for the hosted Telegram bot.
- [English Markdown mirror]({BASE_URL}index.md): Plain Markdown mirror of the English landing page.
- [Russian Markdown mirror]({RU_URL}index.md): Plain Markdown mirror of the Russian landing page.
- [Module catalog JSON]({BASE_URL}modules.json): Canonical machine-readable catalog exported from the Rust codebase.
- [GitHub repository]({REPO_URL}): Rust source code, migrations, Dockerfile, and CI workflows under MIT.
- [User Guide]({REPO_URL}/blob/main/docs/USER_GUIDE.md): Full command walkthrough in Russian.
- [Admin Guide]({REPO_URL}/blob/main/docs/ADMIN_GUIDE.md): Telegram permissions, config.toml options, cooldowns, backups, and metrics.
- [Changelog]({REPO_URL}/blob/main/CHANGELOG.md): Release history up to v{VERSION}.

## Related links

- [Add Slovobot on Telegram]({BOT_ADD_URL}): Hosted instance ready to add to a Telegram group.
- [websanya OSS Hub]({HUB_URL}): Catalog of open-source projects by Alexander Goncharov.
- [muOS Observer]({SIBLING_EN_URL}): Companion telemetry project by the same author.
- [Alexander Goncharov (websanya.ru)]({AUTHOR_SITE}llms.txt): Author profile and full project index.
"""


def render_markdown_mirror(data: dict, modules_data: dict) -> str:
    lang = data["lang"]
    details_map = MODULE_DETAILS[lang]
    desc_map = COMMAND_DESCRIPTIONS[lang]
    privacy_url = PRIVACY_RU_URL if lang == "ru" else PRIVACY_EN_URL

    lines = [
        f"# {data['brand']}",
        "",
        data["slogan"],
        "",
        data["lead"],
        "",
    ]
    if data["lang_notice"]:
        lines.extend([data["lang_notice"], ""])
    lines.extend(
        [
            f"- [{data['cta_add']}]({BOT_ADD_URL})",
            f"- [{data['cta_code']}]({REPO_URL})",
            f"- [{data['sub_cta_privacy']}]({privacy_url})",
            "",
            f"## {data['start_h2']}",
            "",
        ]
    )
    for num, title, desc in data["start_steps"]:
        lines.append(f"{num}. **{title}.** {desc}")
    lines.extend(["", f"## {data['modules_h2']}", "", data["modules_intro"], ""])

    for mod in modules_data["modules"]:
        mid = mod["id"]
        title = mod["title_ru"] if lang == "ru" else mod["title_en"]
        det = details_map[mid]
        lines.append(f"### {title} (`#{mid}`)")
        lines.append("")
        lines.append(det["body"])
        lines.append("")
        lines.append(f"{data['try_label']} · {det['try_now']}")
        lines.append("")
        for item in det["items"]:
            lines.append(f"- {item}")
        if det["admin_note"]:
            lines.append(f"- {det['admin_note']}")
        lines.append("")

    lines.append(f"## {data['drawer_caption']}")
    lines.append("")
    lines.append(
        f"| {data['col_cmd']} | {data['col_module']} | {data['col_role']} | {data['col_desc']} |"
    )
    lines.append("| --- | --- | --- | --- |")
    for mod in modules_data["modules"]:
        title = mod["title_ru"] if lang == "ru" else mod["title_en"]
        for cmd_obj in mod["commands"]:
            cname = cmd_obj["name"]
            role_label = (
                data["role_admin"] if cmd_obj["admin_only"] else data["role_all"]
            )
            lines.append(
                f"| `/{md_cell(cname)}` | {md_cell(title)} | {md_cell(role_label)} | {md_cell(desc_map[cname])} |"
            )
    lines.append("")

    lines.extend([f"## {data['selfhost_h2']}", "", data["selfhost_intro"], ""])
    for title, desc in data["why_cards"]:
        lines.append(f"- **{title}.** {desc}")
    lines.extend(["", "```sh", COMPOSE_SNIPPETS[lang], "```", ""])
    lines.append(f"### {data['specs_h3']}")
    lines.append("")
    for item in data["specs_items"]:
        lines.append(f"- {item}")
    lines.extend(["", f"### {data['nongoals_h3']}", ""])
    for item in data["nongoals_items"]:
        lines.append(f"- {item}")
    lines.extend(
        [
            "",
            f"## {data['support_h2']}",
            "",
            f"### {data['support_col1_h3']}",
            "",
            data["support_col1_p1"],
            "",
            f"### {data['support_col2_h3']}",
            "",
            data["support_col2_p1"],
            "",
            data["support_col2_p2"],
            "",
            f"## {data['faq_h2']}",
            "",
        ]
    )
    for q, a in data["faq"]:
        lines.extend([f"### {q}", "", a, ""])

    return "\n".join(lines).rstrip() + "\n"


def png_dimensions(path: Path) -> tuple[int, int]:
    header = path.read_bytes()[:24]
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path} is not a valid PNG")
    return struct.unpack(">II", header[16:24])


def check_version_parity(modules_data: dict) -> list[str]:
    errors = []
    cl_text = CHANGELOG_PATH.read_text(encoding="utf-8")
    cl_match = re.search(
        r"^## \[([^\]]+)\] - (\d{4}-\d{2}-\d{2})", cl_text, re.MULTILINE
    )
    if not cl_match:
        errors.append("Could not parse top release header in CHANGELOG.md")
    else:
        if cl_match.group(1) != VERSION:
            errors.append(
                f"VERSION mismatch: build-site.py has {VERSION}, CHANGELOG.md has {cl_match.group(1)}"
            )
        if cl_match.group(2) != RELEASE_DATE:
            errors.append(
                f"RELEASE_DATE mismatch: build-site.py has {RELEASE_DATE}, CHANGELOG.md has {cl_match.group(2)}"
            )

    cargo_text = CARGO_PATH.read_text(encoding="utf-8")
    cargo_match = re.search(r'^version\s*=\s*"([^"]+)"', cargo_text, re.MULTILINE)
    if not cargo_match:
        errors.append("Could not parse package version in Cargo.toml")
    elif cargo_match.group(1) != VERSION:
        errors.append(
            f"VERSION mismatch: build-site.py has {VERSION}, Cargo.toml has {cargo_match.group(1)}"
        )

    if modules_data.get("version") != VERSION:
        errors.append(
            f"VERSION mismatch: build-site.py has {VERSION}, site/modules.json has {modules_data.get('version')}"
        )
    return errors


def check_locale_parity(modules_data: dict) -> list[str]:
    errors = []
    en, ru = CONTENT["en"], CONTENT["ru"]
    if set(en) != set(ru):
        errors.append(f"EN/RU CONTENT keys differ: {set(en) ^ set(ru)}")
    if len(en["faq"]) != len(ru["faq"]):
        errors.append("EN/RU FAQ count differs")
    if len(en["why_cards"]) != len(ru["why_cards"]):
        errors.append("EN/RU why_cards count differs")
    if len(en["start_steps"]) != len(ru["start_steps"]):
        errors.append("EN/RU start_steps count differs")
    if len(PRIVACY_CONTENT["en"]["sections"]) != len(PRIVACY_CONTENT["ru"]["sections"]):
        errors.append("EN/RU privacy policy section count differs")

    mod_ids = [m["id"] for m in modules_data["modules"]]
    cmd_names = [c["name"] for m in modules_data["modules"] for c in m["commands"]]
    for lang in ("en", "ru"):
        if set(MODULE_DETAILS[lang]) != set(mod_ids):
            errors.append(f"MODULE_DETAILS[{lang}] keys do not match site/modules.json")
        if set(COMMAND_DESCRIPTIONS[lang]) != set(cmd_names):
            errors.append(
                f"COMMAND_DESCRIPTIONS[{lang}] keys do not match site/modules.json: "
                f"{set(COMMAND_DESCRIPTIONS[lang]) ^ set(cmd_names)}"
            )
    return errors


def check_typography(outputs: dict[Path, str]) -> list[str]:
    errors = []
    forbidden = {
        "\u0451": "Cyrillic yo",
        "\u0401": "Cyrillic Yo",
        "\u2014": "em dash",
        "\u202f": "narrow no-break space",
    }
    for path, content in outputs.items():
        rel = path.relative_to(ROOT)
        norm = unicodedata.normalize("NFC", content)
        for ch, label in forbidden.items():
            if ch in norm:
                errors.append(f"{rel}: forbidden {label} found")
        if " -- " in norm:
            errors.append(f"{rel}: forbidden double hyphen found")
        if path.name in ("llms.txt", "index.md", "sitemap.xml") and "\u00a0" in norm:
            errors.append(f"{rel}: U+00A0 must not appear in {path.name}")
        if path.suffix == ".html":
            head_match = re.search(r"<head>(.*?)</head>", norm, re.DOTALL)
            if head_match:
                if "\u00a0" in head_match.group(1):
                    errors.append(f"{rel}: U+00A0 must not appear in <head>")
                title_match = re.search(
                    r"<title>(.*?)</title>", head_match.group(1), re.DOTALL
                )
                if title_match and " - " in title_match.group(1):
                    errors.append(f"{rel}: spaced hyphen ' - ' forbidden in <title>")
    return errors


def verify_simple_xml(xml_text: str, expected_root: str) -> str | None:
    """Verify static repo XML files are well-formed without invoking external XML parsers."""
    stripped = xml_text.strip()
    if "<!DOCTYPE" in stripped or "<!ENTITY" in stripped:
        return "unexpected DOCTYPE/ENTITY declaration"
    tag_re = re.compile(r"<(/?)([A-Za-z_][\w:.-]*)(?:\s[^<>]*?)?(/?)>")
    stack: list[str] = []
    root_seen = None
    for closing, name, self_closing in tag_re.findall(stripped):
        if closing and self_closing:
            return f"malformed tag </{name}/>"
        if closing:
            if not stack or stack[-1] != name:
                return f"mismatched closing tag </{name}>"
            stack.pop()
        elif self_closing:
            if root_seen is None:
                root_seen = name
        else:
            if root_seen is None:
                root_seen = name
            stack.append(name)
    if stack:
        return f"unclosed XML tags: {', '.join(stack)}"
    if root_seen != expected_root:
        return f"expected root <{expected_root}>, got <{root_seen}>"
    return None


def check_site_integrity(outputs: dict[Path, str], modules_data: dict) -> list[str]:
    errors = []

    # Verify OG PNG dimensions (1200x630) and core static assets exist on disk.
    for og_name in ("og-image.png", "og-image-ru.png"):
        og_path = SITE_DIR / og_name
        if not og_path.exists():
            errors.append(f"Missing OG image: site/{og_name}")
        else:
            w, h = png_dimensions(og_path)
            if (w, h) != (1200, 630):
                errors.append(f"site/{og_name}: expected 1200x630, got {w}x{h}")

    for asset in (
        "styles.css",
        "app.js",
        "theme-init.js",
        "favicon.ico",
        "favicon.svg",
        "favicon-48x48.png",
        "apple-touch-icon.png",
        "icon-192.png",
        "icon-512.png",
        "site.webmanifest",
        "assets/fonts/OFL.txt",
        "assets/img/sticker-pidor.webp",
        "assets/img/sticker-human.webp",
        "assets/img/sticker-combo.webp",
        "assets/img/sticker-quote.webp",
    ):
        if not (SITE_DIR / asset).exists():
            errors.append(f"Missing required static asset: site/{asset}")

    # Validate manifest JSON and SVG/sitemap XML.
    try:
        manifest = json.loads(
            (SITE_DIR / "site.webmanifest").read_text(encoding="utf-8")
        )
        for icon in manifest.get("icons", []):
            src = icon.get("src", "").lstrip("./")
            if src and not (SITE_DIR / src).exists():
                errors.append(f"site/site.webmanifest references missing icon: {src}")
    except (OSError, json.JSONDecodeError) as exc:
        errors.append(f"Invalid site/site.webmanifest: {exc}")

    for xml_path, xml_text, expected_root in (
        (SITE_DIR / "sitemap.xml", outputs[SITE_DIR / "sitemap.xml"], "urlset"),
        (
            SITE_DIR / "favicon.svg",
            (SITE_DIR / "favicon.svg").read_text(encoding="utf-8"),
            "svg",
        ),
    ):
        xml_err = verify_simple_xml(xml_text, expected_root)
        if xml_err:
            errors.append(f"Invalid XML in {xml_path.relative_to(ROOT)}: {xml_err}")

    # Verify CSS font URLs exist.
    css_text = (SITE_DIR / "styles.css").read_text(encoding="utf-8")
    for ref in re.findall(r'url\("([^"]+)"\)', css_text):
        if not (SITE_DIR / ref).exists():
            errors.append(f"site/styles.css references missing file: {ref}")

    mod_ids = [m["id"] for m in modules_data["modules"]]

    for path, content in outputs.items():
        if path.suffix != ".html":
            continue
        rel = path.relative_to(ROOT)

        # CSP presence and zero CSP-breaking inline HTML constructs.
        if (
            f'http-equiv="Content-Security-Policy" content="{CSP_CONTENT}"'
            not in content
        ):
            errors.append(f"{rel}: missing exact Content-Security-Policy meta tag")
        if re.search(
            r"<script(?![^>]*\bsrc=)(?![^>]*type=\"application/ld\+json\")", content
        ):
            errors.append(f"{rel}: forbidden inline <script> without src or ld+json")
        if re.search(r"\sstyle\s*=", content):
            errors.append(f"{rel}: forbidden inline style= attribute")
        if re.search(r"\son[a-z]+\s*=", content, re.IGNORECASE):
            errors.append(f"{rel}: forbidden inline on*= event handler")

        # JSON-LD syntax validity.
        for ld_raw in re.findall(
            r'<script type="application/ld\+json">(.*?)</script>', content, re.DOTALL
        ):
            try:
                json.loads(ld_raw)
            except json.JSONDecodeError as exc:
                errors.append(f"{rel}: invalid JSON-LD: {exc}")

        # Verify all local asset/href links and in-page #fragments resolve.
        ids_on_page = set(re.findall(r'\bid="([^"]+)"', content))
        if path in (SITE_DIR / "index.html", SITE_DIR / "ru" / "index.html"):
            for mid in mod_ids:
                if mid not in ids_on_page:
                    errors.append(f"{rel}: missing module anchor id='{mid}'")
            if "modules" not in ids_on_page:
                errors.append(f"{rel}: missing id='modules'")

        for attr, target in re.findall(r'\b(href|src)="([^"]+)"', content):
            if target.startswith(("https://", "http://", "mailto:")):
                continue
            if target.startswith("#"):
                frag = target[1:]
                if frag and frag not in ids_on_page:
                    errors.append(f"{rel}: broken in-page anchor #{frag}")
                continue
            clean = target.split("#", 1)[0]
            if clean.startswith("/slovobot-pro/"):
                resolved = SITE_DIR / clean[len("/slovobot-pro/") :]
            else:
                resolved = (path.parent / clean).resolve()
            if clean.endswith("/") or resolved.is_dir():
                resolved = resolved / "index.html"
            if resolved not in outputs and not resolved.exists():
                errors.append(f"{rel}: broken local {attr}='{target}'")

    return errors


def build_outputs(modules_data: dict) -> dict[Path, str]:
    return {
        SITE_DIR / "index.html": render_page(CONTENT["en"], modules_data),
        SITE_DIR / "ru" / "index.html": render_page(CONTENT["ru"], modules_data),
        SITE_DIR / "privacy-policy" / "index.html": render_privacy_page(
            PRIVACY_CONTENT["en"]
        ),
        SITE_DIR / "ru" / "privacy-policy" / "index.html": render_privacy_page(
            PRIVACY_CONTENT["ru"]
        ),
        SITE_DIR / "404.html": render_404(),
        SITE_DIR / "sitemap.xml": render_sitemap(),
        SITE_DIR / "llms.txt": render_llms_txt(modules_data),
        SITE_DIR / "index.md": render_markdown_mirror(CONTENT["en"], modules_data),
        SITE_DIR / "ru" / "index.md": render_markdown_mirror(
            CONTENT["ru"], modules_data
        ),
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Build or verify Slovobot static site files"
    )
    parser.add_argument(
        "--check", action="store_true", help="Verify generated files match disk"
    )
    args = parser.parse_args()

    modules_data = load_modules()
    errors = check_version_parity(modules_data)
    errors.extend(check_locale_parity(modules_data))
    outputs = build_outputs(modules_data)
    errors.extend(check_typography(outputs))
    errors.extend(check_site_integrity(outputs, modules_data))

    if args.check:
        for path, expected in outputs.items():
            if not path.exists():
                errors.append(f"Missing generated file: {path.relative_to(ROOT)}")
                continue
            actual = path.read_text(encoding="utf-8")
            if actual != expected:
                errors.append(
                    f"Stale generated file: {path.relative_to(ROOT)} (run scripts/build-site.py)"
                )
        if errors:
            for err in errors:
                print(f"ERROR: {err}", file=sys.stderr)
            return 1
        print(
            f"OK: {len(outputs)} generated site files verified for v{VERSION} ({RELEASE_DATE})"
        )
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
