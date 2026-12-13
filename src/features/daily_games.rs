use chrono::NaiveDate;
use rand::RngExt;

use crate::db::archive::UserRow;
use crate::features::text::{escape_html, plural_ru};

pub const DEFAULT_TIMEZONE: &str = "Europe/Moscow";
pub const DEFAULT_ACTIVE_DAYS: i32 = 30;
pub const MIN_PLAYERS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DailyGameKind {
    Pidor,
    Human,
}

impl DailyGameKind {
    pub const fn as_db(self) -> &'static str {
        match self {
            Self::Pidor => "pidor",
            Self::Human => "human",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pidor" => Some(Self::Pidor),
            "human" => Some(Self::Human),
            _ => None,
        }
    }

    pub const fn other(self) -> Self {
        match self {
            Self::Pidor => Self::Human,
            Self::Human => Self::Pidor,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Pidor => "Пидор дня",
            Self::Human => "Человек дня",
        }
    }

    pub const fn badge_title(self) -> &'static str {
        match self {
            Self::Pidor => "ПИДОР ДНЯ",
            Self::Human => "ЧЕЛОВЕК ДНЯ",
        }
    }

    pub const fn emoji(self) -> &'static str {
        match self {
            Self::Pidor => "🌈",
            Self::Human => "👑",
        }
    }

    pub const fn stats_command(self) -> &'static str {
        match self {
            Self::Pidor => "/pidor_stats",
            Self::Human => "/human_stats",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DailyPoolMode {
    Reg,
    Active,
}

impl DailyPoolMode {
    pub const fn as_db(self) -> &'static str {
        match self {
            Self::Reg => "reg",
            Self::Active => "active",
        }
    }

    pub fn from_db(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("active") {
            Self::Active
        } else {
            Self::Reg
        }
    }

    pub fn parse_arg(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "reg" | "manual" | "рег" | "регистрация" => Some(Self::Reg),
            "active" | "auto" | "актив" | "активные" => Some(Self::Active),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DailyStatsPeriod {
    Month,
    Year,
    All,
    Records,
}

impl DailyStatsPeriod {
    pub const fn as_cb(self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Year => "year",
            Self::All => "all",
            Self::Records => "records",
        }
    }

    pub fn from_cb(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "month" | "месяц" | "m" => Some(Self::Month),
            "year" | "год" | "y" => Some(Self::Year),
            "all" | "все" | "alltime" | "a" => Some(Self::All),
            "records" | "рекорды" | "rec" | "r" => Some(Self::Records),
            _ => None,
        }
    }

    pub const fn button_label(self) -> &'static str {
        match self {
            Self::Month => "Месяц",
            Self::Year => "Год",
            Self::All => "Все время",
            Self::Records => "Рекорды",
        }
    }
}

