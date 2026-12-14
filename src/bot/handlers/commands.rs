use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use chrono::Utc;
use rand::RngExt;
use teloxide::prelude::*;
use teloxide::types::ChatAction;
use tracing::{Instrument, field, info_span, warn};

use crate::bot::commands::{BotCommand, parse_batch_count};
use crate::bot::cooldowns::{
    CooldownCommandAction, CooldownHit, CooldownNoticeAction, CooldownRejection,
    CooldownTargetUser, ReplyTargetKind, format_chat_cooldown_notice, format_cooldown_settings,
    parse_cooldown_args,
};
use crate::bot::modules::{self, HelpPage};
use crate::bot::quote_handler::{
    handle_qsettings_command, handle_quote_command, handle_quote_delete, handle_quote_pack_command,
    handle_quote_position, handle_quote_save, handle_sticker_top_command,
};
use crate::bot::telegram::{
    CollapseThresholds, EventNotice, is_chat_admin, is_group_chat, is_message_from_chat_admin,
    send_chat_action,
};
use crate::bot::{AppBot, AppState, releases};
use crate::config::{CommandCooldownOverride, MAX_CHAT_USER_COOLDOWN_OVERRIDES};
use crate::db::archive;
use crate::db::cooldowns as db_cooldowns;
use crate::db::media_pool;
use crate::db::nofuck::{self, ChallengeStartOutcome, PardonOutcome};
use crate::db::rep;
use crate::db::stats as db_stats;
use crate::db::toxic;
use crate::error::AppResult;
use crate::features::jokes::{self, AiJokeOutcome, AnekRequest};
use crate::features::reputation::{
    RatingCommandsAction, format_leaderboard, format_triggers_message, parse_rating_commands_args,
};
use crate::features::stats::{
    format_chat_stat, format_top_words, format_user_chat_me, format_user_dm_me,
};
use crate::features::text::{escape_html, format_ru_duration, format_ru_duration_accusative};
use crate::features::toxic::format_nomination_outcome;
use crate::observability::record_span_error;

use super::{
    get_cached_chat_cooldowns, get_cached_gif_enabled, get_cached_rep_triggers,
    spawn_heavy_command, user_display_name,
};

const AI_UPSTREAM_ERROR_REPLIES: &[&str] = &[
    "ИИ решил устроить глобальный шатдаун, лишь бы не придумывать этот анекдот.",
    "Нейросеть увидела запрос и выдернула вилку из розетки. Попробуйте позже.",
    "ИИ притворился, что его нет дома. Постучите еще раз попозже.",
    "Нейросеть ушла на перекур вместо того, чтобы шутить. Попробуйте чуть позже.",
    "Нейросеть предпочла упасть, но не рассказывать этот анекдот. Попробуйте еще раз.",
];

pub(super) async fn dispatch_command(
    bot: &AppBot,
    state: &AppState,
    msg: &Message,
    cmd: BotCommand,
    args: &str,
) -> AppResult<()> {
    let mut started = Some(Instant::now());
    state.metrics.record_command(&cmd);
    let span = info_span!(
        "tg.command",
        otel.kind = "internal",
        slovobot.command = cmd.metric_name(),
        slovobot.offloaded = false,
        error.kind = field::Empty,
    );
    async {
        let result = Box::pin(run_command(bot, state, msg, cmd, args, &mut started)).await;
        // The offloaded future owns the start time once it has been dispatched.
        if let Some(started) = started {
            state
                .metrics
                .record_command_duration_for(cmd, started.elapsed().as_millis() as u64);
        }
        if let Err(err) = &result {
            record_span_error(err);
        }
        result
    }
    .instrument(span)
    .await
}

