//! Контекстные inline-кнопки под стикерами `/q` (`qt:s`, `qt:p`, `qt:v`, `qt:t`)
//! и голосование участников за сохранение цитаты в стикерпак группы (`5` голосов или `1` клик админа).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use moka::sync::Cache as SyncCache;
use serde::{Deserialize, Serialize};
use teloxide::payloads::{AnswerCallbackQuerySetters, EditMessageReplyMarkupSetters};
use teloxide::prelude::*;
use teloxide::types::{
    ChatId, InlineKeyboardButton, InlineKeyboardMarkup, InputFile, InputSticker, MessageId,
    StickerFormat, ThreadId, UserId,
};
use tokio::sync::Mutex;
use tracing::warn;

use crate::bot::telegram::{
    interactive_panel_cleanup_ttl, is_chat_admin, is_group_chat, send_ephemeral_html_keep_parent,
    send_png_document, send_png_photo, send_webp_sticker_with_markup,
};
use crate::bot::{AppBot, AppState};
use crate::db::archive::{self, ArchivedMessage};
use crate::db::quotes;
use crate::error::AppResult;
use crate::features::text::escape_html;
use crate::observability::{StickerPackOp, StickerPackOutcome};
use crate::render::{QuoteBackdrop, QuoteBubbleStyle, QuoteOutputFormat, QuoteRenderJob};

use super::render::{HydrateOptions, collect_twemoji_texts, hydrate_bubbles};

pub(super) const PACK_VOTE_THRESHOLD: i64 = 5;
const MAX_REGULAR_STICKERS_PER_PACK: i32 = 120;
const QUOTE_CONTEXT_TTL_SECS: i64 = 24 * 3600;
const QUOTE_ACTION_COOLDOWN_SECS: u64 = 10;