/// Normalize popular Russian/English timezone aliases and fixed UTC offsets into IANA timezone
/// names accepted by PostgreSQL's `pg_timezone_names`.
pub fn normalize_timezone_alias(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_lowercase();
    match lower.as_str() {
        "msk" | "мск" | "moscow" | "москва" | "spb" | "спб" => {
            return "Europe/Moscow".to_owned();
        }
        "utc" | "gmt" => return "UTC".to_owned(),
        "ekb" | "екб" | "екатеринбург" => return "Asia/Yekaterinburg".to_owned(),
        "nsk" | "нск" | "новосибирск" => return "Asia/Novosibirsk".to_owned(),
        "samara" | "самара" => return "Europe/Samara".to_owned(),
        "kaliningrad" | "калининград" => return "Europe/Kaliningrad".to_owned(),
        "omsk" | "омск" => return "Asia/Omsk".to_owned(),
        "krasnoyarsk" | "красноярск" => return "Asia/Krasnoyarsk".to_owned(),
        "irkutsk" | "иркутск" => return "Asia/Irkutsk".to_owned(),
        "vladivostok" | "владивосток" => return "Asia/Vladivostok".to_owned(),
        "minsk" | "минск" => return "Europe/Minsk".to_owned(),
        "kyiv" | "kiev" | "киев" => return "Europe/Kyiv".to_owned(),
        "almaty" | "алматы" | "astana" | "астана" => return "Asia/Almaty".to_owned(),
        "tbilisi" | "тбилиси" => return "Asia/Tbilisi".to_owned(),
        "yerevan" | "ереван" => return "Asia/Yerevan".to_owned(),
        "baku" | "баку" => return "Asia/Baku".to_owned(),
        "tashkent" | "ташкент" => return "Asia/Tashkent".to_owned(),
        "dubai" | "дубай" => return "Asia/Dubai".to_owned(),
        "istanbul" | "стамбул" => return "Europe/Istanbul".to_owned(),
        "berlin" | "берлин" => return "Europe/Berlin".to_owned(),
        "london" | "лондон" => return "Europe/London".to_owned(),
        "warsaw" | "варшава" => return "Europe/Warsaw".to_owned(),
        "prague" | "прага" => return "Europe/Prague".to_owned(),
        "belgrade" | "белград" => return "Europe/Belgrade".to_owned(),
        _ => {}
    }

    // Support fixed integer offsets such as `UTC+3`, `GMT-5`, `+3`, `-4`.
    // POSIX `Etc/GMT` uses inverted signs (`UTC+3` == `Etc/GMT-3`).
    let stripped = lower
        .strip_prefix("utc")
        .or_else(|| lower.strip_prefix("gmt"))
        .unwrap_or(&lower);
    if let Some(sign_rest) = stripped.strip_prefix('+')
        && let Ok(hours) = sign_rest.parse::<u8>()
        && hours <= 14
    {
        return if hours == 0 {
            "UTC".to_owned()
        } else {
            format!("Etc/GMT-{hours}")
        };
    }
    if let Some(sign_rest) = stripped.strip_prefix('-')
        && let Ok(hours) = sign_rest.parse::<u8>()
        && hours <= 12
    {
        return if hours == 0 {
            "UTC".to_owned()
        } else {
            format!("Etc/GMT+{hours}")
        };
    }

    trimmed.to_owned()
}

/// Format an IANA timezone cleanly for humans (annotating inverted POSIX `Etc/GMT` offsets).
pub fn format_timezone_label(tz: &str) -> String {
    if let Some(rest) = tz.strip_prefix("Etc/GMT-")
        && let Ok(h) = rest.parse::<u8>()
    {
        return format!("UTC+{h} ({tz})");
    }
    if let Some(rest) = tz.strip_prefix("Etc/GMT+")
        && let Ok(h) = rest.parse::<u8>()
    {
        return format!("UTC-{h} ({tz})");
    }
    tz.to_owned()
}

/// Format an intentional Telegram mention that pings ONLY the exact `user_id` via `tg://user?id=`.
/// Never emits a cached `@username`, so stale usernames cannot ping an unrelated person and
/// display names containing `@` cannot inject extra mentions.
pub fn format_winner_ping(user: &UserRow) -> String {
    let safe_display = user.safe_display_name();
    let escaped_display = escape_html(&safe_display);
    format!(
        "<a href=\"tg://user?id={}\">{escaped_display}</a>",
        user.user_id
    )
}

/// Format a spicy streak/combo celebration block if the roll triggered a special achievement.
pub fn format_special_callouts(
    kind: DailyGameKind,
    winner_safe_name: &str,
    streak_len: i32,
    is_combo: bool,
) -> String {
    let mut lines = Vec::new();
    match streak_len {
        2 => lines.push(
            "🔥 <b>ДУБЛЬ!</b> Два розыгрыша подряд. Прошлый раз не научил, зато уверенно закрепили успех."
                .to_owned(),
        ),
        3 => lines.push(
            "🔥🔥 <b>ХЕТ-ТРИК!</b> Три раза подряд. Предлагаем переименовать титул в вашу фамилию и сэкономить время."
                .to_owned(),
        ),
        n if n >= 4 => lines.push(format!(
            "💥 <b>СЕРИЯ x{n}!</b> На {n}-й раз в «{}» статистика закончилась и началась биография. В музее чата уже выделили отдельный зал.",
            kind.title()
        )),
        _ => {}
    }
    if is_combo {
        lines.push(format_combo_callout(winner_safe_name));
    }
    lines.join("\n")
}