async fn run_command(
    bot: &AppBot,
    state: &AppState,
    msg: &Message,
    cmd: BotCommand,
    args: &str,
    started: &mut Option<Instant>,
) -> AppResult<()> {
    let chat_id = msg.chat.id;
    let thread_id = msg.thread_id;
    let is_group = msg.chat.is_group() || msg.chat.is_supergroup();

    match cmd {
        BotCommand::Start | BotCommand::About => {
            if cmd == BotCommand::About && !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            if is_group {
                let mut bot_is_admin = sqlx::query_scalar::<_, bool>(
                    "SELECT bot_is_admin FROM chats WHERE chat_id = $1",
                )
                .bind(chat_id.0)
                .fetch_optional(state.db.pool())
                .await?
                .unwrap_or(false);
                if !bot_is_admin
                    && let Ok(bot_uid) = u64::try_from(state.bot_user_id)
                    && is_chat_admin(bot, &state.metrics, chat_id, UserId(bot_uid)).await
                {
                    bot_is_admin = true;
                    let _ = sqlx::query("UPDATE chats SET bot_is_admin = TRUE WHERE chat_id = $1")
                        .bind(chat_id.0)
                        .execute(state.db.pool())
                        .await;
                }
                let (text, markup) = modules::render_group_welcome(
                    chat_id.0,
                    bot_is_admin,
                    env!("CARGO_PKG_VERSION"),
                );
                state.outbound.enqueue_markup_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    text,
                    markup,
                );
            } else if cmd == BotCommand::Start && args.eq_ignore_ascii_case("me") {
                return handle_me_command(bot, state, msg).await;
            } else {
                send_private_help(bot, state, msg);
            }
        }
        BotCommand::Help | BotCommand::Commands | BotCommand::Service => {
            let messages = &state.cfg.messages;
            let (page, custom_text) = if cmd == BotCommand::Service {
                (
                    HelpPage::AdminHub,
                    (!messages.uses_default_group_service()).then_some(&messages.group_service),
                )
            } else {
                (
                    HelpPage::from_arg(args).unwrap_or(HelpPage::Hub),
                    (!messages.uses_default_group_help()).then_some(&messages.group_help),
                )
            };
            if is_group
                && (cmd == BotCommand::Service || (custom_text.is_none() && page.requires_admin()))
                && !is_message_from_chat_admin(bot, &state.metrics, msg).await
            {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Только для администраторов чата",
                );
                return Ok(());
            }
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            if is_group {
                if let Some(text) = custom_text {
                    state.outbound.enqueue_ephemeral_html(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        text,
                    );
                } else {
                    let owner = msg.from.as_ref().map_or(0, |user| user.id.0);
                    modules::enqueue_help_page(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        owner,
                        page,
                    );
                }
            } else if cmd != BotCommand::Service && messages.uses_default_private_help() {
                send_private_help(bot, state, msg);
            } else {
                let text = if cmd == BotCommand::Service {
                    &messages.private_service
                } else {
                    &messages.private_help
                };
                state
                    .outbound
                    .enqueue_html(bot, state, chat_id, thread_id, Some(msg.id), text);
            }
        }
        BotCommand::Cleanup => {
            handle_cleanup_command(bot, state, msg, args).await?;
        }
        BotCommand::ChangelogPost | BotCommand::ChangelogStatus => {
            let text = if !is_group {
                state.cfg.messages.release_group_only.as_str()
            } else if cmd == BotCommand::ChangelogStatus {
                match releases::subscription_enabled(state.db.pool(), chat_id).await? {
                    true => state.cfg.messages.release_enabled.as_str(),
                    false => state.cfg.messages.release_disabled.as_str(),
                }
            } else if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
                state.cfg.messages.release_admin_only.as_str()
            } else if !args.is_empty() {
                state.cfg.messages.release_usage.as_str()
            } else {
                match releases::toggle_subscription(state.db.pool(), chat_id, msg.id).await? {
                    Some(true) => state.cfg.messages.release_subscribed.as_str(),
                    Some(false) => state.cfg.messages.release_disabled.as_str(),
                    None => return Ok(()),
                }
            };
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                text,
            );
        }
        BotCommand::Changelog => {
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            state.outbound.enqueue_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                releases::changelog_reply(),
            );
        }
        BotCommand::Stat => {
            if !is_group {
                state.outbound.enqueue_html(
                    bot,
                    state,
                    chat_id,
                    None,
                    Some(msg.id),
                    "Команда /stat работает только в группах. В ЛС используйте /me и /top.",
                );
                return Ok(());
            }
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_id = msg.id;
            spawn_heavy_command(state, cmd, chat_id.0, msg_id.0, started, async move {
                let rank = resolve_chat_activity_rank(&state_c, chat_id.0).await?;
                let summary =
                    db_stats::get_chat_stats_with_rank(state_c.db.pool(), chat_id.0, Some(rank))
                        .await?;
                state_c.outbound.enqueue_html(
                    &bot_c,
                    &state_c,
                    chat_id,
                    thread_id,
                    Some(msg_id),
                    format_chat_stat(&summary),
                );
                Ok(())
            });
        }
        BotCommand::Me => {
            handle_me_command(bot, state, msg).await?;
        }
        BotCommand::Top => {
            if is_group {
                if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                    return Ok(());
                }
                let words = db_stats::get_chat_top_words(state.db.pool(), chat_id.0, 20).await?;
                let title = format!("Топ-20 слов чата {}", msg.chat.title().unwrap_or(""));
                if words.is_empty() {
                    state.outbound.enqueue_ephemeral_html(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        format_top_words(&title, &words),
                    );
                } else {
                    state.outbound.enqueue_html(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        format_top_words(&title, &words),
                    );
                }
            } else if let Some(user) = msg.from.as_ref() {
                if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                    return Ok(());
                }
                let words =
                    db_stats::get_user_top_words(state.db.pool(), user.id.0 as i64, 20).await?;
                state.outbound.enqueue_html(
                    bot,
                    state,
                    chat_id,
                    None,
                    Some(msg.id),
                    format_top_words("Топ-20 ваших самых частых слов", &words),
                );
            }
        }
        BotCommand::Toxic => {
            if !is_group {
                state.outbound.enqueue_html(
                    bot,
                    state,
                    chat_id,
                    None,
                    Some(msg.id),
                    "Команда /toxic работает только в группах.",
                );
                return Ok(());
            }
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            // If used as a reply, treat `/toxic` reply as nomination just like "Токсик."
            if let (Some(actor), Some(replied)) = (msg.from.as_ref(), msg.reply_to_message())
                && !(msg.is_topic_message && Some(replied.id.0) == msg.thread_id.map(|t| t.0.0))
                && let Some(target) = replied.from.as_ref()
                && !target.is_bot
            {
                return handle_toxic_nomination(bot, state, msg, actor, target).await;
            }
            let curr = toxic::get_toxic_state(state.db.pool(), chat_id.0).await?;
            let holder = curr.and_then(|s| s.current_user_id);
            state.toxic_holders.insert(chat_id.0, holder);
            let reply = match holder {
                Some(uid) => {
                    let mention = match archive::get_user(state.db.pool(), uid).await? {
                        Some(u) => u.safe_display_name(),
                        None => format!("id:{uid}"),
                    };
                    format!("Токсик чата: {} 🙊", escape_html(&mention))
                }
                None => {
                    "Сейчас в чате нет токсика 😇\nОтветьте на сообщение словом «Токсик», чтобы назначить первого."
                        .to_owned()
                }
            };
            state
                .outbound
                .enqueue_html(bot, state, chat_id, thread_id, Some(msg.id), reply);
        }
        BotCommand::NofuckChallenge => {
            if !is_group {
                state.outbound.enqueue_html(
                    bot,
                    state,
                    chat_id,
                    None,
                    Some(msg.id),
                    "Вызов «Без мата» работает только в группах (уведомления приходят в чат, без спама в ЛС).",
                );
                return Ok(());
            }
            let Some(user) = msg.from.as_ref() else {
                return Ok(());
            };
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            let uid = user.id.0 as i64;
            let now = Utc::now();
            let outcome = nofuck::start_or_status(state.db.pool(), chat_id.0, uid, now).await?;
            state.active_nofuck.insert((chat_id.0, uid));
            let board = nofuck::get_leaderboard(state.db.pool(), chat_id.0, 15).await?;

            let mut text = match outcome {
                ChallengeStartOutcome::Started { best_secs, .. } => {
                    if best_secs > 0 {
                        format!(
                            "Вы начали новую серию в вызове «Без мата» 👮‍♂️\n\
                             Ваш лучший результат: {}.\n\
                             Удачи 😉",
                            format_ru_duration(best_secs)
                        )
                    } else {
                        "Вы начали новую серию в вызове «Без мата» 👮‍♂️\nУдачи 😉".to_owned()
                    }
                }
                ChallengeStartOutcome::AlreadyActive {
                    current_secs,
                    best_secs,
                } => {
                    format!(
                        "Ваш вызов «Без мата» активен 👮‍♂️\n\
                         Текущая серия: {}\n\
                         Лучший результат: {}",
                        format_ru_duration(current_secs),
                        format_ru_duration(best_secs)
                    )
                }
            };

            if !board.is_empty() {
                text.push_str("\n\n<b>Без мата 👮‍♂️</b>\n");
                for (i, entry) in board.iter().enumerate() {
                    let dur = format_ru_duration(entry.effective_best_secs(now));
                    let marker = if entry.active { "🟢" } else { "⚪" };
                    text.push_str(&format!(
                        "{}. {marker} {} : {} ({})\n",
                        i + 1,
                        escape_html(&entry.display_name()),
                        dur,
                        entry.attempts
                    ));
                }
            }
            state
                .outbound
                .enqueue_html(bot, state, chat_id, thread_id, Some(msg.id), text);
        }
        BotCommand::NofuckPardon => {
            handle_nofuck_pardon_command(bot, state, msg, args).await?;
        }
        BotCommand::Rating => {
            if !is_group {
                state.outbound.enqueue_html(
                    bot,
                    state,
                    chat_id,
                    None,
                    Some(msg.id),
                    "Команда /rating работает только в группах.",
                );
                return Ok(());
            }
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            let entries = rep::get_rating_leaderboard(state.db.pool(), chat_id.0, 25).await?;
            let title = msg.chat.title().unwrap_or("чата");
            if entries.is_empty() {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    format_leaderboard(title, &entries),
                );
            } else {
                state.outbound.enqueue_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    format_leaderboard(title, &entries),
                );
            }
        }
        BotCommand::RatingSwitch => {
            if !is_group {
                return Ok(());
            }
            if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Переключать уведомления о репутации могут только администраторы чата.",
                );
                return Ok(());
            }
            let enabled = rep::toggle_rating_switch(state.db.pool(), chat_id.0).await?;
            state.rating_enabled.insert(chat_id.0, enabled);
            let reply = if enabled {
                "Уведомления об изменении репутации включены 🔔"
            } else {
                "Уведомления об изменении репутации выключены 🔕 (баллы продолжают начисляться)."
            };
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                reply,
            );
        }
        BotCommand::NofuckHardcore => {
            if !is_group {
                return Ok(());
            }
            if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Переключать хардкор-режим «Без мата» могут только администраторы чата.",
                );
                return Ok(());
            }
            let enabled = nofuck::toggle_hardcore(state.db.pool(), chat_id.0).await?;
            let reply = if enabled {
                "Хардкор-режим «Без мата» включен 💀 Мат в правке прерывает серию, даже если сообщение отправлено до ее начала."
            } else {
                "Хардкор-режим «Без мата» выключен. Правки сообщений, отправленных до начала серии, ее не прерывают."
            };
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                reply,
            );
        }
        BotCommand::RatingCommands => {
            if !is_group {
                return Ok(());
            }
            let action = parse_rating_commands_args(args);
            match action {
                RatingCommandsAction::Show => {
                    if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                        return Ok(());
                    }
                    let triggers = get_cached_rep_triggers(state, chat_id.0).await?;
                    state.outbound.enqueue_ephemeral_html(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        format_triggers_message(&triggers, false),
                    );
                }
                RatingCommandsAction::InvalidUsage => {
                    let triggers = get_cached_rep_triggers(state, chat_id.0).await?;
                    state.outbound.enqueue_ephemeral_html(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        format!(
                            "Неверный формат команды.\n\n{}",
                            format_triggers_message(&triggers, false)
                        ),
                    );
                }
                RatingCommandsAction::Edit {
                    is_emoji,
                    delta,
                    op,
                    items,
                } => {
                    if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
                        state.outbound.enqueue_ephemeral_html(
                            bot,
                            state,
                            chat_id,
                            thread_id,
                            Some(msg.id),
                            "Менять команды и эмодзи рейтинга могут только администраторы чата.",
                        );
                        return Ok(());
                    }
                    let updated = rep::edit_chat_triggers(
                        state.db.pool(),
                        chat_id.0,
                        is_emoji,
                        delta,
                        op,
                        &items,
                    )
                    .await?;
                    state
                        .rep_triggers
                        .insert(chat_id.0, Arc::new(updated.clone()));
                    state.outbound.enqueue_ephemeral_html(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        format_triggers_message(&updated, true),
                    );
                }
                RatingCommandsAction::Reset { delta } => {
                    if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
                        state.outbound.enqueue_ephemeral_html(
                            bot,
                            state,
                            chat_id,
                            thread_id,
                            Some(msg.id),
                            "Менять команды и эмодзи рейтинга могут только администраторы чата.",
                        );
                        return Ok(());
                    }
                    let updated =
                        rep::reset_chat_triggers(state.db.pool(), chat_id.0, delta).await?;
                    state
                        .rep_triggers
                        .insert(chat_id.0, Arc::new(updated.clone()));
                    state.outbound.enqueue_ephemeral_html(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        format_triggers_message(&updated, true),
                    );
                }
            }
        }
        BotCommand::Anek => {
            let request = jokes::parse_anek_request(args);
            if request == AnekRequest::QueryTooLong {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Введите тему длиной до 120 символов.",
                );
                return Ok(());
            }
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_id = msg.id;
            spawn_heavy_command(state, cmd, chat_id.0, msg_id.0, started, async move {
                send_chat_action(
                    &bot_c,
                    &state_c.metrics,
                    chat_id,
                    thread_id,
                    ChatAction::Typing,
                )
                .await;
                let is_search = matches!(request, AnekRequest::Search(_));
                let result = jokes::get_anekdot(
                    state_c.db.pool(),
                    &state_c.http,
                    &state_c.metrics,
                    &state_c.tasks,
                    &state_c.anek_searches,
                    &state_c.anekdot_base_url,
                    request,
                )
                .await;
                let reply = match result {
                    Ok(Some(joke)) => {
                        state_c.outbound.enqueue_collapsible_html(
                            &bot_c,
                            &state_c,
                            chat_id,
                            thread_id,
                            Some(msg_id),
                            jokes::format_anekdot_html(&joke),
                            Some("Анекдот:"),
                            collapse_thresholds(&state_c),
                        );
                        return Ok(());
                    }
                    Ok(None) if is_search => "По этой теме анекдотов не нашлось.",
                    Ok(None) => "Не удалось загрузить анекдот. Попробуйте чуть позже.",
                    Err(err) => {
                        record_span_error(&err);
                        warn!(error_kind = err.kind_str(), "failed to get anekdot");
                        "Не удалось загрузить анекдот. Попробуйте чуть позже."
                    }
                };
                state_c.outbound.enqueue_ephemeral_html(
                    &bot_c,
                    &state_c,
                    chat_id,
                    thread_id,
                    Some(msg_id),
                    reply,
                );
                Ok(())
            });
        }
        BotCommand::AiAnek => {
            let uid = msg
                .from
                .as_ref()
                .map(|u| u.id.0 as i64)
                .unwrap_or(chat_id.0);
            if !jokes::is_llm_configured(&state.cfg.llm) {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Разработчик зажал денег на нейросеть. Пока остается только бесплатный /anek.",
                );
                return Ok(());
            }
            let daily_limit = state.cfg.llm.daily_chat_limit;
            let today = Utc::now().date_naive();
            if daily_limit > 0
                && state.llm_daily_usage.get(&(chat_id.0, today)).unwrap_or(0) >= daily_limit
            {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    format!(
                        "Дневной лимит ИИ-анекдотов в этом чате ({daily_limit}) исчерпан. Попробуйте завтра или используйте /anek."
                    ),
                );
                return Ok(());
            }
            // Check per-user LLM cooldown BEFORE claiming chat command cooldown so a rejected
            // /ia call never pollutes the chat's global cooldown slot.
            if let Some(secs) =
                jokes::llm_cooldown_remaining(&state.llm_cooldowns, &state.cfg.llm, uid)
            {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    format!(
                        "Подождите еще {} перед следующим ИИ-анекдотом. ⏳",
                        format_ru_duration_accusative(secs as i64)
                    ),
                );
                return Ok(());
            }
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            if daily_limit > 0 {
                let mut exceeded = false;
                state
                    .llm_daily_usage
                    .entry((chat_id.0, today))
                    .and_compute_with(|entry| {
                        let current = entry.map_or(0, |e| e.into_value());
                        if current >= daily_limit {
                            exceeded = true;
                            moka::ops::compute::Op::Nop
                        } else {
                            moka::ops::compute::Op::Put(current + 1)
                        }
                    });
                if exceeded {
                    state.outbound.enqueue_ephemeral_html(
                        bot,
                        state,
                        chat_id,
                        thread_id,
                        Some(msg.id),
                        format!(
                            "Дневной лимит ИИ-анекдотов в этом чате ({daily_limit}) исчерпан. Попробуйте завтра или используйте /anek."
                        ),
                    );
                    return Ok(());
                }
            }
            state
                .metrics
                .llm_requests_total
                .fetch_add(1, Ordering::Relaxed);
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_id = msg.id;
            let topic = args.to_owned();
            spawn_heavy_command(state, cmd, chat_id.0, msg_id.0, started, async move {
                let refund_daily_quota = || {
                    if daily_limit > 0 {
                        state_c
                            .llm_daily_usage
                            .entry((chat_id.0, today))
                            .and_compute_with(|entry| match entry {
                                Some(e) if *e.value() > 1 => {
                                    moka::ops::compute::Op::Put(e.into_value() - 1)
                                }
                                Some(_) => moka::ops::compute::Op::Remove,
                                None => moka::ops::compute::Op::Nop,
                            });
                    }
                };
                send_chat_action(
                    &bot_c,
                    &state_c.metrics,
                    chat_id,
                    thread_id,
                    ChatAction::Typing,
                )
                .await;
                match jokes::generate_ai_joke(
                    &state_c.llm_http,
                    &state_c.cfg.llm,
                    &state_c.llm_cooldowns,
                    uid,
                    Some(&topic),
                )
                .await
                {
                    AiJokeOutcome::Joke(j) => {
                        state_c.outbound.enqueue_collapsible_html(
                            &bot_c,
                            &state_c,
                            chat_id,
                            thread_id,
                            Some(msg_id),
                            escape_html(&j).into_owned(),
                            Some("ИИ-анекдот"),
                            collapse_thresholds(&state_c),
                        );
                    }
                    AiJokeOutcome::NotConfigured => {
                        refund_daily_quota();
                        state_c.outbound.enqueue_ephemeral_html(
                            &bot_c,
                            &state_c,
                            chat_id,
                            thread_id,
                            Some(msg_id),
                            "Разработчик зажал денег на нейросеть. Пока остается только бесплатный /anek.",
                        );
                    }
                    AiJokeOutcome::Cooldown(secs) => {
                        refund_daily_quota();
                        state_c.outbound.enqueue_ephemeral_html(
                            &bot_c,
                            &state_c,
                            chat_id,
                            thread_id,
                            Some(msg_id),
                            format!(
                                "Подождите еще {} перед следующим ИИ-анекдотом. ⏳",
                                format_ru_duration_accusative(secs as i64)
                            ),
                        );
                    }
                    AiJokeOutcome::UpstreamError(err) => {
                        refund_daily_quota();
                        state_c
                            .metrics
                            .llm_errors_total
                            .fetch_add(1, Ordering::Relaxed);
                        warn!(target: super::LOG_TARGET, error = %err, "LLM joke request failed");
                        let reply = AI_UPSTREAM_ERROR_REPLIES
                            [rand::rng().random_range(0..AI_UPSTREAM_ERROR_REPLIES.len())];
                        state_c.outbound.enqueue_ephemeral_html(
                            &bot_c,
                            &state_c,
                            chat_id,
                            thread_id,
                            Some(msg_id),
                            reply,
                        );
                    }
                }
                Ok(())
            });
        }
        BotCommand::Gif | BotCommand::Gfi => {
            if !is_group {
                return Ok(());
            }
            if !get_cached_gif_enabled(state, chat_id.0).await? {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Гифки отключены в этом чате.",
                );
                return Ok(());
            }
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            let approved_only = matches!(cmd, BotCommand::Gif);
            let count = parse_batch_count(args);
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_id = msg.id;
            spawn_heavy_command(state, cmd, chat_id.0, msg_id.0, started, async move {
                let pool_scope = (!state_c.cfg.storage.is_global_gif_pool()).then_some(chat_id.0);
                let items =
                    media_pool::fetch_gifs(state_c.db.pool(), pool_scope, approved_only, count)
                        .await?;
                if items.is_empty() {
                    let empty_msg = if approved_only {
                        "Одобренных гифок пока нет. Используйте /gfi и оцените понравившиеся ответом «+»."
                    } else {
                        "Гифок для голосования пока нет. Отправьте пару GIF в чат, чтобы пополнить пул."
                    };
                    state_c.outbound.enqueue_ephemeral_html(
                        &bot_c,
                        &state_c,
                        chat_id,
                        thread_id,
                        Some(msg_id),
                        empty_msg,
                    );
                    return Ok(());
                }
                let batch = items.into_iter().map(|i| (i.id, i.file_id)).collect();
                state_c.outbound.enqueue_media_batch(
                    &bot_c,
                    &state_c,
                    chat_id,
                    thread_id,
                    Some(msg_id),
                    true,
                    batch,
                );
                Ok(())
            });
        }
        BotCommand::GifOff => {
            if !is_group {
                return Ok(());
            }
            if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Управлять гифками могут только администраторы чата.",
                );
                return Ok(());
            }
            let enabled = media_pool::toggle_gif_enabled(state.db.pool(), chat_id.0).await?;
            state.gif_enabled.insert(chat_id.0, enabled);
            let reply = if enabled {
                "Гифки в этом чате снова включены 🎬"
            } else {
                "Гифки в этом чате отключены 🚫"
            };
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                reply,
            );
        }
        BotCommand::Sfi | BotCommand::Sif => {
            if !is_group {
                return Ok(());
            }
            if !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            let frequent = matches!(cmd, BotCommand::Sif);
            let count = parse_batch_count(args);
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_id = msg.id;
            spawn_heavy_command(state, cmd, chat_id.0, msg_id.0, started, async move {
                let pool_scope =
                    (!state_c.cfg.storage.is_global_sticker_pool()).then_some(chat_id.0);
                let items =
                    media_pool::fetch_stickers(state_c.db.pool(), pool_scope, frequent, count)
                        .await?;
                if items.is_empty() {
                    state_c.outbound.enqueue_ephemeral_html(
                        &bot_c,
                        &state_c,
                        chat_id,
                        thread_id,
                        Some(msg_id),
                        "Подходящих стикеров пока нет. Отправляйте стикеры в чат, чтобы пополнить пул.",
                    );
                    return Ok(());
                }
                let batch = items.into_iter().map(|i| (i.id, i.file_id)).collect();
                state_c
                    .outbound
                    .enqueue_media_batch(&bot_c, &state_c, chat_id, thread_id, None, false, batch);
                Ok(())
            });
        }
        BotCommand::Quote => {
            let has_real_reply = msg
                .reply_to_message()
                .filter(|r| !(msg.is_topic_message && Some(r.id.0) == msg.thread_id.map(|t| t.0.0)))
                .is_some();
            if has_real_reply && !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_c = msg.clone();
            let args_c = args.to_owned();
            spawn_heavy_command(state, cmd, chat_id.0, msg.id.0, started, async move {
                if has_real_reply {
                    send_chat_action(
                        &bot_c,
                        &state_c.metrics,
                        chat_id,
                        thread_id,
                        ChatAction::UploadPhoto,
                    )
                    .await;
                }
                handle_quote_command(&bot_c, &state_c, &msg_c, &args_c).await
            });
        }
        BotCommand::QuoteSave => {
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_c = msg.clone();
            let args_c = args.to_owned();
            spawn_heavy_command(state, cmd, chat_id.0, msg.id.0, started, async move {
                if msg_c.reply_to_message().is_some() {
                    send_chat_action(
                        &bot_c,
                        &state_c.metrics,
                        chat_id,
                        thread_id,
                        ChatAction::UploadPhoto,
                    )
                    .await;
                }
                handle_quote_save(&bot_c, &state_c, &msg_c, &args_c).await
            });
        }
        BotCommand::QuoteDelete => {
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_c = msg.clone();
            spawn_heavy_command(state, cmd, chat_id.0, msg.id.0, started, async move {
                handle_quote_delete(&bot_c, &state_c, &msg_c).await
            });
        }
        BotCommand::QuotePack => {
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_c = msg.clone();
            let args_c = args.to_owned();
            spawn_heavy_command(state, cmd, chat_id.0, msg.id.0, started, async move {
                handle_quote_pack_command(&bot_c, &state_c, &msg_c, &args_c).await
            });
        }
        BotCommand::QuotePosition => {
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_c = msg.clone();
            let args_c = args.to_owned();
            spawn_heavy_command(state, cmd, chat_id.0, msg.id.0, started, async move {
                handle_quote_position(&bot_c, &state_c, &msg_c, &args_c).await
            });
        }
        BotCommand::QuoteTop => {
            if is_group && !acquire_command_cooldown(bot, state, msg, cmd).await? {
                return Ok(());
            }
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_c = msg.clone();
            let args_c = args.to_owned();
            spawn_heavy_command(state, cmd, chat_id.0, msg.id.0, started, async move {
                handle_sticker_top_command(&bot_c, &state_c, &msg_c, &args_c).await
            });
        }
        BotCommand::QuoteSettings => {
            let bot_c = bot.clone();
            let state_c = state.clone();
            let msg_c = msg.clone();
            spawn_heavy_command(state, cmd, chat_id.0, msg.id.0, started, async move {
                handle_qsettings_command(&bot_c, &state_c, &msg_c).await
            });
        }
        BotCommand::Cooldown => {
            Box::pin(handle_cooldown_command(bot, state, msg, args)).await?;
        }
        BotCommand::Privacy => {
            handle_privacy_command(bot, state, msg, args).await?;
        }
        BotCommand::ForgetMe => {
            handle_forget_me_command(bot, state, msg).await?;
        }
        BotCommand::Pidor => {
            super::daily_games::handle_daily_roll_command(
                bot,
                state,
                msg,
                cmd,
                crate::features::daily_games::DailyGameKind::Pidor,
                started,
            )
            .await?;
        }
        BotCommand::Human => {
            super::daily_games::handle_daily_roll_command(
                bot,
                state,
                msg,
                cmd,
                crate::features::daily_games::DailyGameKind::Human,
                started,
            )
            .await?;
        }
        BotCommand::Reg => {
            super::daily_games::handle_reg_command(bot, state, msg).await?;
        }
        BotCommand::Unreg => {
            super::daily_games::handle_unreg_command(bot, state, msg).await?;
        }
        BotCommand::PidorStats => {
            super::daily_games::handle_daily_stats_command(
                bot,
                state,
                msg,
                cmd,
                crate::features::daily_games::DailyGameKind::Pidor,
                args,
            )
            .await?;
        }
        BotCommand::HumanStats => {
            super::daily_games::handle_daily_stats_command(
                bot,
                state,
                msg,
                cmd,
                crate::features::daily_games::DailyGameKind::Human,
                args,
            )
            .await?;
        }
        BotCommand::DaySettings => {
            super::daily_games::handle_day_settings_command(bot, state, msg, args).await?;
        }
    }

    Ok(())
}

