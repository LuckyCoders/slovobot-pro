#[path = "../review_hash.rs"]
mod review_hash;

use std::fs;

#[test]
fn review_tracks_content_and_paths_not_build_metadata() -> std::io::Result<()> {
    let root = std::env::temp_dir().join(format!("chat-review-{}", std::process::id()));
    fs::create_dir(&root)?;
    for input in review_hash::INPUTS {
        if *input == "src" {
            fs::create_dir(root.join(input))?;
        } else {
            fs::write(root.join(input), b"fixture")?;
        }
    }
    let source = root.join("src/main.rs");
    let fingerprint = || review_hash::fingerprint(&root);
    fs::write(&source, b"fn main() {}\n")?;
    let approved = fingerprint()?;
    fs::write(&source, b"fn main() {}\r\n")?;
    fs::write(root.join("README.md"), b"unrelated")?;
    assert_eq!(approved, fingerprint()?);
    fs::write(&source, b"fn main() { panic!() }\n")?;
    assert_ne!(approved, fingerprint()?);
    fs::write(&source, b"fn main() {}\n")?;
    let other = root.join("src/other.rs");
    fs::write(&other, b"")?;
    assert_ne!(approved, fingerprint()?);
    fs::remove_file(&other)?;
    assert_eq!(approved, fingerprint()?);
    fs::rename(source, other)?;
    assert_ne!(approved, fingerprint()?);
    fs::remove_dir_all(root)
}