/// Standalone combo celebration line (used both inline in reveal and when concurrent games
/// finish revealing for the same winner on the same day).
pub fn format_combo_callout(winner_safe_name: &str) -> String {
    format!(
        "🎰 <b>КОМБО ДНЯ!</b> <b>{}</b> берет сегодня сразу оба титула: и «Пидор дня», и «Человек дня». Психика как у продакшена: днем шторм, вечером стабильность!",
        escape_html(winner_safe_name)
    )
}

pub fn format_date_ru(date: NaiveDate) -> String {
    date.format("%d.%m.%Y").to_string()
}

pub struct SuspenseScript {
    pub steps: [&'static str; 3],
    pub reveal_prefix: &'static str,
}

const PIDOR_SCRIPTS: &[SuspenseScript] = &[
    SuspenseScript {
        steps: [
            "📡 Запускаю спутниковый радар по чату, калибрую на максимальную наглость…",
            "🔍 Так-так, датчики кричат, красная лампочка уже дымится…",
            "🚨 Цель захвачена на 146%, отпираться бесполезно!",
        ],
        reveal_prefix: "🌈 Официальный вердикт, <b>Пидор дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "🎬 Объявляются итоги кастинга на главную роль в сериале «Кто все сломал»…",
            "📹 Никто не приходил, но скрытая камера снимала одного кандидата весь день…",
            "🥁 Режиссер в восторге: без дублей, без репетиций, без совести!",
        ],
        reveal_prefix: "🌈 Оскар и титул <b>Пидор дня</b> уходят к:",
    },
    SuspenseScript {
        steps: [
            "🕵️ Поднимаю секретный дамп переписки за последние сутки…",
            "📂 В дампе: скрины, отмазки, чужие мемы и один очень подозрительный след…",
            "⚖️ Эксперты сверили почерк. Совпадение абсолютное, дело закрыто!",
        ],
        reveal_prefix: "🌈 Следствие окончено, <b>Пидор дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "📈 Курс пидорства в чате за сутки подскочил на 42%…",
            "💹 Аналитики проследили аномальный объем до одного конкретного участника…",
            "🔔 Биржа закрывается, фиксируем абсолютный максимум!",
        ],
        reveal_prefix: "🌈 Главный актив дня, <b>Пидор дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "🚨 В пятницу вечером в прод уехал коммит с описанием «мелочь»…",
            "💥 Мелочь переехала два сервиса, уронила базу и скрылась в закате…",
            "🪪 Водитель сбежал с места, но забыл выключить уведомления в чате!",
        ],
        reveal_prefix: "🌈 Опознание завершено, <b>Пидор дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "🧪 Прогреваю квантовый генератор позора…",
            "🌡 Шкала треснула, коллегия адвокатов самораспустилась…",
            "💥 Вселенная выбрала крайнего без права апелляции!",
        ],
        reveal_prefix: "🌈 Наука не врет, <b>Пидор дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "🎰 Кручу барабан почета и сомнительной славы…",
            "👀 Стрелка замедляется, кто-то в чате резко перестал печатать…",
            "⚡️ Щелк! Прямое попадание без шансов на откат!",
        ],
        reveal_prefix: "🌈 Барабан остановился, <b>Пидор дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "📋 Комиссия по качеству чата закончила внеплановую аттестацию…",
            "🔎 Из 42 проверенных сообщений 41 было душным, а последнее вообще ни о чем…",
            "✍️ Все 42 подписаны одной и той же рукой!",
        ],
        reveal_prefix: "🌈 Аттестация провалена, <b>Пидор дня</b> сегодня:",
    },
];