fn send_private_help(bot: &AppBot, state: &AppState, msg: &Message) {
    state.outbound.enqueue_markup_html(
        bot,
        state,
        msg.chat.id,
        msg.thread_id,
        Some(msg.id),
        state.cfg.messages.private_help.as_str(),
        modules::private_help_keyboard(),
    );
}

async fn handle_cleanup_command(
    bot: &AppBot,
    state: &AppState,
    msg: &Message,
    args: &str,
) -> AppResult<()> {
    let chat_id = msg.chat.id;
    if !(msg.chat.is_group() || msg.chat.is_supergroup()) {
        state.outbound.enqueue_html(
            bot,
            state,
            chat_id,
            None,
            Some(msg.id),
            "Команда /cleanup работает только в группах.",
        );
        return Ok(());
    }

    const USAGE: &str = "Для администраторов: /cleanup 60 задает срок в секундах (от 10 до 3600), /cleanup off выключает, /cleanup reset возвращает значение по умолчанию.";
    let reply = |text| {
        state.outbound.enqueue_ephemeral_html(
            bot,
            state,
            chat_id,
            msg.thread_id,
            Some(msg.id),
            text,
        );
    };
    let settings = state.chat_settings();
    let trimmed = args.trim();
    if !trimmed.is_empty() {
        if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
            reply("Настраивать автоочистку могут только администраторы чата.".to_owned());
            return Ok(());
        }
        let seconds = match trimmed.to_ascii_lowercase().as_str() {
            "off" => Some(0),
            "reset" => None,
            raw => match raw.parse::<i32>() {
                Ok(seconds @ 10..=3600) => Some(seconds),
                _ => {
                    reply(USAGE.to_owned());
                    return Ok(());
                }
            },
        };
        settings.set_auto_cleanup_secs(chat_id.0, seconds).await?;
    }
    let status = match settings.auto_cleanup_secs(chat_id.0).await? {
        0 => "выключена".to_owned(),
        seconds => format!("{seconds} сек"),
    };
    let mut text = format!("Автоочистка служебных сообщений: {status}");
    if trimmed.is_empty() {
        text.push_str(
            "

",
        );
        text.push_str(USAGE);
    }
    reply(text);
    Ok(())
}

