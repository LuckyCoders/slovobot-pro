use std::fmt::Write as _;
use std::time::{Duration, Instant};

use moka::ops::compute::Op;
use serde::Serialize;
use teloxide::payloads::{AnswerCallbackQuerySetters, EditMessageTextSetters};
use teloxide::prelude::*;
use teloxide::types::{
    BotCommand as TgBotCommand, InlineKeyboardButton, InlineKeyboardButtonKind,
    InlineKeyboardMarkup, LinkPreviewOptions, MessageId, ParseMode, ThreadId,
};

use crate::bot::commands::BotCommand;
use crate::bot::telegram::{
    is_chat_admin, refresh_notice_cleanup, replace_event_notice,
    schedule_interactive_panel_cleanup, spawn_message_cleanup,
};
use crate::bot::{AppBot, AppState};
use crate::error::AppResult;

const PROJECT_SITE: &str = "https://websanya.github.io/slovobot-pro/ru/";
const HELP_DEBOUNCE: Duration = Duration::from_millis(600);
const HELP_NOTICE_KIND: &str = "help_hub";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureModule {
    Stats,
    Reputation,
    Quotes,
    Daily,
    Challenges,
    Fun,
    Core,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpPage {
    Hub,
    Stats,
    Reputation,
    Quotes,
    Daily,
    Challenges,
    Fun,
    Privacy,
    AdminHub,
    AdminPriv,
    AdminGames,
    AdminPacks,
    All,
}

impl HelpPage {
    pub fn from_arg(arg: &str) -> Option<Self> {
        match arg.trim().to_ascii_lowercase().as_str() {
            "stats" => Some(Self::Stats),
            "reputation" | "rep" => Some(Self::Reputation),
            "quotes" | "q" => Some(Self::Quotes),
            "daily" | "pidor" => Some(Self::Daily),
            "challenges" | "toxic" => Some(Self::Challenges),
            "fun" | "anek" => Some(Self::Fun),
            "privacy" => Some(Self::Privacy),
            "admin" | "service" => Some(Self::AdminHub),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    const fn view(self) -> &'static str {
        match self {
            Self::Hub => "hub",
            Self::Stats => "stats",
            Self::Reputation => "reputation",
            Self::Quotes => "quotes",
            Self::Daily => "daily",
            Self::Challenges => "challenges",
            Self::Fun => "fun",
            Self::Privacy => "privacy",
            Self::AdminHub => "adm",
            Self::AdminPriv => "adm_priv",
            Self::AdminGames => "adm_gam",
            Self::AdminPacks => "adm_pck",
            Self::All => "all",
        }
    }

    pub const fn requires_admin(self) -> bool {
        matches!(
            self,
            Self::AdminHub | Self::AdminPriv | Self::AdminGames | Self::AdminPacks
        )
    }
}

struct Module {
    feature: FeatureModule,
    page: HelpPage,
    id: &'static str,
    icon: &'static str,
    title_ru: &'static str,
    title_en: &'static str,
    short_ru: &'static str,
    short_en: &'static str,
    help: &'static str,
}

impl Module {
    fn toggleable(&self) -> bool {
        self.feature != FeatureModule::Core
    }

    fn commands(&self) -> impl Iterator<Item = BotCommand> + '_ {
        BotCommand::ALL
            .into_iter()
            .filter(|cmd| cmd.feature_module() == self.feature)
    }
}

const MODULES: &[Module] = &[
    Module {
        feature: FeatureModule::Stats,
        page: HelpPage::Stats,
        id: "stats",
        icon: "📊",
        title_ru: "Статистика",
        title_en: "Stats",
        short_ru: "/stat, /me и /top показывают активность и частые слова.",
        short_en: "Chat activity, personal stats and frequent words.",
        help: "/stat покажет активность чата.\n/me покажет вашу активность.\n/top выведет частые слова чата.\n\nВ личке попробуйте /me для сводки по общим чатам.",
    },
    Module {
        feature: FeatureModule::Reputation,
        page: HelpPage::Reputation,
        id: "reputation",
        icon: "👍",
        title_ru: "Репутация",
        title_en: "Reputation",
        short_ru: "Оценки сообщений, реакции и рейтинг участников.",
        short_en: "Message votes, reactions and member rankings.",
        help: "/rating покажет рейтинг.\n/rating_commands покажет слова и реакции для оценок.\n/rating_switch переключает уведомления (для админов).\n\nОтветьте на сообщение «+», «-» или «3/10».",
    },
    Module {
        feature: FeatureModule::Quotes,
        page: HelpPage::Quotes,
        id: "quotes",
        icon: "🖼",
        title_ru: "Цитаты и стикеры",
        title_en: "Quotes & Stickers",
        short_ru: "Цитаты из сообщений, стикеры и паки чата.",
        short_en: "Quote cards, stickers and chat sticker packs.",
        help: "/q сделает цитату из сообщения.\n/qtop покажет частые стикеры.\n/qsettings и /qpack откроют настройки (для админов).\n\nОтветьте /q на сообщение. Попробуйте /q 3 для трех сообщений или /q s для Stories.",
    },
    Module {
        feature: FeatureModule::Daily,
        page: HelpPage::Daily,
        id: "daily",
        icon: "🌈",
        title_ru: "Игры дня",
        title_en: "Daily Games",
        short_ru: "Ежедневные розыгрыши и рекорды участников.",
        short_en: "Daily draws and player records.",
        help: "/reg добавит вас в список участников, /unreg уберет.\n/pidor и /human запустят розыгрыш.\n/pidor_stats и /human_stats покажут результаты.\n\nНапример, /human_stats month покажет итоги месяца.",
    },
    Module {
        feature: FeatureModule::Challenges,
        page: HelpPage::Challenges,
        id: "challenges",
        icon: "🔥",
        title_ru: "Челленджи",
        title_en: "Challenges",
        short_ru: "Корона токсика и серии «Без мата».",
        short_en: "The toxic crown and swear-free streaks.",
        help: "/toxic покажет, у кого корона.\n/nofuck_challenge запустит серию «Без мата» или покажет результат.\n/nofuck_hardcore и /nofuck_pardon доступны админам.\n\nОтветьте «Токсик» на сообщение, чтобы передать корону.",
    },
    Module {
        feature: FeatureModule::Fun,
        page: HelpPage::Fun,
        id: "fun",
        icon: "😂",
        title_ru: "Анекдоты и мемы",
        title_en: "Jokes & Memes",
        short_ru: "Анекдоты, гифки и стикеры для голосования.",
        short_en: "Jokes, GIFs and stickers to vote on.",
        help: "/anek пришлет анекдот, /ia сочинит его с нейросетью, если она подключена.\n/gif пришлет одобренную гифку, /gfi предложит гифку на оценку.\n/sfi и /sif покажут стикеры чата.\n\nПопробуйте /anek fresh или /gfi 3.",
    },
    Module {
        feature: FeatureModule::Core,
        page: HelpPage::Privacy,
        id: "core",
        icon: "⚙️",
        title_ru: "Бот и приватность",
        title_en: "Bot & Privacy",
        short_ru: "Справка, настройки данных, автоочистка и релизы.",
        short_en: "Help, data settings, auto-cleanup and releases.",
        help: "/privacy покажет, хранит ли чат тексты.\n/forget_me удалит ваши сохраненные тексты в этом чате.\n/about снова покажет приветствие.\n\nНапример, админ может отключить архив текстов через /privacy archive off.",
    },
];

pub fn render_group_welcome(
    chat_id: i64,
    bot_is_admin: bool,
    version: &str,
) -> (String, InlineKeyboardMarkup) {
    let summary = MODULES
        .iter()
        .filter(|module| module.toggleable())
        .map(|module| format!("{} {}", module.icon, module.title_ru))
        .collect::<Vec<_>>()
        .join(" · ");
    let mut text = format!(
        "👋 <b>Я Словобот.</b> v{version}\n\n/stat статистика · /q цитата · «+» репутация\nОтветьте /q или «+» на сообщение.\n\n{summary}"
    );
    if !bot_is_admin {
        text.push_str("\n\n⚠️ Дайте права администратора, чтобы я видел все сообщения и реакции.");
    }
    text.push_str("\n\nДанные чата: /privacy. Удалить свои тексты: /forget_me.");
    let markup = InlineKeyboardMarkup::new([[
        InlineKeyboardButton::callback("📚 Что я умею", callback_data(chat_id, "open", 0)),
        site_button("🌐 Сайт проекта", ""),
    ]]);
    (text, markup)
}

pub fn private_help_keyboard() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new([[
        InlineKeyboardButton::url(
            "➕ Добавить в группу",
            "https://t.me/slovobot_pro_bot?startgroup=landing&admin=delete_messages"
                .parse()
                .expect("valid Telegram deep link"),
        ),
        site_button("🌐 Сайт проекта", ""),
    ]])
}

