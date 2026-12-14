//! Keeps each source's last good catalogue on disk, so the list appears at once
//! and still appears with no connection.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::anyhow;
use serde_json::Value;

use crate::source::{Fetcher, Image, Source};

pub fn remembering(dir: PathBuf, live: Fetcher) -> Fetcher {
    Arc::new(move |source, emit| {
        let file = dir.join(format!("catalogue_{}.json", source.name().to_lowercase()));
        let saved = load(&file, source);
        let had_saved = !saved.is_empty();
        if had_saved {
            emit(saved);
        }

        let mut fresh = Vec::new();
        let fetched = live(source, &mut |batch| {
            fresh.extend(batch.iter().cloned());
            emit(batch);
        });

        match fetched {
            Ok(()) => {
                save(&file, &fresh);
                Ok(())
            }
            Err(err) if had_saved => Err(anyhow!("offline, showing the saved list ({err:#})")),
            Err(err) => Err(err),
        }
    })
}

fn load(file: &Path, source: Source) -> Vec<Image> {
    let Ok(text) = fs::read_to_string(file) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<Value>>(&text)
        .unwrap_or_default()
        .iter()
        .filter_map(Image::from_json)
        .filter(|image| image.source == source)
        .collect()
}

fn save(file: &Path, images: &[Image]) {
    if images.is_empty() {
        return;
    }
    let json = Value::Array(images.iter().map(Image::to_json).collect()).to_string();
    // Write beside the target and rename, so a crash never leaves half a catalogue.
    let partial = file.with_extension(format!("part{}", std::process::id()));
    if fs::write(&partial, json).is_ok() && fs::rename(&partial, file).is_err() {
        let _ = fs::remove_file(&partial);
    }
}