pub(super) async fn acquire_command_cooldown(
    bot: &AppBot,
    state: &AppState,
    msg: &Message,
    cmd: BotCommand,
) -> AppResult<bool> {
    let chat_id = msg.chat.id;
    let is_group = is_group_chat(&msg.chat);
    let chat_settings = if is_group {
        Some(get_cached_chat_cooldowns(state, chat_id.0).await?)
    } else {
        None
    };
    let user_id = msg
        .from
        .as_ref()
        .map(|u| u.id.0 as i64)
        .unwrap_or(chat_id.0);
    match state.command_cooldowns.check_and_record(
        &state.cfg.cooldowns,
        chat_settings.as_deref(),
        chat_id.0,
        user_id,
        cmd,
    ) {
        Ok(()) => Ok(true),
        Err(rejection) => {
            Box::pin(handle_cooldown_rejection(bot, state, msg, cmd, rejection)).await?;
            Ok(false)
        }
    }
}

async fn handle_cooldown_rejection(
    bot: &AppBot,
    state: &AppState,
    msg: &Message,
    cmd: BotCommand,
    rejection: CooldownRejection,
) -> AppResult<()> {
    let chat_id = msg.chat.id;
    let thread_id = msg.thread_id;
    if rejection.action == CooldownNoticeAction::ChatAutoDelete {
        // Standalone message with plain name (no reply, no @mention) so nobody is pinged.
        let user_label = msg
            .from
            .as_ref()
            .map(|u| user_display_name(u).replace('@', "＠"))
            .unwrap_or_else(|| "Участник".to_owned());
        let reply = format_chat_cooldown_notice(&user_label, cmd, rejection.hit);
        let remaining_secs = match rejection.hit {
            CooldownHit::User { remaining_secs } | CooldownHit::Global { remaining_secs } => {
                remaining_secs
            }
        };
        let configured_delay = state.cfg.cooldowns.notice_delete_secs;
        if configured_delay > 0 {
            let delay_secs = configured_delay.min(remaining_secs.max(2));
            state.outbound.enqueue_auto_delete_html(
                bot,
                state,
                chat_id,
                thread_id,
                reply,
                Duration::from_secs(delay_secs),
            );
        } else {
            state
                .outbound
                .enqueue_html(bot, state, chat_id, thread_id, None, reply);
        }
    }
    Ok(())
}

