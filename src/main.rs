use std::collections::HashSet;
use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

use firstlight::app::App;
use firstlight::preview::PreviewManager;
use firstlight::source::{self, Fetcher, Image, Source};
use firstlight::wallpaper;
use firstlight::{cache, catalogue};

const USAGE: &str = "\
Browse telescope images and set one as the macOS wallpaper.

  firstlight                  browse
  firstlight today [SOURCE]   set the pick of the day: a new release, else one image a day
  firstlight latest [SOURCE]  set the newest image as the wallpaper
  firstlight random [SOURCE]  set a random image as the wallpaper
  firstlight list [SOURCE]    print the catalogue

SOURCE is roman or webb. Leave it out for both.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    let result = match args.as_slice() {
        [] => browse(),
        ["today", source @ ..] => catalogue(source).and_then(|images| {
            let today = chrono::Local::now().date_naive();
            set(source::pick_for(today, &images).map(|index| &images[index]))
        }),
        ["latest", source @ ..] => catalogue(source).and_then(|images| set(images.first())),
        ["random", source @ ..] => catalogue(source).and_then(|images| set(random(&images))),
        ["list", source @ ..] => catalogue(source).map(|images| print_rows(&images)),
        ["help" | "-h" | "--help"] => {
            print!("{USAGE}");
            Ok(())
        }
        _ => {
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("firstlight: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn browse() -> Result<()> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        ratatui::restore();
        hook(info);
    }));

    let mut terminal = ratatui::init();
    let mut app = App::new(
        PreviewManager::new(),
        fetcher(),
        Arc::new(wallpaper::set_from),
    );
    let result = app.run(&mut terminal);
    ratatui::restore();
    result
}

/// The live sources, with the last good catalogue kept on disk for offline starts.
fn fetcher() -> Fetcher {
    let live: Fetcher = Arc::new(|source, emit| source.fetch(emit));
    match cache::dir() {
        Ok(dir) => catalogue::remembering(dir, live),
        Err(_) => live,
    }
}

fn catalogue(args: &[&str]) -> Result<Vec<Image>> {
    let sources = match args {
        [] => Source::ALL.to_vec(),
        [name] => vec![Source::parse(name).with_context(|| format!("unknown source \"{name}\""))?],
        _ => bail!("give one source at most"),
    };

    let mut images = Vec::new();
    for source in &sources {
        let fetched = fetcher()(*source, &mut |batch| images.extend(batch));
        match fetched {
            Err(err) if sources.len() == 1 => return Err(err),
            Err(err) => eprintln!("firstlight: {} skipped: {err:#}", source.name()),
            Ok(()) => {}
        }
    }
    let mut seen = HashSet::new();
    images.retain(|image| seen.insert(image.key()));
    source::sort(&mut images);
    Ok(images)
}

fn set(image: Option<&Image>) -> Result<()> {
    let image = image.context("no images found")?;
    wallpaper::set_from(image)?;
    println!(
        "Wallpaper set: {} ({}). Credit: {}",
        image.title,
        image.source.name(),
        image.credit
    );
    Ok(())
}

fn random(images: &[Image]) -> Option<&Image> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos() as usize);
    images.get(nanos % images.len().max(1))
}

fn print_rows(images: &[Image]) {
    let mut out = std::io::stdout().lock();
    for image in images {
        let date = image.date.map(|date| date.to_string()).unwrap_or_default();
        let (source, title, url) = (image.source.name(), &image.title, &image.wallpaper_url);
        // Stop quietly when the reader goes away, as in `firstlight list | head`.
        if writeln!(out, "{date}\t{source}\t{title}\t{url}").is_err() {
            return;
        }
    }
}
