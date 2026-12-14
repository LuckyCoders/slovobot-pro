use crate::db::archive::ArchivedMessage;
use crate::db::stats::{
    ChatStatSummary, ChatTopMember, StatsPeriod, UserChatStatSummary, UserGlobalStatSummary,
    WordCount,
};
use crate::features::text::{capitalize_first, escape_html, format_number, plural_ru};

pub fn format_chat_stat(stat: &ChatStatSummary) -> String {
    format_chat_stat_for_period(stat, StatsPeriod::All)
}

pub fn format_chat_stat_for_period(stat: &ChatStatSummary, period: StatsPeriod) -> String {
    if stat.total_messages == 0 {
        if period == StatsPeriod::All {
            let since_str = stat
                .first_seen
                .map(|ts| ts.format("%d.%m.%Y").to_string())
                .unwrap_or_else(|| "сегодня".to_owned());
            return format!(
                "<b>{}</b>\n\n\
                 Статистика пока пуста (считаю с {}).\n\
                 Напишите пару сообщений и загляните снова.",
                escape_html(&stat.title),
                since_str,
            );
        }
        return format!(
            "<b>{}</b> ({})\n\n\
             За этот период сообщений пока нет.",
            escape_html(&stat.title),
            period.label(),
        );
    }

    let footer = if period == StatsPeriod::All {
        let days_word = plural_ru(stat.tracking_days, "день", "дня", "дней");
        format!(
            "\n\nЧат занимает {} место в рейтинге активности.\n\n\
             Статистика за {} {}.\n\n\
             #статистикаЧатаСловоБот",
            stat.activity_rank, stat.tracking_days, days_word,
        )
    } else {
        format!("\n\nПериод: {}.\n#статистикаЧатаСловоБот", period.label())
    };
    let header = if period == StatsPeriod::All {
        format!("<b>{}</b>", escape_html(&stat.title))
    } else {
        format!("<b>{}</b> ({})", escape_html(&stat.title), period.label())
    };
    format!(
        "{header}\n\n\
         💬 Сообщений: {}\n\
         ✳️ Стикеров: {}\n\
         🌟 GIF: {}\n\
         🎥 Видео: {}\n\
         📸 Изображений: {}\n\
         🎙 Голосовых: {}\n\
         📎 Файлов: {}{footer}",
        format_number(stat.total_messages),
        format_number(stat.stickers),
        format_number(stat.gifs),
        format_number(stat.videos),
        format_number(stat.photos),
        format_number(stat.voices),
        format_number(stat.files),
    )
}

pub fn format_chat_top_members(
    title: &str,
    period: StatsPeriod,
    members: &[ChatTopMember],
) -> String {
    if members.is_empty() {
        return format!(
            "<b>👥 Топ участников: {}</b> ({})\n\n\
             За этот период пока нет учтенных сообщений.",
            escape_html(title),
            period.label(),
        );
    }
    let mut out = format!(
        "<b>👥 Топ участников: {}</b> ({})\n\n",
        escape_html(title),
        period.label()
    );
    for (idx, m) in members.iter().enumerate() {
        let prefix = medal_prefix(idx + 1);
        let name = m.display_name.replace('@', "＠");
        out.push_str(&format!(
            "{prefix}{}. {} ({} {})\n",
            idx + 1,
            escape_html(&name),
            format_number(m.msg_count),
            plural_ru(m.msg_count, "сообщение", "сообщения", "сообщений"),
        ));
    }
    out
}

pub fn format_user_chat_me(
    display_name: &str,
    stat: &UserChatStatSummary,
    bot_username: &str,
) -> String {
    let msg_pct = pct(stat.user_messages, stat.chat_messages);
    let fav_media = favorite_media_label(stat);

    let mut words_block = String::new();
    if !stat.top_words.is_empty() {
        words_block.push_str("\nЧаще всего вы используете следующие слова:\n");
        for (idx, w) in stat.top_words.iter().enumerate() {
            let prefix = medal_prefix(idx + 1);
            words_block.push_str(&format!(
                "{prefix}{}. {} ({})\n",
                idx + 1,
                escape_html(&capitalize_first(&w.word)),
                format_number(w.cnt)
            ));
        }
    }

    format!(
        "<b>{}</b>\n\n\
         Вы написали {} {}\n\
         ({}% от общего количества сообщений чата).\n\n\
         Самый используемый тип медиа:\n\
         {}\n\
         {}\n\
         Ваш лексикон в этом чате насчитывает {} {}.\n\n\
         Ваш вклад в чат:\n\
         Стикеры: {} ({}%)\n\
         Изображения: {} ({}%)\n\
         GIF: {} ({}%)\n\
         Видео: {} ({}%)\n\
         Голосовые сообщения: {} ({}%)\n\
         Файлы: {} ({}%)\n\
         Команды ботов: {} ({}%)\n\n\
         <a href=\"https://t.me/{}?start=me\">Полная персональная статистика</a>\n\
         #статистикаСловоБот",
        escape_html(display_name),
        format_number(stat.user_messages),
        plural_ru(stat.user_messages, "сообщение", "сообщения", "сообщений"),
        msg_pct,
        fav_media,
        words_block,
        format_number(stat.lexicon_size),
        plural_ru(stat.lexicon_size, "слово", "слова", "слов"),
        format_number(stat.stickers),
        pct(stat.stickers, stat.chat_stickers),
        format_number(stat.photos),
        pct(stat.photos, stat.chat_photos),
        format_number(stat.gifs),
        pct(stat.gifs, stat.chat_gifs),
        format_number(stat.videos),
        pct(stat.videos, stat.chat_videos),
        format_number(stat.voices),
        pct(stat.voices, stat.chat_voices),
        format_number(stat.files),
        pct(stat.files, stat.chat_files),
        format_number(stat.commands),
        pct(stat.commands, stat.chat_commands),
        escape_html(bot_username),
    )
}

