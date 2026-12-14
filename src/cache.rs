use std::fs;
use std::io;
use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::source::http;

pub fn dir() -> Result<PathBuf> {
    let dir = dirs::cache_dir()
        .context("No cache directory")?
        .join("firstlight");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Downloads `url` once and returns the cached file after that.
pub fn download(url: &str, kind: &str, key: &str) -> Result<PathBuf> {
    let dest = dir()?.join(format!("{kind}_{key}.jpg"));
    if dest.exists() {
        return Ok(dest);
    }

    let mut reader = http()
        .get(url)
        .call()
        .with_context(|| format!("Failed to download {url}"))?
        .into_body()
        .into_reader();

    // Write beside the target and rename, so a broken download is never cached.
    let partial = dest.with_extension(format!("part{}", std::process::id()));
    let copied = fs::File::create(&partial).and_then(|mut file| io::copy(&mut reader, &mut file));
    if let Err(err) = copied {
        let _ = fs::remove_file(&partial);
        return Err(err).with_context(|| format!("Failed to download {url}"));
    }
    fs::rename(&partial, &dest)?;
    Ok(dest)
}
