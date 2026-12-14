//! NASA's Nancy Grace Roman Space Telescope image releases.
//!
//! science.nasa.gov is WordPress. Its REST API lists the releases filed under
//! "Roman Images", each with its full-size image and NASA's credit line.

use anyhow::{Context, Result};
use chrono::NaiveDate;
use serde_json::Value;

use super::text::plain;
use super::{Image, Source, get_text};

const ROMAN_IMAGES_TERM: u32 = 22809;
const ASSET_HOST: &str = "https://assets.science.nasa.gov/";
const PER_PAGE: usize = 100;
const MAX_PAGES: u32 = 10;
const DEFAULT_CREDIT: &str = "NASA, STScI";

pub fn fetch(emit: &mut dyn FnMut(Vec<Image>)) -> Result<()> {
    for page in 1..=MAX_PAGES {
        let url = format!(
            "https://science.nasa.gov/wp-json/wp/v2/stma?science-org={ROMAN_IMAGES_TERM}\
             &per_page={PER_PAGE}&page={page}&orderby=date&order=desc&_embed=wp:featuredmedia\
             &_fields=date,slug,title,excerpt,_links.wp:featuredmedia,_embedded"
        );
        let posts: Value = match get_text(&url) {
            Ok(json) => serde_json::from_str(&json).context("science.nasa.gov sent bad JSON")?,
            Err(err) if page == 1 => return Err(err),
            Err(_) => break,
        };
        let count = posts.as_array().map_or(0, Vec::len);
        emit(parse_posts(&posts));
        if count < PER_PAGE {
            break;
        }
    }
    Ok(())
}

pub fn parse(json: &str) -> Vec<Image> {
    serde_json::from_str(json)
        .map(|posts| parse_posts(&posts))
        .unwrap_or_default()
}

fn parse_posts(posts: &Value) -> Vec<Image> {
    posts
        .as_array()
        .map(|posts| posts.iter().filter_map(parse_post).collect())
        .unwrap_or_default()
}

fn parse_post(post: &Value) -> Option<Image> {
    let media = &post["_embedded"]["wp:featuredmedia"][0];
    let image_url = media["source_url"].as_str()?;
    // The resize parameters below belong to NASA's asset server, so skip anything else.
    if !image_url.starts_with(ASSET_HOST) || image_url.contains(['?', '#']) {
        return None;
    }

    let id = post["slug"].as_str().filter(|slug| !slug.is_empty())?;
    let title = plain(post["title"]["rendered"].as_str()?);
    let date = post["date"]
        .as_str()
        .and_then(|date| date.get(..10))
        .and_then(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok());
    let credit = Some(plain(media["credits"].as_str().unwrap_or_default()))
        .filter(|credit| !credit.is_empty())
        .unwrap_or_else(|| DEFAULT_CREDIT.to_string());

    Some(Image {
        source: Source::Roman,
        id: id.to_string(),
        title,
        date,
        description: plain(post["excerpt"]["rendered"].as_str().unwrap_or_default()),
        credit,
        preview_url: format!("{image_url}?w=700&fit=clip"),
        wallpaper_url: format!("{image_url}?w=3840&fit=clip"),
    })
}