pub fn format_user_dm_me(mention: &str, stat: &UserGlobalStatSummary) -> String {
    let avg_words = if stat.total_messages > 0 {
        stat.total_words / stat.total_messages
    } else {
        0
    };

    let mut top_block = String::new();
    if !stat.top_words.is_empty() {
        top_block.push_str("\nЧаще всего вы используете следующие слова:\n");
        for (idx, w) in stat.top_words.iter().enumerate() {
            let prefix = medal_prefix(idx + 1);
            top_block.push_str(&format!(
                "{prefix}{}. {} ({})\n",
                idx + 1,
                escape_html(&capitalize_first(&w.word)),
                format_number(w.cnt)
            ));
        }
        top_block.push_str("Топ-20 ваших частых слов: /top\n");
    }

    format!(
        "{}, на данный момент:\n\
         Вы отправили {} {}. ✉️\n\
         Суммарное количество слов: {}.\n\
         В том числе {} Emoji. 😉\n\
         В среднем слов в каждом сообщении: {}.\n\
         Запас вашего лексикона насчитывает {} {}. 📙\n\
         Общих чатов: {}.\n\
         {}\n\
         #МояСтатистикаСловоБот",
        escape_html(mention),
        format_number(stat.total_messages),
        plural_ru(stat.total_messages, "сообщение", "сообщения", "сообщений"),
        format_number(stat.total_words),
        format_number(stat.total_emojis),
        avg_words,
        format_number(stat.lexicon_size),
        plural_ru(stat.lexicon_size, "слово", "слова", "слов"),
        stat.common_chats,
        top_block,
    )
}

pub fn format_top_words(title: &str, words: &[WordCount]) -> String {
    format_top_words_for_period(title, StatsPeriod::All, words, true)
}

pub fn format_top_words_for_period(
    title: &str,
    period: StatsPeriod,
    words: &[WordCount],
    archive_texts: bool,
) -> String {
    let heading = if period == StatsPeriod::All {
        format!("<b>{}</b>", escape_html(title))
    } else {
        format!("<b>{}</b> ({})", escape_html(title), period.label())
    };
    if words.is_empty() {
        if period != StatsPeriod::All && !archive_texts {
            return format!(
                "{heading}\n\n\
                 Архив текстов в этом чате выключен, поэтому топ слов доступен только за все время."
            );
        }
        return format!("{heading}\n\nПока недостаточно данных для топа слов.");
    }
    let mut out = format!("{heading}\n\n");
    for (idx, w) in words.iter().enumerate() {
        let prefix = medal_prefix(idx + 1);
        out.push_str(&format!(
            "{prefix}{}. {} ({})\n",
            idx + 1,
            escape_html(&capitalize_first(&w.word)),
            format_number(w.cnt)
        ));
    }
    out
}

/// Telegram Forum guard: messages posted in a topic without replying to anyone still carry
/// `reply_to_message_id == message_thread_id`. Treat those as root messages.
pub fn effective_reply_parent(msg: &ArchivedMessage) -> Option<i32> {
    let reply_id = msg.reply_to_message_id?;
    if msg.is_topic_message && Some(reply_id) == msg.message_thread_id {
        return None;
    }
    Some(reply_id)
}

fn pct(part: i64, total: i64) -> i64 {
    if total <= 0 {
        0
    } else {
        ((part as f64 / total as f64) * 100.0).round() as i64
    }
}

fn medal_prefix(rank: usize) -> &'static str {
    match rank {
        1 => "🥇 ",
        2 => "🥈 ",
        3 => "🥉 ",
        _ => "",
    }
}

pub fn favorite_media_label(stat: &UserChatStatSummary) -> &'static str {
    let options = [
        (stat.photos, "Изображения 📸"),
        (stat.stickers, "Стикеры ✳️"),
        (stat.gifs, "GIF 🌟"),
        (stat.videos, "Видео 🎥"),
        (stat.voices, "Голосовые сообщения 🎙"),
        (stat.files, "Файлы 📎"),
    ];
    options
        .into_iter()
        .max_by_key(|(cnt, _)| *cnt)
        .filter(|(cnt, _)| *cnt > 0)
        .map(|(_, label)| label)
        .unwrap_or("Текст 💬")
}