fn callback_data(chat_id: i64, view: &str, owner_uid: u64) -> String {
    format!("h1:{chat_id}:{view}:{owner_uid}")
}

fn site_button(label: &str, fragment: &str) -> InlineKeyboardButton {
    InlineKeyboardButton::url(
        label,
        format!("{PROJECT_SITE}{fragment}")
            .parse()
            .expect("valid project URL"),
    )
}

pub fn render_help_page(
    chat_id: i64,
    owner_uid: u64,
    page: HelpPage,
) -> (String, InlineKeyboardMarkup) {
    let button = |label, target: HelpPage| {
        InlineKeyboardButton::callback(label, callback_data(chat_id, target.view(), owner_uid))
    };
    let back = || vec![button("← Все модули", HelpPage::Hub)];
    let (text, rows) = match page {
        HelpPage::Hub => {
            let modules: Vec<_> = MODULES.iter().filter(|module| module.toggleable()).collect();
            let mut text = String::from("<b>Команды группы</b>\n\n");
            for module in &modules {
                writeln!(text, "{} <b>{}</b> · {}", module.icon, module.title_ru, module.short_ru)
                    .expect("writing to a string");
            }
            text.push_str("\n/service откроет настройки для администраторов.");
            let mut rows = modules.chunks(2).map(|pair| {
                pair.iter().map(|module| InlineKeyboardButton::callback(
                    format!("{} {}", module.icon, module.title_ru),
                    callback_data(chat_id, module.page.view(), owner_uid),
                )).collect()
            }).collect::<Vec<Vec<_>>>();
            rows.push(vec![button("🔒 Приватность", HelpPage::Privacy), button("⚙️ Админам", HelpPage::AdminHub)]);
            rows.push(vec![site_button("🌐 Подробно на сайте", "#modules")]);
            (text, rows)
        }
        HelpPage::AdminHub => (
            "<b>Служебные команды</b>\n\nНастройки архива, релизов, игр и стикерпаков.\n/privacy покажет состояние архива, /cleanup время показа служебных сообщений.".to_owned(),
            vec![
                vec![button("🔒 Приватность и релизы", HelpPage::AdminPriv)],
                vec![button("🎛 Игры, карма и медиа", HelpPage::AdminGames)],
                vec![button("📦 Стикерпаки и цитаты", HelpPage::AdminPacks)],
                back(),
            ],
        ),
        HelpPage::AdminPriv | HelpPage::AdminGames | HelpPage::AdminPacks => {
            let text = match page {
                HelpPage::AdminPriv => "<b>🔒 Приватность и релизы</b>\n\n/privacy управляет архивом.\n/cooldown настраивает частоту команд.\n/cleanup 60 удаляет служебные ответы через минуту.\n/changelog показывает релизы, /changelog_status состояние рассылки, /changelog_post переключает ее.",
                HelpPage::AdminGames => "<b>🎛 Игры, карма и медиа</b>\n\n/day_settings настраивает игры дня.\n/rating_commands меняет слова и реакции для оценок, /rating_switch переключает уведомления.\n/gif_off переключает гифки.\n/nofuck_hardcore переключает хардкор-режим, /nofuck_pardon отменяет ложный сброс.",
                HelpPage::AdminPacks => "<b>📦 Стикерпаки и цитаты</b>\n\n/qsettings настраивает цитаты, /qpack открывает управление паками.\nОтветьте /qs на стикер или фото, чтобы сохранить, /qd чтобы удалить, или /qpos 3 чтобы переместить на третье место.",
                _ => unreachable!(),
            };
            (text.to_owned(), vec![vec![button("← Админам", HelpPage::AdminHub)], back()])
        }
        HelpPage::All => {
            let mut text = String::from("<b>Все команды группы</b>");
            for module in MODULES {
                let commands = module.commands().map(|cmd| format!("/{}", cmd.metric_name()))
                    .collect::<Vec<_>>().join(" · ");
                write!(text, "\n\n{} <b>{}</b>\n{commands}", module.icon, module.title_ru)
                    .expect("writing to a string");
            }
            (text, vec![back()])
        }
        HelpPage::Stats | HelpPage::Reputation | HelpPage::Quotes | HelpPage::Daily
        | HelpPage::Challenges | HelpPage::Fun | HelpPage::Privacy => {
            let module = MODULES.iter().find(|module| module.page == page).expect("registered help page");
            let text = format!("{} <b>{}</b>\n\n{}", module.icon, module.title_ru, module.help);
            (text, vec![back(), vec![site_button("🌐 На сайте", &format!("#{}", module.id))]])
        }
    };
    (text, InlineKeyboardMarkup::new(rows))
}