const HUMAN_SCRIPTS: &[SuspenseScript] = &[
    SuspenseScript {
        steps: [
            "🌟 Ищу самого адекватного участника этого чата…",
            "🧭 Задача почти невозможная, датчики перегрелись, но сигнал есть…",
            "✨ Невероятно: в этом чате нашелся луч света!",
        ],
        reveal_prefix: "👑 Почетный титул <b>Человек дня</b> получает:",
    },
    SuspenseScript {
        steps: [
            "📜 Старцы гласят: раз в эпоху рождается тот, кто отвечает в треде и читает сообщения целиком…",
            "🕯 Мы не заслуживаем такого человека, но он почему-то все еще в этом чате…",
            "🎺 Фанфары! Пророчество сбылось!",
        ],
        reveal_prefix: "👑 Единогласно, <b>Человек дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "🏛 Совет старейшин удалился на экстренное совещание…",
            "💎 Спорили три часа, в итоге просто ткнули в самого приличного…",
            "🏅 Протокол подписан, печать поставлена!",
        ],
        reveal_prefix: "👑 Решение совета, <b>Человек дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "🛰 Сканирую чат на уровень харизмы, здравого смысла и кофеина…",
            "📈 Зафиксирован подозрительно высокий уровень адекватности…",
            "🏆 Допинг-проба чистая: внутри только доброта и крепкие нервы!",
        ],
        reveal_prefix: "👑 Аплодисменты стоя, <b>Человек дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "🏅 Полирую переходящую корону чата до зеркального блеска…",
            "👀 Примеряю на участников по очереди, почти всем жмет…",
            "👑 А вот здесь села как влитая!",
        ],
        reveal_prefix: "👑 Корона по праву ваша, <b>Человек дня</b> сегодня:",
    },
    SuspenseScript {
        steps: [
            "🛡 Сегодня никто не заметил, как все вокруг спокойно работало…",
            "🤫 А это значит, что кто-то молча держал весь чат на своих плечах…",
            "🎉 Снимаем плащ невидимку с главного героя!",
        ],
        reveal_prefix: "👑 Главный герой дня, <b>Человек дня</b> сегодня:",
    },
];

pub fn pick_suspense_script(kind: DailyGameKind) -> &'static SuspenseScript {
    let pool = match kind {
        DailyGameKind::Pidor => PIDOR_SCRIPTS,
        DailyGameKind::Human => HUMAN_SCRIPTS,
    };
    let idx = rand::rng().random_range(0..pool.len());
    &pool[idx]
}

pub fn format_final_reveal(
    kind: DailyGameKind,
    script: &SuspenseScript,
    winner: &UserRow,
    total_wins: i64,
    streak_len: i32,
    is_combo: bool,
) -> String {
    let ping = format_winner_ping(winner);
    let mut out = format!(
        "{} {ping}!\n\nПобед в этом чате: <b>{total_wins}</b>.",
        script.reveal_prefix
    );
    let special = format_special_callouts(kind, &winner.safe_display_name(), streak_len, is_combo);
    if !special.is_empty() {
        out.push_str("\n\n");
        out.push_str(&special);
    }
    out
}

/// Reminder shown when the game has already been rolled today (explicitly NO `@`-ping).
pub fn format_already_rolled(
    kind: DailyGameKind,
    winner: &UserRow,
    total_wins: i64,
    streak_len: i32,
    is_combo: bool,
    roll_date: NaiveDate,
) -> String {
    let safe_raw = winner.safe_display_name();
    let safe_name = escape_html(&safe_raw);
    let date_str = format_date_ru(roll_date);
    let mut out = format!(
        "{} Титул <b>«{}»</b> на {date_str} уже разыгран: <b>{safe_name}</b> (побед в чате: <b>{total_wins}</b>).",
        kind.emoji(),
        kind.title()
    );
    if streak_len >= 2 {
        out.push_str(&format!("\n🔥 Текущая серия подряд: <b>x{streak_len}</b>."));
    }
    if is_combo {
        out.push_str("\n🎰 Сегодня оформлено <b>Комбо дня</b> (оба титула у одного участника)!");
    }
    out
}