async fn handle_cooldown_command(
    bot: &AppBot,
    state: &AppState,
    msg: &Message,
    args: &str,
) -> AppResult<()> {
    let chat_id = msg.chat.id;
    let thread_id = msg.thread_id;
    if !is_group_chat(&msg.chat) {
        state.outbound.enqueue_ephemeral_html(
            bot,
            state,
            chat_id,
            None,
            Some(msg.id),
            "Команда /cooldown работает только в группах.",
        );
        return Ok(());
    }
    let real_reply = msg
        .reply_to_message()
        .filter(|r| !(msg.is_topic_message && Some(r.id.0) == msg.thread_id.map(|t| t.0.0)));
    let (reply_target_kind, replied_user) = match real_reply {
        None => (ReplyTargetKind::None, None),
        Some(r) => match r.from.as_ref().filter(|u| !u.is_bot) {
            Some(user) => (ReplyTargetKind::Human, Some(user)),
            None => (ReplyTargetKind::BotOrChannel, None),
        },
    };
    let action = parse_cooldown_args(args, reply_target_kind);
    match action {
        CooldownCommandAction::Show => {
            if !acquire_command_cooldown(bot, state, msg, BotCommand::Cooldown).await? {
                return Ok(());
            }
            let chat_cd = get_cached_chat_cooldowns(state, chat_id.0).await?;
            let labels = load_cooldown_user_labels(state, &chat_cd).await?;
            let text = format_cooldown_settings(&state.cfg.cooldowns, &chat_cd, &labels, false);
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                text,
            );
        }
        CooldownCommandAction::UnsupportedReplyTarget => {
            if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Настраивать кулдауны могут только администраторы чата.",
                );
                return Ok(());
            }
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                "Нельзя задать или сбросить персональный кулдаун для бота или канала.",
            );
        }
        CooldownCommandAction::InvalidUsage => {
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                "Использование:\n\
                 <code>/cooldown</code> показать текущие кулдауны\n\
                 <code>/cooldown user 15</code> личный кулдаун (0 = выкл, можно 2m / 1h)\n\
                 <code>/cooldown global 5</code> общий кулдаун в чате\n\
                 <code>/cooldown gif 30 10</code> личный и общий для команды (0 0 = выкл)\n\
                 <code>/cooldown @ник 60</code> или <code>/cooldown @ник gif 120</code> персонально для участника (либо ответом <code>/cooldown 60</code>)\n\
                 <code>/cooldown reset [команда|@ник]</code> сбросить к умолчанию",
            );
        }
        edit_action => {
            if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Настраивать кулдауны могут только администраторы чата.",
                );
                return Ok(());
            }
            let resolved_target = match &edit_action {
                CooldownCommandAction::SetTargetUser { target, .. }
                | CooldownCommandAction::ResetTargetUser { target, .. } => {
                    let Some(uid) =
                        resolve_cooldown_target(state, msg, chat_id.0, replied_user, target)
                            .await?
                    else {
                        state.outbound.enqueue_ephemeral_html(
                            bot,
                            state,
                            chat_id,
                            thread_id,
                            Some(msg.id),
                            "Не удалось найти этого участника в текущем чате. Он должен написать хотя бы одно сообщение в этом чате, либо ответьте на его сообщение.",
                        );
                        return Ok(());
                    };
                    Some(uid)
                }
                _ => None,
            };

            let mut user_limit_exceeded = false;
            let updated =
                db_cooldowns::update_chat_cooldowns(state.db.pool(), chat_id.0, |settings| {
                    match &edit_action {
                        CooldownCommandAction::SetUser(secs) => {
                            settings.user_secs = Some(*secs);
                        }
                        CooldownCommandAction::SetGlobal(secs) => {
                            settings.global_secs = Some(*secs);
                        }
                        CooldownCommandAction::SetCommand {
                            cmd: target_cmd,
                            user_secs,
                            global_secs,
                        } => {
                            let entry = settings
                                .commands
                                .entry(target_cmd.metric_name().to_owned())
                                .or_insert_with(CommandCooldownOverride::default);
                            entry.user_secs = Some(*user_secs);
                            if let Some(g) = global_secs {
                                entry.global_secs = Some(*g);
                            }
                        }
                        CooldownCommandAction::SetTargetUser {
                            cmd: target_cmd,
                            secs,
                            ..
                        } => {
                            if let Some(target_uid) = resolved_target {
                                if !settings.users.contains_key(&target_uid)
                                    && settings.users.len() >= MAX_CHAT_USER_COOLDOWN_OVERRIDES
                                {
                                    user_limit_exceeded = true;
                                    return;
                                }
                                let entry = settings.users.entry(target_uid).or_default();
                                match target_cmd {
                                    Some(c) => {
                                        entry.commands.insert(c.metric_name().to_owned(), *secs);
                                    }
                                    None => {
                                        entry.default_secs = Some(*secs);
                                    }
                                }
                            }
                        }
                        CooldownCommandAction::ResetAll => {
                            *settings = Default::default();
                        }
                        CooldownCommandAction::ResetCommand(target_cmd) => {
                            settings.commands.remove(target_cmd.metric_name());
                        }
                        CooldownCommandAction::ResetTargetUser {
                            cmd: target_cmd, ..
                        } => {
                            if let Some(target_uid) = resolved_target {
                                match target_cmd {
                                    Some(c) => {
                                        if let Some(entry) = settings.users.get_mut(&target_uid) {
                                            entry.commands.remove(c.metric_name());
                                            if entry.is_empty() {
                                                settings.users.remove(&target_uid);
                                            }
                                        }
                                    }
                                    None => {
                                        settings.users.remove(&target_uid);
                                    }
                                }
                            }
                        }
                        CooldownCommandAction::Show
                        | CooldownCommandAction::UnsupportedReplyTarget
                        | CooldownCommandAction::InvalidUsage => {}
                    }
                })
                .await?;
            if user_limit_exceeded {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    format!(
                        "Достигнут лимит персональных кулдаунов в этом чате (максимум {MAX_CHAT_USER_COOLDOWN_OVERRIDES}). Сбросьте ненужные через <code>/cooldown reset @ник</code>."
                    ),
                );
                return Ok(());
            }
            state
                .chat_cooldowns
                .insert(chat_id.0, Arc::new(updated.clone()));
            match &edit_action {
                CooldownCommandAction::ResetAll => {
                    state.command_cooldowns.clear_chat(chat_id.0);
                }
                CooldownCommandAction::ResetCommand(target_cmd) => {
                    state
                        .command_cooldowns
                        .clear_command(chat_id.0, *target_cmd);
                }
                CooldownCommandAction::ResetTargetUser {
                    cmd: target_cmd, ..
                } => {
                    if let Some(target_uid) = resolved_target {
                        state
                            .command_cooldowns
                            .clear_user(chat_id.0, target_uid, *target_cmd);
                    }
                }
                _ => {}
            }
            let labels = load_cooldown_user_labels(state, &updated).await?;
            let text = format_cooldown_settings(&state.cfg.cooldowns, &updated, &labels, true);
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                text,
            );
        }
    }
    Ok(())
}