fn quote_action_cooldown_cache() -> &'static SyncCache<(i64, i32, u8), ()> {
    static CACHE: OnceLock<SyncCache<(i64, i32, u8), ()>> = OnceLock::new();
    CACHE.get_or_init(|| {
        SyncCache::builder()
            .max_capacity(2_048)
            .time_to_live(Duration::from_secs(QUOTE_ACTION_COOLDOWN_SECS))
            .build()
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct StoredQuoteContext {
    pub message_ids: Vec<i32>,
    #[serde(default)]
    pub fallback_bubbles: Vec<StoredFallbackBubble>,
    pub include_reply: bool,
    pub include_media: bool,
    pub text_only: bool,
    pub smart_crop: bool,
    pub show_role_badge: bool,
    pub show_topic_badge: bool,
    pub style: String,
    pub backdrop: String,
    pub sticker_emoji: String,
    pub is_group: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct StoredFallbackBubble {
    pub sender_id: i64,
    pub sender_name: String,
    pub text: String,
}

pub(super) fn group_quote_keyboard(votes: i64, saved: bool) -> InlineKeyboardMarkup {
    let pack_btn = if saved {
        InlineKeyboardButton::callback("✅ В паке", "qt:done")
    } else {
        InlineKeyboardButton::callback(format!("📌 В пак ({votes}/{PACK_VOTE_THRESHOLD})"), "qt:v")
    };
    InlineKeyboardMarkup::new(vec![vec![
        InlineKeyboardButton::callback("📱 Story", "qt:s"),
        InlineKeyboardButton::callback("🖼 PNG", "qt:p"),
        pack_btn,
    ]])
}

pub(super) fn dm_quote_keyboard() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![vec![
        InlineKeyboardButton::callback("📱 Story", "qt:s"),
        InlineKeyboardButton::callback("🖼 PNG", "qt:p"),
        InlineKeyboardButton::callback("✨ Стиль", "qt:t"),
    ]])
}

/// Сохраняет контекст стикера `/q` в БД и планирует снятие временных кнопок по таймеру автоочистки.
pub(super) async fn persist_and_schedule_quote_markup(
    bot: &AppBot,
    state: &AppState,
    chat_id: ChatId,
    thread_id: Option<ThreadId>,
    sticker_msg_id: MessageId,
    source_message_id: Option<i32>,
    ctx: &StoredQuoteContext,
) {
    if sticker_msg_id.0 <= 0 {
        return;
    }
    if let Ok(payload) = serde_json::to_value(ctx)
        && let Err(err) = quotes::save_quote_sticker_context(
            state.db.pool(),
            chat_id.0,
            sticker_msg_id.0,
            source_message_id,
            thread_id.map(|t| i64::from(t.0.0)),
            &payload,
            QUOTE_CONTEXT_TTL_SECS,
        )
        .await
    {
        warn!(chat_id = chat_id.0, error = %err, "failed saving quote sticker context");
    }

    if !ctx.is_group {
        return;
    }
    let cleanup_secs = state
        .chat_settings()
        .auto_cleanup_secs(chat_id.0)
        .await
        .unwrap_or(0);
    let ttl = interactive_panel_cleanup_ttl(cleanup_secs);
    if ttl.is_zero() {
        return;
    }
    let bot_c = bot.clone();
    let state_c = state.clone();
    let shutdown = state.shutdown.clone();
    state.tasks.spawn(async move {
        tokio::select! {
            _ = tokio::time::sleep(ttl) => {
                let _ = bot_c
                    .edit_message_reply_markup(chat_id, sticker_msg_id)
                    .reply_markup(InlineKeyboardMarkup::default())
                    .await
                    .inspect_err(|err| {
                        if !matches!(
                            err,
                            teloxide::RequestError::Api(teloxide::ApiError::MessageNotModified)
                        ) {
                            state_c.metrics.record_telegram_error(err);
                        }
                    });
            }
            _ = shutdown.cancelled() => {}
        }
    });
}

/// Обрабатывает callback `qt:<s|p|v|t|done>` под стикером `/q`.
pub async fn handle_quote_action_callback(
    bot: &AppBot,
    state: &AppState,
    q: &CallbackQuery,
) -> AppResult<()> {
    let data = q.data.as_deref().unwrap_or("");
    let Some(action) = data.strip_prefix("qt:") else {
        return Ok(());
    };
    let Some(msg) = q.regular_message() else {
        let _ = bot.answer_callback_query(q.id.clone()).await;
        return Ok(());
    };
    if action == "done" {
        let _ = bot
            .answer_callback_query(q.id.clone())
            .text("Эта цитата уже сохранена в стикерпак чата.")
            .await;
        return Ok(());
    }

    let chat_id = msg.chat.id;
    let thread_id = msg.thread_id;
    let Some(row) = quotes::get_quote_sticker_context(state.db.pool(), chat_id.0, msg.id.0).await?
    else {
        let _ = bot
            .answer_callback_query(q.id.clone())
            .text("Контекст цитаты устарел. Вызовите /q еще раз.")
            .show_alert(true)
            .await;
        let _ = bot
            .edit_message_reply_markup(chat_id, msg.id)
            .reply_markup(InlineKeyboardMarkup::default())
            .await;
        return Ok(());
    };
    let Ok(mut stored) = serde_json::from_value::<StoredQuoteContext>(row.payload_json) else {
        let _ = bot
            .answer_callback_query(q.id.clone())
            .text("Не удалось прочитать контекст цитаты.")
            .show_alert(true)
            .await;
        return Ok(());
    };

    match action {
        "s" | "p" | "t" => {
            if action == "t" && is_group_chat(&msg.chat) {
                let _ = bot.answer_callback_query(q.id.clone()).await;
                return Ok(());
            }
            let action_code = match action {
                "s" => 1u8,
                "p" => 2u8,
                _ => 3u8,
            };
            let cd_key = (chat_id.0, msg.id.0, action_code);
            let cd_cache = quote_action_cooldown_cache();
            if cd_cache.get(&cd_key).is_some() {
                let _ = bot
                    .answer_callback_query(q.id.clone())
                    .text("Подождите пару секунд перед повторным нажатием.")
                    .await;
                return Ok(());
            }
            let Ok(_permit) = state.renderer.try_admit() else {
                let _ = bot
                    .answer_callback_query(q.id.clone())
                    .text("Рендерер занят, попробуйте через пару секунд.")
                    .await;
                return Ok(());
            };
            cd_cache.insert(cd_key, ());
            let _ = bot.answer_callback_query(q.id.clone()).await;

            if action == "t" {
                stored.style = if stored.style.eq_ignore_ascii_case("classic") {
                    "glass".to_owned()
                } else {
                    "classic".to_owned()
                };
            }

            let bubbles = rebuild_bubbles(bot, state, chat_id.0, &stored).await?;
            if bubbles.is_empty() {
                send_ephemeral_html_keep_parent(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Исходное сообщение для цитаты больше недоступно в архиве.",
                )
                .await?;
                return Ok(());
            }

            let twemoji_texts = collect_twemoji_texts(&bubbles);
            let twemoji_map = state
                .assets
                .prefetch_twemojis_for_texts(twemoji_texts)
                .await;
            let backdrop = QuoteBackdrop::from_db(&stored.backdrop);
            let output_format = match action {
                "s" => QuoteOutputFormat::StoryPhoto { backdrop },
                "p" => QuoteOutputFormat::PngImage,
                _ => QuoteOutputFormat::WebpSticker {
                    exact_512_edge: false,
                },
            };
            let job = QuoteRenderJob {
                messages: bubbles,
                scale: state.cfg.quotes.default_scale.clamp(1.0, 4.0),
                style: QuoteBubbleStyle::from_db(&stored.style),
                output_format,
                show_role_badge: stored.show_role_badge,
                show_topic_badge: stored.show_topic_badge,
                smart_crop: stored.smart_crop,
                twemoji_map,
            };
            let rendered = state.renderer.render(job).await?;
            match rendered.format {
                QuoteOutputFormat::StoryPhoto { .. } | QuoteOutputFormat::BackdropPhoto { .. } => {
                    send_png_photo(
                        bot,
                        &state.metrics,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        rendered.bytes,
                    )
                    .await?;
                }
                QuoteOutputFormat::PngImage => {
                    send_png_document(
                        bot,
                        &state.metrics,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        rendered.bytes,
                    )
                    .await?;
                }
                QuoteOutputFormat::WebpSticker { .. } => {
                    let kb = if is_group_chat(&msg.chat) {
                        group_quote_keyboard(0, false)
                    } else {
                        dm_quote_keyboard()
                    };
                    let sent = send_webp_sticker_with_markup(
                        bot,
                        &state.metrics,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        rendered.bytes,
                        Some(kb),
                    )
                    .await?;
                    persist_and_schedule_quote_markup(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        sent.id,
                        row.source_message_id,
                        &stored,
                    )
                    .await;
                }
            }
        }
        "v" => {
            if !is_group_chat(&msg.chat) {
                let _ = bot.answer_callback_query(q.id.clone()).await;
                return Ok(());
            }
            if row.saved_to_pack {
                let _ = bot
                    .answer_callback_query(q.id.clone())
                    .text("Эта цитата уже в стикерпаке чата.")
                    .await;
                return Ok(());
            }
            let is_admin = is_chat_admin(bot, &state.metrics, chat_id, q.from.id).await;
            let (inserted, votes) = quotes::record_quote_pack_vote(
                state.db.pool(),
                chat_id.0,
                msg.id.0,
                q.from.id.0 as i64,
            )
            .await?;
            if inserted {
                state
                    .metrics
                    .bot_quote_pack_votes_total
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }

            if !is_admin && votes < PACK_VOTE_THRESHOLD {
                let toast = if inserted {
                    format!("Голос учтен ({votes}/{PACK_VOTE_THRESHOLD})!")
                } else {
                    format!("Вы уже голосовали ({votes}/{PACK_VOTE_THRESHOLD}).")
                };
                if let Ok(Some((saved_now, votes_now))) =
                    quotes::get_quote_pack_vote_state(state.db.pool(), chat_id.0, msg.id.0).await
                {
                    let _ = bot
                        .edit_message_reply_markup(chat_id, msg.id)
                        .reply_markup(group_quote_keyboard(votes_now, saved_now))
                        .await;
                }
                let _ = bot.answer_callback_query(q.id.clone()).text(toast).await;
                return Ok(());
            }

            if !quotes::claim_quote_pack_save(state.db.pool(), chat_id.0, msg.id.0).await? {
                let _ = bot
                    .answer_callback_query(q.id.clone())
                    .text("Цитата уже сохраняется в стикерпак.")
                    .await;
                return Ok(());
            }
            // Подтверждаем callback сразу до долгого рендера и сетевых запросов.
            let _ = bot
                .answer_callback_query(q.id.clone())
                .text("Сохраняю цитату в стикерпак…")
                .await;

            let save_res = save_voted_quote_to_pack(
                bot,
                state,
                chat_id,
                row.source_message_id,
                q.from.id.0 as i64,
                &stored,
            )
            .await;

            match save_res {
                Ok(SaveVoteOutcome::Added {
                    pack_title,
                    pack_name,
                    count,
                }) => {
                    let _ = bot
                        .edit_message_reply_markup(chat_id, msg.id)
                        .reply_markup(group_quote_keyboard(votes.max(PACK_VOTE_THRESHOLD), true))
                        .await;
                    let html = format!(
                        "✅ Цитата добавлена в стикерпак <a href=\"https://t.me/addstickers/{}\">{}</a> ({count}/{MAX_REGULAR_STICKERS_PER_PACK}).",
                        escape_html(&pack_name),
                        escape_html(&pack_title),
                    );
                    send_ephemeral_html_keep_parent(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        &html,
                    )
                    .await?;
                }
                Ok(SaveVoteOutcome::NoActivePack) => {
                    let _ =
                        quotes::unclaim_quote_pack_save(state.db.pool(), chat_id.0, msg.id.0).await;
                    let _ = bot
                        .edit_message_reply_markup(chat_id, msg.id)
                        .reply_markup(group_quote_keyboard(votes, false))
                        .await;
                    send_ephemeral_html_keep_parent(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        "У чата пока нет стикерпака. Админ может создать его командой /qs.",
                    )
                    .await?;
                }
                Ok(SaveVoteOutcome::PackFull { pack_title }) => {
                    let _ =
                        quotes::unclaim_quote_pack_save(state.db.pool(), chat_id.0, msg.id.0).await;
                    let _ = bot
                        .edit_message_reply_markup(chat_id, msg.id)
                        .reply_markup(group_quote_keyboard(votes, false))
                        .await;
                    let html = format!(
                        "Пак «{}» заполнен (120/120). Админ может создать новый через /qpack.",
                        escape_html(&pack_title)
                    );
                    send_ephemeral_html_keep_parent(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        &html,
                    )
                    .await?;
                }
                Err(err) => {
                    let _ =
                        quotes::unclaim_quote_pack_save(state.db.pool(), chat_id.0, msg.id.0).await;
                    let _ = bot
                        .edit_message_reply_markup(chat_id, msg.id)
                        .reply_markup(group_quote_keyboard(votes, false))
                        .await;
                    warn!(chat_id = chat_id.0, error = %err, "failed saving voted quote to pack");
                    send_ephemeral_html_keep_parent(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        "Не удалось добавить стикер в пак. Попробуйте /qs.",
                    )
                    .await?;
                }
            }
        }
        _ => {
            let _ = bot.answer_callback_query(q.id.clone()).await;
        }
    }
    Ok(())
}

enum SaveVoteOutcome {
    Added {
        pack_title: String,
        pack_name: String,
        count: i32,
    },
    NoActivePack,
    PackFull {
        pack_title: String,
    },
}

async fn save_voted_quote_to_pack(
    bot: &AppBot,
    state: &AppState,
    chat_id: ChatId,
    source_message_id: Option<i32>,
    added_by_user_id: i64,
    stored: &StoredQuoteContext,
) -> AppResult<SaveVoteOutcome> {
    let chat_lock = state
        .pack_locks
        .entry(chat_id.0)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone();
    let _pack_guard = chat_lock.lock().await;

    let Some(mut pack) = quotes::get_active_pack(state.db.pool(), chat_id.0).await? else {
        return Ok(SaveVoteOutcome::NoActivePack);
    };
    if pack.sticker_count >= MAX_REGULAR_STICKERS_PER_PACK {
        return Ok(SaveVoteOutcome::PackFull {
            pack_title: pack.pack_title,
        });
    }

    let bubbles = rebuild_bubbles(bot, state, chat_id.0, stored).await?;
    if bubbles.is_empty() {
        return Err(crate::error::AppError::Other(anyhow::anyhow!(
            "quote source message unavailable for pack save"
        )));
    }
    let twemoji_texts = collect_twemoji_texts(&bubbles);
    let twemoji_map = state
        .assets
        .prefetch_twemojis_for_texts(twemoji_texts)
        .await;
    let job = QuoteRenderJob {
        messages: bubbles,
        scale: state.cfg.quotes.default_scale.clamp(1.0, 4.0),
        style: QuoteBubbleStyle::from_db(&stored.style),
        output_format: QuoteOutputFormat::WebpSticker {
            exact_512_edge: true,
        },
        show_role_badge: stored.show_role_badge,
        show_topic_badge: stored.show_topic_badge,
        smart_crop: stored.smart_crop,
        twemoji_map,
    };
    let rendered = state.renderer.render(job).await?;
    let emoji = if stored.sticker_emoji.trim().is_empty() {
        "💜".to_owned()
    } else {
        stored.sticker_emoji.clone()
    };
    let sticker = InputSticker {
        sticker: InputFile::memory(rendered.bytes).file_name("quote.webp"),
        format: StickerFormat::Static,
        emoji_list: vec![emoji.clone()],
        mask_position: None,
        keywords: vec![],
    };
    bot.add_sticker_to_set(UserId(pack.owner_user_id as u64), &pack.pack_name, sticker)
        .await
        .inspect_err(|err| {
            state.metrics.record_telegram_error(err);
            state
                .metrics
                .record_sticker_pack_op(StickerPackOp::Add, StickerPackOutcome::Error);
        })?;

    state
        .metrics
        .record_sticker_pack_op(StickerPackOp::Add, StickerPackOutcome::Ok);
    let mut live_count = pack.sticker_count + 1;
    if let Ok(set) = bot.get_sticker_set(&pack.pack_name).await {
        live_count = set.stickers.len() as i32;
        let _ =
            quotes::sync_pack_state(state.db.pool(), pack.id, live_count, Some(&set.title)).await;
        pack.pack_title = set.title;
        if live_count > pack.sticker_count
            && let Some(last) = set.stickers.last()
        {
            let _ = quotes::record_pack_item(
                state.db.pool(),
                pack.id,
                &last.file.id.0,
                &last.file.unique_id.0,
                chat_id.0,
                source_message_id,
                added_by_user_id,
                Some(live_count),
            )
            .await;
        }
    } else {
        let _ = quotes::sync_pack_state(state.db.pool(), pack.id, live_count, None).await;
    }

    Ok(SaveVoteOutcome::Added {
        pack_title: pack.pack_title,
        pack_name: pack.pack_name,
        count: live_count,
    })
}

async fn rebuild_bubbles(
    bot: &AppBot,
    state: &AppState,
    chat_id: i64,
    stored: &StoredQuoteContext,
) -> AppResult<Vec<crate::render::QuoteBubbleInput>> {
    let mut archived: Vec<ArchivedMessage> = Vec::new();
    for &mid in &stored.message_ids {
        if let Some(row) = archive::get_message(state.db.pool(), chat_id, mid).await? {
            if row.text.is_none() && row.file_id.is_none() && row.special_payload.is_none() {
                continue;
            }
            archived.push(row);
        }
    }
    if !archived.is_empty() {
        return Ok(hydrate_bubbles(
            bot,
            state,
            &archived,
            HydrateOptions {
                include_reply: stored.include_reply,
                include_media: stored.include_media,
                text_only: stored.text_only,
                allow_album_collage: !stored.text_only && stored.include_media,
                fetch_albums_from_db: true,
                show_role_badge: stored.show_role_badge,
                show_topic_badge: stored.show_topic_badge,
                first_quote_override: None,
            },
        )
        .await);
    }
    Ok(stored
        .fallback_bubbles
        .iter()
        .map(|b| crate::render::QuoteBubbleInput {
            sender_id: b.sender_id,
            sender_name: b.sender_name.clone(),
            role_badge: None,
            topic_name: None,
            avatar_rgba: None,
            text: b.text.clone(),
            entities: Vec::new(),
            quoted_fragment: None,
            reply: None,
            media_rgba: None,
            album_media: Vec::new(),
            special: None,
            custom_emojis: std::collections::HashMap::new(),
        })
        .collect())
}
