mod commands;
mod daily_games;
mod ingest;
mod lifecycle;

pub use ingest::{
    handle_edited_message, handle_message, handle_message_reaction, handle_message_reaction_count,
};
pub(crate) use lifecycle::handle_chat_migration;
pub use lifecycle::{PendingBotMembership, handle_my_chat_member};

use std::sync::Arc;
use std::time::Instant;

use futures_util::FutureExt;
use teloxide::prelude::*;
use tracing::instrument::WithSubscriber;
use tracing::{Instrument, Span, error, field, info_span, warn};

use crate::bot::commands::BotCommand;
use crate::bot::quote_handler::{
    handle_qpack_callback, handle_qsettings_callback, handle_qtop_callback,
};
use crate::bot::telegram::{chat_type_str, is_forum_chat};
use crate::bot::{AppBot, AppState, modules};
use crate::config::ChatCooldownSettings;
use crate::db::rep::ChatRepTriggers;
use crate::error::{AppError, AppResult};
use crate::observability::{HandlerKind, UpdateKind, record_span_error};

// Keep tracing filters on the original module target.
const LOG_TARGET: &str = module_path!();

pub async fn handle_callback_query(
    bot: AppBot,
    q: CallbackQuery,
    state: AppState,
) -> ResponseResult<()> {
    state.metrics.record_poll_ok();
    state.metrics.record_update(UpdateKind::CallbackQuery);
    let span = update_span("callback_query", q.regular_message().map(|msg| &msg.chat));
    async {
        let data = q.data.as_deref().unwrap_or("");
        let res = if data.starts_with("h1:") {
            modules::handle_help_callback(&bot, &state, &q).await
        } else if data.starts_with("qpack:") {
            handle_qpack_callback(&bot, &state, &q).await
        } else if data.starts_with("qtop:") {
            handle_qtop_callback(&bot, &state, &q).await
        } else if data.starts_with("daystats:") {
            daily_games::handle_daystats_callback(&bot, &state, &q).await
        } else {
            handle_qsettings_callback(&bot, &state, &q).await
        };
        if let Err(err) = res {
            record_span_error(&err);
            state
                .metrics
                .record_handler_error(HandlerKind::CallbackQuery, &err);
            warn!(error = %err, "error handling callback query");
        }
        Ok(())
    }
    .instrument(span)
    .await
}

fn update_span(kind: &'static str, chat: Option<&teloxide::types::Chat>) -> Span {
    info_span!(
        "tg.update",
        otel.kind = "server",
        telegram.update_kind = kind,
        telegram.chat_type = chat.map_or("unknown", chat_type_str),
        telegram.is_forum = chat.is_some_and(is_forum_chat),
        error.kind = field::Empty,
    )
}

fn spawn_heavy_command<F>(
    state: &AppState,
    cmd: BotCommand,
    chat_id: i64,
    msg_id: i32,
    started: &mut Option<Instant>,
    fut: F,
) where
    F: std::future::Future<Output = AppResult<()>> + Send + 'static,
{
    let span = Span::current();
    span.record("slovobot.offloaded", true);
    let started = started
        .take()
        .expect("a command dispatches at most one future");
    let metrics = Arc::clone(&state.metrics);
    state.command_tasks.spawn(
        async move {
            async move {
                let result = match std::panic::AssertUnwindSafe(fut).catch_unwind().await {
                    Ok(res) => res,
                    Err(_) => {
                        error!(
                            chat_id,
                            msg_id,
                            command = cmd.metric_name(),
                            "offloaded command task panicked; isolated from process"
                        );
                        Err(AppError::Other(anyhow::anyhow!(
                            "offloaded command panicked"
                        )))
                    }
                };
                metrics.record_command_duration_for(cmd, started.elapsed().as_millis() as u64);
                if let Err(err) = result {
                    record_span_error(&err);
                    metrics.record_handler_error(HandlerKind::OffloadedCommand, &err);
                    warn!(error = %err, chat_id, msg_id, "error handling offloaded command");
                }
            }
            .instrument(span)
            .await;
        }
        .with_current_subscriber(),
    );
}

async fn get_cached_rep_triggers(
    state: &AppState,
    chat_id: i64,
) -> AppResult<Arc<ChatRepTriggers>> {
    state.reputation().triggers(chat_id).await
}

async fn get_cached_rating_enabled(state: &AppState, chat_id: i64) -> AppResult<bool> {
    state.reputation().notifications_enabled(chat_id).await
}

async fn get_cached_gif_enabled(state: &AppState, chat_id: i64) -> AppResult<bool> {
    state.chat_settings().gif_enabled(chat_id).await
}

async fn get_cached_chat_cooldowns(
    state: &AppState,
    chat_id: i64,
) -> AppResult<Arc<ChatCooldownSettings>> {
    state.chat_settings().chat_cooldowns(chat_id).await
}

async fn get_cached_archive_texts(state: &AppState, chat_id: i64) -> AppResult<bool> {
    state.chat_settings().archive_texts_enabled(chat_id).await
}

fn user_display_name(u: &teloxide::types::User) -> String {
    let base = match &u.last_name {
        Some(l) if !l.trim().is_empty() => format!("{} {}", u.first_name, l),
        _ => u.first_name.clone(),
    };
    let clean = if !base.trim().is_empty() {
        base
    } else if let Some(un) = u.username.as_deref().filter(|un| !un.trim().is_empty()) {
        un.to_owned()
    } else {
        format!("id:{}", u.id.0)
    };
    clean.replace('@', "＠")
}

#[cfg(test)]
mod tests {
    use super::user_display_name;
    use teloxide::types::{User, UserId};

    #[test]
    fn user_display_name_neutralizes_at_mentions() {
        let user = User {
            id: UserId(77),
            is_bot: false,
            first_name: "@channel".to_owned(),
            last_name: Some("via @admin".to_owned()),
            username: Some("handle".to_owned()),
            language_code: None,
            is_premium: false,
            added_to_attachment_menu: false,
        };
        let rendered = user_display_name(&user);
        assert_eq!(rendered, "＠channel via ＠admin");
        assert!(!rendered.contains('@'));
    }
}