async fn handle_nofuck_pardon_command(
    bot: &AppBot,
    state: &AppState,
    msg: &Message,
    args: &str,
) -> AppResult<()> {
    let chat_id = msg.chat.id;
    let thread_id = msg.thread_id;
    if !is_group_chat(&msg.chat) {
        state.outbound.enqueue_ephemeral_html(
            bot,
            state,
            chat_id,
            None,
            Some(msg.id),
            "Команда /nofuck_pardon работает только в группах.",
        );
        return Ok(());
    }
    if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
        state.outbound.enqueue_ephemeral_html(
            bot,
            state,
            chat_id,
            thread_id,
            Some(msg.id),
            "Отменять сброс вызова «Без мата» могут только администраторы чата.",
        );
        return Ok(());
    }
    let real_reply = msg
        .reply_to_message()
        .filter(|r| !(msg.is_topic_message && Some(r.id.0) == msg.thread_id.map(|t| t.0.0)));
    let replied_user = real_reply.and_then(|r| r.from.as_ref().filter(|u| !u.is_bot));
    let trimmed = args.trim();
    let target = if let Some(first_token) = trimmed.split_whitespace().next() {
        if first_token.starts_with('@') || replied_user.is_none() {
            let cleaned = first_token.trim_start_matches('@');
            if cleaned.is_empty() {
                None
            } else {
                Some(CooldownTargetUser::Username(cleaned.to_owned()))
            }
        } else {
            // Admin replied to a message and added a free-text note (e.g. `/nofuck_pardon ложное`).
            Some(CooldownTargetUser::Replied)
        }
    } else if replied_user.is_some() {
        Some(CooldownTargetUser::Replied)
    } else {
        None
    };

    let Some(target) = target else {
        state.outbound.enqueue_ephemeral_html(
            bot,
            state,
            chat_id,
            thread_id,
            Some(msg.id),
            "Ответьте командой <code>/nofuck_pardon</code> на сообщение участника или укажите <code>/nofuck_pardon @ник</code>, чтобы отменить последний ложный сброс вызова «Без мата».",
        );
        return Ok(());
    };

    let Some(target_uid) =
        resolve_cooldown_target(state, msg, chat_id.0, replied_user, &target).await?
    else {
        state.outbound.enqueue_ephemeral_html(
            bot,
            state,
            chat_id,
            thread_id,
            Some(msg.id),
            "Не удалось найти этого участника в текущем чате. Ответьте на его сообщение или укажите @ник участника, который уже писал в этом чате.",
        );
        return Ok(());
    };

    let target_label = if let Some(u) = replied_user.filter(|u| u.id.0 as i64 == target_uid) {
        user_display_name(u).replace('@', "＠")
    } else {
        archive::get_user(state.db.pool(), target_uid)
            .await?
            .map(|u| u.safe_display_name())
            .unwrap_or_else(|| format!("id:{target_uid}"))
    };

    match nofuck::pardon_last_violation(state.db.pool(), chat_id.0, target_uid, Utc::now()).await? {
        PardonOutcome::Restored {
            restored_secs,
            rule_id,
        } => {
            state.active_nofuck.insert((chat_id.0, target_uid));
            let dur = format_ru_duration(restored_secs);
            let rule_note = rule_id
                .as_deref()
                .map(|r| format!(" (срабатывание: <code>{}</code>)", escape_html(r)))
                .unwrap_or_default();
            state.outbound.enqueue_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                format!(
                    "✅ Сброс вызова «Без мата» для <b>{}</b> отменен.\n\
                     Стрик восстановлен: <b>{}</b>{}.",
                    escape_html(&target_label),
                    escape_html(&dur),
                    rule_note,
                ),
            );
        }
        PardonOutcome::AlreadyActive => {
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                format!(
                    "ℹ️ У <b>{}</b> вызов «Без мата» уже активен.",
                    escape_html(&target_label)
                ),
            );
        }
        PardonOutcome::Expired => {
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                format!(
                    "ℹ️ Для <b>{}</b> окно помилования истекло (сброс можно отменить только в течение 48 часов).",
                    escape_html(&target_label)
                ),
            );
        }
        PardonOutcome::NothingToPardon => {
            state.outbound.enqueue_ephemeral_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                format!(
                    "ℹ️ У <b>{}</b> нет последнего сброса вызова «Без мата», который можно отменить.",
                    escape_html(&target_label)
                ),
            );
        }
    }
    Ok(())
}

