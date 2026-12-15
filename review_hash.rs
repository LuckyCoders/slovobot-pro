use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

pub const INPUTS: &[&str] = &[
    "src",
    "assets",
    "migrations",
    "webapp",
    "Cargo.toml",
    "Cargo.lock",
    "build.rs",
    "review_hash.rs",
    "AGENTS.md",
    "CHANGELOG.md",
];

pub fn fingerprint(root: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    for input in INPUTS {
        hash_path(&mut hash, root, input)?;
    }
    Ok(hex::encode(hash.finalize()))
}

fn hash_path(hash: &mut Sha256, root: &Path, relative: &str) -> io::Result<()> {
    let path = root.join(relative);
    let kind = path.symlink_metadata()?.file_type();
    if kind.is_dir() {
        let mut names = fs::read_dir(path)?
            .map(|entry| {
                entry?.file_name().into_string().map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "Non-UTF-8 review path")
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        names.sort_unstable();
        for name in names {
            hash_path(hash, root, &format!("{relative}/{name}"))?;
        }
    } else if kind.is_file() {
        let bytes = fs::read(path)?;
        let normalized;
        let content = match std::str::from_utf8(&bytes) {
            Ok(text) if !text.contains('\0') => {
                normalized = text.replace("\r\n", "\n");
                normalized.as_bytes()
            }
            _ => bytes.as_slice(),
        };
        for field in [relative.as_bytes(), content] {
            hash.update((field.len() as u64).to_le_bytes());
            hash.update(field);
        }
    } else {
        return Err(io::Error::other(format!(
            "Unsupported review path: {relative}"
        )));
    }
    Ok(())
}