pub fn enqueue_help_page(
    bot: &AppBot,
    state: &AppState,
    chat_id: ChatId,
    thread_id: Option<ThreadId>,
    reply_to: Option<MessageId>,
    owner_uid: u64,
    page: HelpPage,
) {
    let (text, markup) = render_help_page(chat_id.0, owner_uid, page);
    state
        .outbound
        .enqueue_help_hub(bot, state, chat_id, thread_id, reply_to, text, markup);
}

pub(super) async fn track_help_hub(
    bot: &AppBot,
    state: &AppState,
    sent: &Message,
) -> AppResult<()> {
    if !(sent.chat.is_group() || sent.chat.is_supergroup()) || sent.id.0 <= 0 {
        return Ok(());
    }
    if let Some(previous) =
        replace_event_notice(state.db.pool(), sent.chat.id, 1, HELP_NOTICE_KIND, sent.id).await?
    {
        spawn_message_cleanup(bot, state, sent.chat.id, previous, Duration::ZERO);
        if previous == sent.id {
            return Ok(());
        }
    }
    state.active_help_hubs.insert(sent.chat.id.0, sent.id.0);
    schedule_interactive_panel_cleanup(bot, state, sent).await
}

fn is_help_panel_message(msg: &Message, data: &str) -> bool {
    msg.reply_markup().is_some_and(|markup| {
        markup.inline_keyboard.iter().flatten().any(|button| {
            matches!(&button.kind, InlineKeyboardButtonKind::CallbackData(value) if value == data)
        })
    })
}