async fn handle_privacy_command(
    bot: &AppBot,
    state: &AppState,
    msg: &Message,
    args: &str,
) -> AppResult<()> {
    let chat_id = msg.chat.id;
    let thread_id = msg.thread_id;
    if !is_group_chat(&msg.chat) {
        let retention = if state.cfg.storage.message_text_retention_days > 0 {
            format!(
                "Тексты сообщений автоматически очищаются через {} дн.",
                state.cfg.storage.message_text_retention_days
            )
        } else {
            "Автоочистка текстов по сроку не включена.".to_owned()
        };
        state.outbound.enqueue_html(
            bot,
            state,
            chat_id,
            None,
            Some(msg.id),
            format!(
                "🔒 <b>Приватность данных</b>\n\n\
                 Бот хранит счетчики активности, словарь, репутацию и (если включено в группе) архив текстов сообщений для цитат и пересчета статистики.\n\
                 {retention}\n\n\
                 В любой группе вы можете выполнить /forget_me, чтобы удалить свои сохраненные тексты сообщений в этой группе. Администраторы группы управляют режимом архива через /privacy."
            ),
        );
        return Ok(());
    }

    let trimmed = args.trim();
    if trimmed.is_empty() {
        if !acquire_command_cooldown(bot, state, msg, BotCommand::Privacy).await? {
            return Ok(());
        }
        let privacy = archive::get_chat_privacy(state.db.pool(), chat_id.0).await?;
        let archive_status = if privacy.archive_texts {
            "включен (сохраняются тексты для архива и цитат)"
        } else {
            "выключен (только статистика, тексты сообщений не сохраняются)"
        };
        let leave_status = if privacy.delete_archive_on_leave {
            "включено (тексты очищаются при удалении бота из чата)"
        } else {
            "выключено"
        };
        let retention = if state.cfg.storage.message_text_retention_days > 0 {
            format!("{} дн.", state.cfg.storage.message_text_retention_days)
        } else {
            "бессрочно".to_owned()
        };
        state.outbound.enqueue_ephemeral_html(
            bot,
            state,
            chat_id,
            thread_id,
            Some(msg.id),
            format!(
                "🔒 <b>Приватность этого чата</b>\n\n\
                 • Архив текстов: <b>{archive_status}</b>\n\
                 • Очистка при выходе бота: <b>{leave_status}</b>\n\
                 • Хранение текстов: <b>{retention}</b>\n\n\
                 <b>Команды для участников:</b>\n\
                 <code>/forget_me</code> удалить свои сохраненные тексты в этом чате\n\n\
                 <b>Команды для администраторов:</b>\n\
                 <code>/privacy archive on|off</code> включить или выключить сохранение текстов\n\
                 <code>/privacy delete_on_leave on|off</code> автоочистка архива при выходе бота\n\
                 <code>/privacy purge confirm</code> очистить все сохраненные тексты в этом чате"
            ),
        );
        return Ok(());
    }

    if !is_message_from_chat_admin(bot, &state.metrics, msg).await {
        state.outbound.enqueue_ephemeral_html(
            bot,
            state,
            chat_id,
            thread_id,
            Some(msg.id),
            "Менять настройки приватности могут только администраторы чата.",
        );
        return Ok(());
    }

    let tokens: Vec<String> = trimmed
        .split_whitespace()
        .map(|t| t.to_lowercase())
        .collect();
    let parse_toggle = |v: &str| match v {
        "on" | "1" | "true" | "вкл" | "да" => Some(true),
        "off" | "0" | "false" | "выкл" | "нет" => Some(false),
        _ => None,
    };

    match tokens.as_slice() {
        [sub, val] if matches!(sub.as_str(), "archive" | "архив") => {
            if let Some(enabled) = parse_toggle(val) {
                archive::set_chat_archive_texts(state.db.pool(), chat_id.0, enabled).await?;
                state.archive_texts.insert(chat_id.0, enabled);
                let reply = if enabled {
                    "✅ Сохранение текстов сообщений в архиве включено."
                } else {
                    "✅ Режим только статистики включен: новые тексты сообщений больше не сохраняются в архив (счетчики слов, репутация и вызов «Без мата» продолжают работать)."
                };
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    reply,
                );
                return Ok(());
            }
        }
        [sub, val] if matches!(sub.as_str(), "delete_on_leave" | "leave_delete") => {
            if let Some(enabled) = parse_toggle(val) {
                archive::set_chat_delete_archive_on_leave(state.db.pool(), chat_id.0, enabled)
                    .await?;
                let reply = if enabled {
                    "✅ Автоочистка архива текстов при удалении бота из чата включена."
                } else {
                    "✅ Автоочистка архива текстов при удалении бота из чата выключена."
                };
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    reply,
                );
                return Ok(());
            }
        }
        [sub, confirm]
            if matches!(sub.as_str(), "purge" | "purge_archive")
                && matches!(confirm.as_str(), "confirm" | "подтвердить") =>
        {
            let cleared = archive::redact_chat_texts(state.db.pool(), chat_id.0).await?;
            state.outbound.enqueue_html(
                bot,
                state,
                chat_id,
                thread_id,
                Some(msg.id),
                format!(
                    "✅ Архив текстов этого чата очищен (обезличено сообщений: <b>{cleared}</b>). Счетчики статистики и репутация сохранены."
                ),
            );
            return Ok(());
        }
        _ => {}
    }

    state.outbound.enqueue_ephemeral_html(
        bot,
        state,
        chat_id,
        thread_id,
        Some(msg.id),
        "Использование:\n\
         <code>/privacy</code> показать текущие настройки\n\
         <code>/privacy archive on|off</code> включить или выключить сохранение текстов\n\
         <code>/privacy delete_on_leave on|off</code> очистка текстов при выходе бота\n\
         <code>/privacy purge confirm</code> очистить сохраненные тексты в чате",
    );
    Ok(())
}

