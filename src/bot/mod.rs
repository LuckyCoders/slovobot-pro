pub mod commands;
pub mod cooldowns;
mod gif_cleanup;
pub mod handlers;
pub mod modules;
pub mod outbound;
pub mod quote_handler;
pub mod releases;
pub mod services;
pub mod telegram;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use dashmap::{DashMap, DashSet};
use moka::sync::Cache as SyncCache;
use teloxide::Bot;
use teloxide::adaptors::Throttle;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::config::{AppConfig, ChatCooldownSettings};
use crate::db::Database;
use crate::db::rep::ChatRepTriggers;
use crate::features::jokes::AnekSearchEntry;
use crate::observability::{Metrics, RuntimeSnapshot};
use crate::render::QuoteRenderer;
use crate::render::assets::AssetCache;
pub use gif_cleanup::GifCleanup;
pub use outbound::{
    DEFAULT_BACKGROUND_TTL, DEFAULT_INTERACTIVE_TTL, OutboundJob, OutboundPriority, OutboundSender,
};

/// Globally rate-limited Telegram Bot API handle (protects against HTTP 429 flood-wait).
pub type AppBot = Throttle<Bot>;

#[derive(Clone, PartialEq, Eq)]
pub struct ChatMeta {
    pub chat_type: &'static str,
    pub title: Option<String>,
    pub username: Option<String>,
    pub is_forum: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct UserMeta {
    pub username: Option<String>,
    pub first_name: String,
    pub last_name: Option<String>,
    pub is_bot: bool,
}

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<AppConfig>,
    pub db: Database,
    pub http: reqwest::Client,
    pub llm_http: reqwest::Client,
    pub renderer: QuoteRenderer,
    pub assets: AssetCache,
    pub metrics: Arc<Metrics>,
    pub outbound: OutboundSender,
    pub bot_username: Arc<String>,
    pub bot_user_id: i64,
    pub anekdot_base_url: Arc<str>,
    pub anek_searches: SyncCache<String, Arc<AnekSearchEntry>>,
    pub llm_cooldowns: SyncCache<i64, Instant>,
    pub llm_daily_usage: SyncCache<(i64, NaiveDate), u32>,
    pub command_cooldowns: cooldowns::CommandCooldowns,
    pub dm_forward_batches: Arc<DashMap<(i64, i64), quote_handler::PendingForwardBatch>>,
    /// Dedicated tracker for offloaded heavy commands so shutdown drains them before `outbound.drain()`.
    pub command_tasks: TaskTracker,
    /// Tracker for shutdown-cancelled background timers (auto-delete, GIF cleanup, release announcer).
    pub tasks: TaskTracker,
    pub shutdown: CancellationToken,
    pub active_nofuck: Arc<DashSet<(i64, i64)>>,
    pub daily_rolls_in_progress: Arc<DashSet<(i64, &'static str)>>,
    pub daily_suspense_delay: Duration,
    pub help_debounce: SyncCache<(i64, i32), Instant>,
    pub active_help_hubs: Arc<DashMap<i64, i32>>,
    pub auto_cleanup_secs: SyncCache<i64, u64>,
    pub daystats_debounce: SyncCache<(i64, i32, &'static str), Instant>,
    pub pending_bot_memberships: Arc<DashMap<i64, handlers::PendingBotMembership>>,
    pub known_chats: SyncCache<i64, ChatMeta>,
    pub known_users: SyncCache<i64, UserMeta>,
    pub archive_texts: SyncCache<i64, bool>,
    pub rep_triggers: SyncCache<i64, Arc<ChatRepTriggers>>,
    pub chat_cooldowns: SyncCache<i64, Arc<ChatCooldownSettings>>,
    pub rating_enabled: SyncCache<i64, bool>,
    pub gif_enabled: SyncCache<i64, bool>,
    pub gif_cleanup: GifCleanup,
    pub toxic_holders: SyncCache<i64, Option<i64>>,
    pub chat_ranks: SyncCache<i64, i64>,
    pub chat_ranks_table: SyncCache<u8, Arc<HashMap<i64, i64>>>,
    pub pack_locks: Arc<DashMap<i64, Arc<Mutex<()>>>>,
    pub pending_pack_creations: SyncCache<String, quote_handler::PendingPackCreation>,
    pub pending_pack_imports: SyncCache<String, quote_handler::PendingPackImport>,
}

impl AppState {
    pub fn chat_settings(&self) -> services::ChatSettingsService<'_> {
        services::ChatSettingsService::new(self)
    }

    pub fn analytics(&self) -> services::AnalyticsService<'_> {
        services::AnalyticsService::new(self)
    }

    pub fn quotes(&self) -> services::QuoteService<'_> {
        services::QuoteService::new(self)
    }

    pub fn reputation(&self) -> services::ReputationService<'_> {
        services::ReputationService::new(self)
    }

    pub fn runtime_snapshot(&self) -> RuntimeSnapshot {
        RuntimeSnapshot {
            in_flight_tasks: self.command_tasks.len() + self.tasks.len(),
            outbound_queue_depth: self.outbound.queue_depth(),
            dm_batches_pending: self.dm_forward_batches.len(),
            active_nofuck_participants: self.active_nofuck.len(),
            known_chats: self.known_chats.entry_count() as usize,
            known_users: self.known_users.entry_count() as usize,
            rep_triggers: self.rep_triggers.entry_count() as usize,
            chat_cooldowns: self.chat_cooldowns.entry_count() as usize,
            rating_enabled: self.rating_enabled.entry_count() as usize,
            gif_enabled: self.gif_enabled.entry_count() as usize,
            toxic_holders: self.toxic_holders.entry_count() as usize,
            chat_ranks: self.chat_ranks.entry_count() as usize,
            anek_searches: self.anek_searches.entry_count() as usize,
            llm_cooldowns: self.llm_cooldowns.entry_count() as usize,
            command_user_cooldowns: self.command_cooldowns.user_entry_count(),
            command_global_cooldowns: self.command_cooldowns.global_entry_count(),
            pending_pack_creations: self.pending_pack_creations.entry_count() as usize,
            pending_pack_imports: self.pending_pack_imports.entry_count() as usize,
            ram_images: self.assets.ram_cache_entries(),
            ram_image_cache_bytes: self.assets.ram_cache_weighted_bytes(),
        }
    }
}