#[derive(Debug, Clone)]
pub struct DailyStatRow {
    pub user: UserRow,
    pub wins: i64,
}

pub fn format_daily_stats(
    kind: DailyGameKind,
    chat_title: &str,
    period_title: &str,
    entries: &[DailyStatRow],
    total_rolls: i64,
    pool_label: &str,
) -> String {
    let mut out = format!(
        "{} <b>{}: {}</b>\n<i>{}</i>\n\n",
        kind.emoji(),
        kind.title(),
        escape_html(period_title),
        escape_html(chat_title),
    );
    if entries.is_empty() {
        out.push_str("За этот период розыгрышей еще не было.");
    } else {
        for (idx, entry) in entries.iter().enumerate() {
            let rank = match idx {
                0 => "🥇".to_owned(),
                1 => "🥈".to_owned(),
                2 => "🥉".to_owned(),
                _ => format!("{}.", idx + 1),
            };
            let pct = if total_rolls > 0 {
                (entry.wins as f64 * 100.0 / total_rolls as f64).round() as i64
            } else {
                0
            };
            let unit = plural_ru(entry.wins, "раз", "раза", "раз");
            out.push_str(&format!(
                "{rank} {} · <b>{}</b> {unit} ({pct}%)\n",
                escape_html(&entry.user.safe_display_name()),
                entry.wins
            ));
        }
    }
    out.push_str(&format!(
        "\nВсего розыгрышей: <b>{total_rolls}</b> · {pool_label}"
    ));
    out
}

#[derive(Debug, Clone)]
pub struct DailyStreakRecord {
    pub user: UserRow,
    pub max_streak: i32,
}

#[derive(Debug, Clone)]
pub struct DailyComboRecord {
    pub user: UserRow,
    pub combos: i64,
}

pub struct DailyRecordsSummary {
    pub total_rolls: i64,
    pub pool_label: String,
    pub top_streaks: Vec<DailyStreakRecord>,
    pub top_combos: Vec<DailyComboRecord>,
    pub last_winner: Option<(UserRow, NaiveDate)>,
}

