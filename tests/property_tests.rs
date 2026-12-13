use proptest::prelude::*;

use slovobot_pro::bot::telegram::{extract_profanity_skip_ranges, split_telegram_html};
use slovobot_pro::features::profanity::detect_profanity;
use slovobot_pro::features::text::{escape_html, extract_text_stats};
use slovobot_pro::render::{QuoteEntity, QuoteEntityKind};

fn entity_kind_strategy() -> impl Strategy<Value = QuoteEntityKind> {
    prop_oneof![
        Just(QuoteEntityKind::Bold),
        Just(QuoteEntityKind::Italic),
        Just(QuoteEntityKind::Code),
        Just(QuoteEntityKind::Pre),
        Just(QuoteEntityKind::Link),
        Just(QuoteEntityKind::Spoiler),
        Just(QuoteEntityKind::Blockquote),
        Just(QuoteEntityKind::CustomEmoji(
            "5368324170671202286".to_owned()
        )),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn profanity_detector_never_panics_and_is_deterministic(
        text in ".*",
        ranges in prop::collection::vec((0usize..512, 0usize..512), 0..12),
    ) {
        let first = detect_profanity(&text, &ranges);
        let second = detect_profanity(&text, &ranges);
        prop_assert_eq!(first, second);
    }

    #[test]
    fn utf16_entity_skip_ranges_always_align_to_utf8_boundaries(
        text in "[a-zA-Zа-яА-ЯёЁ0-9 \\n🔥😊🎉🚀\\u{200D}\\u{FE0F}∀∑∞]{0,120}",
        raw_entities in prop::collection::vec((0usize..160, 0usize..80, entity_kind_strategy()), 0..16),
    ) {
        let entities: Vec<QuoteEntity> = raw_entities
            .into_iter()
            .map(|(offset_utf16, length_utf16, kind)| QuoteEntity {
                offset_utf16,
                length_utf16,
                kind,
            })
            .collect();
        let skip = extract_profanity_skip_ranges(&text, &entities);
        for (start, end) in &skip {
            prop_assert!(*start <= *end);
            prop_assert!(*end <= text.len());
            prop_assert!(text.is_char_boundary(*start));
            prop_assert!(text.is_char_boundary(*end));
        }
        // Feeding derived ranges into profanity detector must never panic.
        let _ = detect_profanity(&text, &skip);
    }

    #[test]
    fn split_telegram_html_respects_utf16_limit(
        lines in prop::collection::vec("[a-zA-Zа-яА-Я0-9 😊🔥]{0,80}", 1..40),
        max_utf16 in 64usize..512,
    ) {
        let html = lines.join("\n");
        let chunks = split_telegram_html(&html, max_utf16);
        prop_assert!(!chunks.is_empty());
        for chunk in &chunks {
            prop_assert!(
                chunk.encode_utf16().count() <= max_utf16,
                "chunk exceeded UTF-16 budget {max_utf16}: {} units",
                chunk.encode_utf16().count()
            );
        }
    }

    #[test]
    fn text_stats_and_escape_html_hold_invariants(
        text in ".*",
        min_word_len in 1usize..8,
    ) {
        let escaped = escape_html(&text);
        prop_assert!(!escaped.contains('<'));
        prop_assert!(!escaped.contains('>'));
        let (tokens, word_count, char_count, emoji_count, _) =
            extract_text_stats(Some(&text), min_word_len);
        let token_sum: i64 = tokens.values().sum();
        prop_assert!(word_count >= 0);
        prop_assert!(char_count >= 0);
        prop_assert!(emoji_count >= 0);
        prop_assert!(token_sum <= word_count);
    }
}
