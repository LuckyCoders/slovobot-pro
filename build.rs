mod review_hash;

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-env-changed=CHAT_REVIEWED_SHA256");
    for input in review_hash::INPUTS {
        println!("cargo::rerun-if-changed={input}");
    }

    let current = review_hash::fingerprint(std::path::Path::new("."))?;
    if std::env::var("CHAT_REVIEWED_SHA256").as_deref() != Ok(current.as_str()) {
        println!(
            "cargo::error=Нет подтверждения для текущего кода. Агент должен проверить код по корневому AGENTS.md и только при успехе задать CHAT_REVIEWED_SHA256={current}"
        );
    }
    Ok(())
}