pub fn format_daily_records(
    kind: DailyGameKind,
    chat_title: &str,
    summary: &DailyRecordsSummary,
) -> String {
    let mut out = format!(
        "🏆 <b>{}: рекорды чата</b>\n<i>{}</i>\n\n",
        kind.title(),
        escape_html(chat_title)
    );
    if summary.total_rolls == 0 {
        out.push_str("Рекордов пока нет. Запустите первый розыгрыш!");
        return out;
    }

    out.push_str("<b>🔥 Самые длинные серии подряд:</b>\n");
    let multi_streaks: Vec<&DailyStreakRecord> = summary
        .top_streaks
        .iter()
        .filter(|r| r.max_streak >= 2)
        .collect();
    if multi_streaks.is_empty() {
        out.push_str("Дублей подряд пока не выпадало.\n");
    } else {
        for (idx, r) in multi_streaks.iter().enumerate() {
            let unit = plural_ru(i64::from(r.max_streak), "раз", "раза", "раз");
            out.push_str(&format!(
                "{}. {} · <b>{}</b> {unit} подряд\n",
                idx + 1,
                escape_html(&r.user.safe_display_name()),
                r.max_streak
            ));
        }
    }

    out.push_str("\n<b>🎰 Мастера «Комбо дня» (оба титула за сутки):</b>\n");
    if summary.top_combos.is_empty() {
        out.push_str("Комбо дня еще никому не выпадало.\n");
    } else {
        for (idx, r) in summary.top_combos.iter().enumerate() {
            let unit = plural_ru(r.combos, "раз", "раза", "раз");
            out.push_str(&format!(
                "{}. {} · <b>{}</b> {unit}\n",
                idx + 1,
                escape_html(&r.user.safe_display_name()),
                r.combos
            ));
        }
    }

    if let Some((last_user, date)) = &summary.last_winner {
        out.push_str(&format!(
            "\nПоследний победитель ({}): <b>{}</b>",
            format_date_ru(*date),
            escape_html(&last_user.safe_display_name())
        ));
    }
    out.push_str(&format!(
        "\nВсего розыгрышей: <b>{}</b> · {}",
        summary.total_rolls, summary.pool_label
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_user(id: i64, first: &str, username: Option<&str>) -> UserRow {
        UserRow {
            user_id: id,
            username: username.map(str::to_owned),
            first_name: first.to_owned(),
            last_name: None,
            is_bot: false,
        }
    }

    #[test]
    fn normalizes_common_timezone_aliases_and_offsets() {
        assert_eq!(normalize_timezone_alias("msk"), "Europe/Moscow");
        assert_eq!(normalize_timezone_alias("МСК"), "Europe/Moscow");
        assert_eq!(normalize_timezone_alias("utc+3"), "Etc/GMT-3");
        assert_eq!(normalize_timezone_alias("GMT-5"), "Etc/GMT+5");
        assert_eq!(normalize_timezone_alias("+0"), "UTC");
        assert_eq!(normalize_timezone_alias("Asia/Almaty"), "Asia/Almaty");
        assert_eq!(format_timezone_label("Etc/GMT-3"), "UTC+3 (Etc/GMT-3)");
        assert_eq!(format_timezone_label("Etc/GMT+5"), "UTC-5 (Etc/GMT+5)");
    }

    #[test]
    fn winner_ping_uses_only_stable_user_id_link_while_reminder_never_pings() {
        let with_un = sample_user(10, "Саша", Some("websanya"));
        let ping = format_winner_ping(&with_un);
        assert_eq!(ping, "<a href=\"tg://user?id=10\">Саша</a>");
        assert!(!ping.contains('@'));

        let at_name = sample_user(12, "@handle", Some("handle"));
        let ping_at = format_winner_ping(&at_name);
        assert_eq!(ping_at, "<a href=\"tg://user?id=12\">＠handle</a>");
        assert!(!ping_at.contains('@'));

        let reminder = format_already_rolled(
            DailyGameKind::Pidor,
            &at_name,
            3,
            2,
            true,
            NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(),
        );
        assert!(!reminder.contains('@'));
        assert!(!reminder.contains("tg://user?id="));
        assert!(reminder.contains("＠handle"));
        assert!(reminder.contains("x2"));
        assert!(reminder.contains("Комбо дня"));
    }

    #[test]
    fn reveal_includes_double_and_combo_without_em_dash_or_yo() {
        let winner = sample_user(42, "Анна", Some("anna_dev"));
        for kind in [DailyGameKind::Pidor, DailyGameKind::Human] {
            let scripts = match kind {
                DailyGameKind::Pidor => PIDOR_SCRIPTS,
                DailyGameKind::Human => HUMAN_SCRIPTS,
            };
            for script in scripts {
                for step in script.steps {
                    assert!(!step.contains('\u{0451}') && !step.contains('\u{0401}'));
                    assert!(!step.contains('\u{2014}'));
                }
                let text = format_final_reveal(kind, script, &winner, 4, 3, true);
                assert!(!text.contains('\u{0451}') && !text.contains('\u{0401}'));
                assert!(!text.contains('\u{2014}'));
                assert!(text.contains("ХЕТ-ТРИК"));
                assert!(text.contains("КОМБО ДНЯ"));
            }
        }
    }
}
