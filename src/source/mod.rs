pub mod roman;
mod text;
pub mod webb;

use std::time::Duration;

use anyhow::Result;
use chrono::NaiveDate;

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
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
            .collect();
        format!("{}_{id}", self.source.name().to_lowercase())
    }
}

/// Newest first. Images without a date keep their source order, after the dated ones.
pub fn sort(images: &mut [Image]) {
    images.sort_by(|a, b| b.date.cmp(&a.date));
}

pub fn http() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(concat!("firstlight/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn get_text(url: &str) -> Result<String> {
    Ok(http().get(url).call()?.body_mut().read_to_string()?)
}
