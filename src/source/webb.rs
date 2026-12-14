//! ESA/Webb image archive, read from the gallery pages of esawebb.org.

use anyhow::{Result, bail};
use chrono::NaiveDate;

use super::text::{js_unescape, plain};
use super::{Image, Source, get_text};

const CDN: &str = "https://cdn.esawebb.org/archives/images";
const CREDIT: &str = "ESA/Webb, NASA & CSA";
const MAX_PAGES: u32 = 20;

pub fn fetch(emit: &mut dyn FnMut(Vec<Image>)) -> Result<()> {
    for page in 1..=MAX_PAGES {
        let url = format!("https://esawebb.org/images/page/{page}/");
        let images = match get_text(&url) {
            Ok(html) => parse(&html),
            Err(err) if page == 1 => return Err(err),
            Err(_) => break,
        };
        if images.is_empty() {
            if page == 1 {
                bail!("esawebb.org listed no images");
            }
            break;
        }
        emit(images);
    }
    Ok(())
}

pub fn parse(html: &str) -> Vec<Image> {
    html.split("id: '")
        .skip(1)
        .filter_map(parse_record)
        .collect()
}

fn parse_record(record: &str) -> Option<Image> {
    let id = record.split('\'').next()?;
    if id.is_empty() || id.contains(['\n', '/', '?', '#']) {
        return None;
    }

    let title = between(record, "title: '", "',\n")
        .or_else(|| between(record, "title: '", "'"))
        .map(|raw| plain(&js_unescape(raw)))
        .unwrap_or_else(|| id.to_string());
    let date = between(record, "potw: '", "'")
        .and_then(|text| NaiveDate::parse_from_str(text, "%d %B %Y").ok());

    Some(Image {
        source: Source::Webb,
        id: id.to_string(),
        title,
        date,
        description: String::new(),
        credit: CREDIT.to_string(),
        preview_url: format!("{CDN}/thumb700x/{id}.jpg"),
        wallpaper_url: format!("{CDN}/large/{id}.jpg"),
    })
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let len = text[from..].find(end)?;
    Some(&text[from..from + len])
}