pub async fn handle_help_callback(
    bot: &AppBot,
    state: &AppState,
    q: &CallbackQuery,
) -> AppResult<()> {
    let data = q.data.as_deref().unwrap_or("");
    let mut parts = data.split(':');
    let (Some("h1"), Some(chat), Some(view), Some(owner), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        bot.answer_callback_query(q.id.clone()).await?;
        return Ok(());
    };
    let (Ok(chat_id), Ok(owner_uid), Some(msg)) = (
        chat.parse::<i64>(),
        owner.parse::<u64>(),
        q.regular_message(),
    ) else {
        bot.answer_callback_query(q.id.clone()).await?;
        return Ok(());
    };
    if msg.chat.id.0 != chat_id
        || chat_id >= 0
        || !(msg.chat.is_group() || msg.chat.is_supergroup())
        || !msg
            .from
            .as_ref()
            .is_some_and(|user| user.is_bot && user.id.0 as i64 == state.bot_user_id)
        || !is_help_panel_message(msg, data)
    {
        bot.answer_callback_query(q.id.clone())
            .text("Эта кнопка не относится к этому меню.")
            .show_alert(true)
            .await?;
        return Ok(());
    }

    if view == "open" && owner_uid == 0 {
        if allow_help_interaction(state, msg) {
            enqueue_help_page(
                bot,
                state,
                msg.chat.id,
                msg.thread_id,
                None,
                q.from.id.0,
                HelpPage::Hub,
            );
        }
        bot.answer_callback_query(q.id.clone()).await?;
        return Ok(());
    }

    let page = match view {
        "hub" => HelpPage::Hub,
        "adm" => HelpPage::AdminHub,
        "adm_priv" => HelpPage::AdminPriv,
        "adm_gam" => HelpPage::AdminGames,
        "adm_pck" => HelpPage::AdminPacks,
        view => match HelpPage::from_arg(view).filter(|page| page.view() == view) {
            Some(page) => page,
            None => {
                bot.answer_callback_query(q.id.clone()).await?;
                return Ok(());
            }
        },
    };
    let needs_admin = page.requires_admin();
    let is_owner = owner_uid == 0 || q.from.id.0 == owner_uid;
    if (needs_admin || !is_owner)
        && !is_chat_admin(bot, &state.metrics, msg.chat.id, q.from.id).await
    {
        let answer = bot.answer_callback_query(q.id.clone());
        if needs_admin {
            answer
                .text("Только для администраторов чата")
                .show_alert(true)
                .await?;
        } else {
            answer
                .text("Это меню открыл другой участник. Откройте свое командой /commands")
                .await?;
        }
        return Ok(());
    }

    let replaced = state
        .active_help_hubs
        .get(&chat_id)
        .is_some_and(|active| *active != msg.id.0);
    let ready = if replaced || !allow_help_interaction(state, msg) {
        Ok(false)
    } else {
        refresh_notice_cleanup(bot, state, msg.chat.id, msg.id, HELP_NOTICE_KIND).await
    };
    bot.answer_callback_query(q.id.clone()).await?;
    if !ready? {
        return Ok(());
    }
    let (text, markup) = render_help_page(chat_id, owner_uid, page);
    let result = bot
        .edit_message_text(msg.chat.id, msg.id, text)
        .parse_mode(ParseMode::Html)
        .link_preview_options(LinkPreviewOptions {
            is_disabled: true,
            url: None,
            prefer_small_media: false,
            prefer_large_media: false,
            show_above_text: false,
        })
        .reply_markup(markup)
        .await;
    match result {
        Ok(_) | Err(teloxide::RequestError::Api(teloxide::ApiError::MessageNotModified)) => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn allow_help_interaction(state: &AppState, msg: &Message) -> bool {
    let now = Instant::now();
    let mut allowed = false;
    state
        .help_debounce
        .entry((msg.chat.id.0, msg.id.0))
        .and_compute_with(|entry| {
            if entry
                .is_some_and(|entry| now.saturating_duration_since(*entry.value()) < HELP_DEBOUNCE)
            {
                return Op::Nop;
            }
            allowed = true;
            Op::Put(now)
        });
    allowed
}

pub fn scoped_commands(
    llm_configured: bool,
) -> (Vec<TgBotCommand>, Vec<TgBotCommand>, Vec<TgBotCommand>) {
    use BotCommand::*;
    let command = |cmd: BotCommand, description| TgBotCommand::new(cmd.metric_name(), description);
    let group = vec![
        command(Commands, "Список команд"),
        command(About, "О боте"),
        command(Stat, "Статистика чата"),
        command(Me, "Моя активность и слова"),
        command(Quote, "Сделать цитату"),
        command(Rating, "Рейтинг репутации"),
        command(Anek, "Анекдот"),
    ];
    let mut admin = group.clone();
    admin.extend([
        command(Service, "Команды администраторов"),
        command(Privacy, "Приватность чата"),
        command(Cooldown, "Кулдауны команд"),
    ]);
    let mut private = vec![
        command(Commands, "Список команд"),
        command(Me, "Моя активность в чатах"),
        command(Top, "Мои частые слова"),
        command(Anek, "Анекдот"),
        command(QuoteSettings, "Настройки цитат"),
    ];
    if llm_configured {
        private.push(command(AiAnek, "Анекдот от нейросети"));
    }
    (group, admin, private)
}

pub fn export_modules_json() -> String {
    #[derive(Serialize)]
    struct Command {
        name: &'static str,
        admin_only: bool,
    }
    #[derive(Serialize)]
    struct ExportModule {
        id: &'static str,
        icon: &'static str,
        title_ru: &'static str,
        title_en: &'static str,
        short_ru: &'static str,
        short_en: &'static str,
        toggleable: bool,
        anchor: String,
        commands: Vec<Command>,
    }
    #[derive(Serialize)]
    struct Export {
        version: &'static str,
        modules: Vec<ExportModule>,
    }
    let export = Export {
        version: env!("CARGO_PKG_VERSION"),
        modules: MODULES
            .iter()
            .map(|module| ExportModule {
                id: module.id,
                icon: module.icon,
                title_ru: module.title_ru,
                title_en: module.title_en,
                short_ru: module.short_ru,
                short_en: module.short_en,
                toggleable: module.toggleable(),
                anchor: format!("#{}", module.id),
                commands: module
                    .commands()
                    .map(|cmd| Command {
                        name: cmd.metric_name(),
                        admin_only: cmd.is_admin_only(),
                    })
                    .collect(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&export).expect("module registry is serializable") + "\n"
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::Path;

    use super::*;

    fn assert_typography(text: &str) {
        assert!(!text.contains(['ё', 'Ё', '—', '\u{202f}']), "{text}");
        assert!(!text.contains("--"), "{text}");
    }

    fn assert_markup(markup: InlineKeyboardMarkup) {
        for button in markup.inline_keyboard.into_iter().flatten() {
            assert_typography(&button.text);
            if let InlineKeyboardButtonKind::CallbackData(data) = button.kind {
                assert!(data.len() <= 64, "{data}");
            }
        }
    }

    #[test]
    fn registry_covers_each_command_once_and_matches_site_export() {
        let expected = BotCommand::ALL.into_iter().collect::<HashSet<_>>();
        let mut commands = HashSet::new();
        let mut names = HashSet::new();
        let mut module_ids = HashSet::new();
        let mut pages = HashSet::new();
        assert_eq!(
            MODULES.iter().filter(|module| module.toggleable()).count(),
            6
        );
        for module in MODULES {
            assert!(module_ids.insert(module.id));
            assert!(pages.insert(module.page.view()));
            assert!(module.commands().next().is_some(), "{}", module.id);
            for command in module.commands() {
                assert!(commands.insert(command), "{command:?}");
                assert!(names.insert(command.metric_name()), "{command:?}");
                assert_eq!(BotCommand::parse_name(command.metric_name()), Some(command));
            }
        }
        assert_eq!(expected.len(), BotCommand::ALL.len());
        assert_eq!(commands, expected);

        let json = export_modules_json();
        assert_typography(&json);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("site/modules.json");
        assert_eq!(std::fs::read_to_string(path).unwrap(), json);
    }

    #[test]
    fn panels_use_valid_typography_and_fit_callback_data_limit() {
        for page in [
            HelpPage::Hub,
            HelpPage::AdminHub,
            HelpPage::AdminPriv,
            HelpPage::AdminGames,
            HelpPage::AdminPacks,
            HelpPage::All,
        ]
        .into_iter()
        .chain(MODULES.iter().map(|module| module.page))
        {
            let (text, markup) = render_help_page(i64::MIN, u64::MAX, page);
            assert_typography(&text);
            assert_markup(markup);
        }
        for is_admin in [false, true] {
            let (text, markup) =
                render_group_welcome(i64::MIN, is_admin, env!("CARGO_PKG_VERSION"));
            assert_typography(&text);
            assert_eq!(text.contains("⚠️ Дайте права администратора"), !is_admin);
            assert_markup(markup);
        }
        assert_markup(private_help_keyboard());
        for text in [
            include_str!("../message_defaults/group_help.html"),
            include_str!("../message_defaults/group_service.html"),
            include_str!("../message_defaults/group_welcome.html"),
            include_str!("../message_defaults/private_help.html"),
        ] {
            assert_typography(text);
        }
    }

    #[test]
    fn scoped_commands_have_the_expected_order_and_llm_gate() {
        let names = |commands: Vec<TgBotCommand>| {
            commands
                .into_iter()
                .map(|command| {
                    assert_typography(&command.description);
                    command.command
                })
                .collect::<Vec<_>>()
        };
        let (group, admin, private) = scoped_commands(false);
        let (group_llm, admin_llm, private_llm) = scoped_commands(true);
        assert_eq!(group, group_llm);
        assert_eq!(admin, admin_llm);
        assert_eq!(
            names(group),
            ["commands", "about", "stat", "me", "q", "rating", "anek"]
        );
        assert_eq!(
            names(admin),
            [
                "commands", "about", "stat", "me", "q", "rating", "anek", "service", "privacy",
                "cooldown",
            ]
        );
        assert_eq!(
            names(private),
            ["commands", "me", "top", "anek", "qsettings"]
        );
        assert_eq!(
            names(private_llm),
            ["commands", "me", "top", "anek", "qsettings", "ia"]
        );
    }
}
