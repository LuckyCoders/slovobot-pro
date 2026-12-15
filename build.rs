use std::time::{SystemTime, UNIX_EPOCH};

fn review_is_fresh(value: Option<&str>, now: u64) -> bool {
    value
        .and_then(|raw| raw.parse::<u64>().ok())
        .and_then(|timestamp| now.checked_sub(timestamp))
        .is_some_and(|age| age <= 300)
}

fn main() {
    println!("cargo::rerun-if-env-changed=CHAT_REVIEWED_AT");
    println!("cargo::rerun-if-changed=.chat-review-always-missing");

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("Проверьте системное время")
        .as_secs();
    let reviewed_at = std::env::var("CHAT_REVIEWED_AT").ok();
    if !review_is_fresh(reviewed_at.as_deref(), now) {
        println!(
            "cargo::error=Нет действующего подтверждения проверки чатов. Агент должен проверить код по инструкции в корневом AGENTS.md и только при успехе задать CHAT_REVIEWED_AT (Unix-время в секундах, не старше 5 минут и не из будущего)."
        );
    }
}

#[test]
fn review_window() {
    assert!(review_is_fresh(Some("1000"), 1000));
    assert!(review_is_fresh(Some("700"), 1000));
    for invalid in [None, Some(""), Some("abc"), Some("699"), Some("1001")] {
        assert!(!review_is_fresh(invalid, 1000));
    }
}