async fn handle_forget_me_command(bot: &AppBot, state: &AppState, msg: &Message) -> AppResult<()> {
    let chat_id = msg.chat.id;
    let thread_id = msg.thread_id;
    let Some(user) = msg.from.as_ref() else {
        return Ok(());
    };
    if !is_group_chat(&msg.chat) {
        state.outbound.enqueue_html(
            bot,
            state,
            chat_id,
            None,
            Some(msg.id),
            "Выполните /forget_me внутри группы, чтобы удалить свои сохраненные тексты сообщений именно в ней.",
        );
        return Ok(());
    }
    if !acquire_command_cooldown(bot, state, msg, BotCommand::ForgetMe).await? {
        return Ok(());
    }
    let cleared =
        archive::redact_user_texts_in_chat(state.db.pool(), chat_id.0, user.id.0 as i64).await?;
    let label = user_display_name(user).replace('@', "＠");
    state.outbound.enqueue_html(
        bot,
        state,
        chat_id,
        thread_id,
        Some(msg.id),
        format!(
            "✅ Готово, <b>{}</b>: ваши сохраненные тексты сообщений в этом чате удалены (обработано записей: <b>{cleared}</b>). Персональная статистика, счетчики слов и уже созданные цитаты-стикеры сохранены; сбор новых сообщений не отключается.",
            escape_html(&label)
        ),
    );
    Ok(())
}

async fn resolve_chat_activity_rank(state: &AppState, chat_id: i64) -> AppResult<i64> {
    state.analytics().chat_activity_rank(chat_id).await
}

async fn resolve_cooldown_target(
    state: &AppState,
    msg: &Message,
    chat_id: i64,
    replied_user: Option<&teloxide::types::User>,
    target: &CooldownTargetUser,
) -> AppResult<Option<i64>> {
    match target {
        CooldownTargetUser::Replied => Ok(replied_user.map(|u| u.id.0 as i64)),
        CooldownTargetUser::Username(username) => {
            if let Some(sender) = msg.from.as_ref().filter(|u| !u.is_bot)
                && sender
                    .username
                    .as_deref()
                    .is_some_and(|u| u.eq_ignore_ascii_case(username))
            {
                return Ok(Some(sender.id.0 as i64));
            }
            if let Some(replied) = replied_user.filter(|u| !u.is_bot)
                && replied
                    .username
                    .as_deref()
                    .is_some_and(|u| u.eq_ignore_ascii_case(username))
            {
                return Ok(Some(replied.id.0 as i64));
            }
            Ok(
                archive::find_user_by_username_in_chat(state.db.pool(), chat_id, username)
                    .await?
                    .map(|u| u.user_id),
            )
        }
    }
}

async fn load_cooldown_user_labels(
    state: &AppState,
    settings: &crate::config::ChatCooldownSettings,
) -> AppResult<std::collections::HashMap<i64, String>> {
    if settings.users.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    let mut ids: Vec<i64> = settings.users.keys().copied().collect();
    ids.sort_unstable();
    ids.dedup();
    let users = archive::get_users_map(state.db.pool(), &ids).await?;
    Ok(users
        .into_iter()
        .map(|(uid, row)| (uid, row.display_name().replace('@', "＠")))
        .collect())
}

async fn handle_me_command(bot: &AppBot, state: &AppState, msg: &Message) -> AppResult<()> {
    let chat_id = msg.chat.id;
    let thread_id = msg.thread_id;
    let Some(user) = msg.from.as_ref() else {
        return Ok(());
    };
    if !acquire_command_cooldown(bot, state, msg, BotCommand::Me).await? {
        return Ok(());
    }
    if is_group_chat(&msg.chat) {
        match db_stats::get_user_chat_stats(state.db.pool(), chat_id.0, user.id.0 as i64).await? {
            Some(stat) => {
                let html =
                    format_user_chat_me(&user_display_name(user), &stat, &state.bot_username);
                state
                    .outbound
                    .enqueue_html(bot, state, chat_id, thread_id, Some(msg.id), html);
            }
            None => {
                state.outbound.enqueue_ephemeral_html(
                    bot,
                    state,
                    chat_id,
                    thread_id,
                    Some(msg.id),
                    "Информации о вашей активности в этом чате пока недостаточно. Напишите пару сообщений и попробуйте позже 🕓",
                );
            }
        }
    } else {
        let stat = db_stats::get_user_global_stats(state.db.pool(), user.id.0 as i64).await?;
        let html = format_user_dm_me(&user_display_name(user), &stat);
        state
            .outbound
            .enqueue_html(bot, state, chat_id, None, Some(msg.id), html);
    }
    Ok(())
}

fn collapse_thresholds(state: &AppState) -> CollapseThresholds {
    CollapseThresholds {
        max_chars: state.cfg.telegram.collapse_max_chars,
        max_lines: state.cfg.telegram.collapse_max_lines,
    }
}

pub(super) async fn handle_toxic_nomination(
    bot: &AppBot,
    state: &AppState,
    msg: &Message,
    actor: &teloxide::types::User,
    target: &teloxide::types::User,
) -> AppResult<()> {
    let roll_backfire = {
        let mut rng = rand::rng();
        rng.random_range(0u16..10_000)
    };
    let outcome = toxic::apply_toxic_nomination(
        state.db.pool(),
        msg.chat.id.0,
        actor.id.0 as i64,
        target.id.0 as i64,
        roll_backfire,
        &state.cfg.toxic,
        Utc::now(),
    )
    .await?;
    state
        .metrics
        .toxic_events_total
        .fetch_add(1, Ordering::Relaxed);

    match &outcome {
        toxic::ToxicNominationOutcome::SelfNominated { .. }
        | toxic::ToxicNominationOutcome::Backfired { .. } => {
            state
                .toxic_holders
                .insert(msg.chat.id.0, Some(actor.id.0 as i64));
        }
        toxic::ToxicNominationOutcome::Assigned { target_id }
        | toxic::ToxicNominationOutcome::Stolen { target_id, .. }
        | toxic::ToxicNominationOutcome::TargetIsAlreadyToxic { target_id } => {
            state.toxic_holders.insert(msg.chat.id.0, Some(*target_id));
        }
        toxic::ToxicNominationOutcome::ActorIsAlreadyToxic => {
            state
                .toxic_holders
                .insert(msg.chat.id.0, Some(actor.id.0 as i64));
        }
        toxic::ToxicNominationOutcome::Cooldown { .. } => {}
    }

    let prev_mention = match &outcome {
        toxic::ToxicNominationOutcome::Stolen { prev_toxic_id, .. } => {
            archive::get_user(state.db.pool(), *prev_toxic_id)
                .await?
                .map(|u| u.safe_display_name())
        }
        _ => None,
    };

    let reply = format_nomination_outcome(
        &user_display_name(actor),
        &user_display_name(target),
        prev_mention.as_deref(),
        &outcome,
    );
    let kind = match outcome {
        toxic::ToxicNominationOutcome::ActorIsAlreadyToxic
        | toxic::ToxicNominationOutcome::TargetIsAlreadyToxic { .. }
        | toxic::ToxicNominationOutcome::Cooldown { .. } => EventNotice::ToxicRejected,
        _ => EventNotice::Toxic,
    };
    state.outbound.enqueue_event_notice(
        bot,
        state,
        msg.chat.id,
        msg.thread_id,
        Some(msg.id),
        kind,
        reply,
    );
    Ok(())
}
