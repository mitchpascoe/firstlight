pub mod roman;
mod text;
pub mod webb;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use chrono::NaiveDate;
use serde_json::{Value, json};

/// Fetches one source's catalogue, handing over each batch as it arrives.
pub type Fetcher = Arc<dyn Fn(Source, &mut dyn FnMut(Vec<Image>)) -> Result<()> + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Roman,
    Webb,
}

impl Source {
    pub const ALL: [Source; 2] = [Source::Roman, Source::Webb];

    pub fn name(self) -> &'static str {
        match self {
            Source::Roman => "Roman",
            Source::Webb => "Webb",
        }
    }

    pub fn parse(name: &str) -> Option<Source> {
        Source::ALL
            .into_iter()
            .find(|source| source.name().eq_ignore_ascii_case(name))
    }

    /// Fetches the source's catalogue, handing over each batch as it arrives.
    pub fn fetch(self, emit: &mut dyn FnMut(Vec<Image>)) -> Result<()> {
        match self {
            Source::Roman => roman::fetch(emit),
            Source::Webb => webb::fetch(emit),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Image {
    pub source: Source,
    pub id: String,
    pub title: String,
    pub date: Option<NaiveDate>,
    pub description: String,
    pub credit: String,
    pub preview_url: String,
    pub wallpaper_url: String,
}

impl Image {
    /// A name that is unique across sources and safe to use in a file name.
    pub fn key(&self) -> String {
        let id: String = self
            .id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("{}_{id}", self.source.name().to_lowercase())
    }
}

impl Image {
    pub fn to_json(&self) -> Value {
        json!({
            "source": self.source.name(),
            "id": self.id,
            "title": self.title,
            "date": self.date.map(|date| date.to_string()),
            "description": self.description,
            "credit": self.credit,
            "preview_url": self.preview_url,
            "wallpaper_url": self.wallpaper_url,
        })
    }

    pub fn from_json(value: &Value) -> Option<Image> {
        let text = |field: &str| value[field].as_str().map(str::to_string);
        Some(Image {
            source: Source::parse(value["source"].as_str()?)?,
            id: text("id")?,
            title: text("title")?,
            date: value["date"].as_str().and_then(|date| date.parse().ok()),
            description: text("description")?,
            credit: text("credit")?,
            preview_url: text("preview_url").filter(|url| url.starts_with("https://"))?,
            wallpaper_url: text("wallpaper_url").filter(|url| url.starts_with("https://"))?,
        })
    }
}

/// Newest first. Images without a date keep their source order, after the dated ones.
pub fn sort(images: &mut [Image]) {
    images.sort_by(|a, b| b.date.cmp(&a.date));
}

/// Catalogue pages are small. Give up early so a slow site reads as down, not as a hang.
const PAGE_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

/// How long a new release stays the pick of the day.
const FRESH_DAYS: i64 = 3;

/// The pick for `day`, as an index into a list that `sort` has ordered.
///
/// A release from the last few days wins: that is the first light worth seeing.
/// Otherwise the pick walks through the catalogue, one image a day.
pub fn pick_for(day: NaiveDate, images: &[Image]) -> Option<usize> {
    let newest = images.first()?;
    let age = newest.date.map(|released| (day - released).num_days());
    if matches!(age, Some(0..=FRESH_DAYS)) {
        return Some(0);
    }
    let days = day.signed_duration_since(NaiveDate::default()).num_days();
    Some(days.rem_euclid(images.len() as i64) as usize)
}

pub fn http() -> ureq::Agent {
    agent(DOWNLOAD_TIMEOUT)
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(concat!("firstlight/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn get_text(url: &str) -> Result<String> {
    Ok(agent(PAGE_TIMEOUT)
        .get(url)
        .call()?
        .body_mut()
        .read_to_string()?)
}
