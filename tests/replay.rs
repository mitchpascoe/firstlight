//! High-level checks only: real fetched pages replayed through the whole app.
//! Nothing here touches the network or the wallpaper.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{Terminal, backend::TestBackend};

use firstlight::app::App;
use firstlight::preview::PreviewManager;
use firstlight::source::{Image, Source, roman, webb};

const ROMAN: &str = include_str!("fixtures/roman.json");
const WEBB: &str = include_str!("fixtures/webb-page1.html");

fn replay(source: Source) -> Vec<Image> {
    match source {
        Source::Roman => roman::parse(ROMAN),
        Source::Webb => webb::parse(WEBB),
    }
}

struct Harness {
    app: App,
    wallpapers: Arc<Mutex<Vec<String>>>,
}

impl Harness {
    fn new() -> Self {
        let wallpapers = Arc::new(Mutex::new(Vec::new()));
        let record = wallpapers.clone();
        let app = App::new(
            PreviewManager::disabled(),
            Arc::new(|source, emit| {
                emit(replay(source));
                Ok(())
            }),
            Arc::new(move |image| {
                record.lock().unwrap().push(image.wallpaper_url.clone());
                Ok(())
            }),
        );
        let mut harness = Self { app, wallpapers };
        harness.settle();
        harness
    }

    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            self.app.pump();
            if !self.app.is_busy() {
                return;
            }
            assert!(Instant::now() < deadline, "background work never finished");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn press(&mut self, code: KeyCode) {
        self.app.handle_key(KeyEvent::from(code));
    }

    fn type_text(&mut self, text: &str) {
        text.chars().for_each(|c| self.press(KeyCode::Char(c)));
    }

    fn screen(&mut self, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        terminal.backend().to_string()
    }
}

#[test]
fn roman_feed_replays_into_credited_wallpapers() {
    let images = roman::parse(ROMAN);

    assert_eq!(images.len(), 6, "the 7 Dec 2026 release held six images");
    for image in &images {
        assert_eq!(image.date.unwrap().to_string(), "2026-12-07");
        assert!(
            image
                .wallpaper_url
                .starts_with("https://assets.science.nasa.gov/")
        );
        assert!(
            image.credit.contains("NASA"),
            "credit missing on {}",
            image.title
        );
        assert!(
            !image.description.contains(['<', '&']),
            "markup left in {}",
            image.description
        );
    }
    assert!(images.iter().any(|image| image.title == "Orion Nebula"));
}

#[test]
fn webb_titles_come_out_as_plain_text() {
    let images = webb::parse(include_str!("fixtures/webb-page-entities.html"));

    // The real page sends "Webb&#39;s View Around ..." and "ESA/Hubble &amp; ...".
    assert!(images.iter().any(|image| {
        image
            .title
            .starts_with("Webb's View Around the Extremely Red Quasar")
    }));
    for image in &images {
        assert!(
            !image.title.contains(['&', '<', '>']) || image.title.contains(" & "),
            "{}",
            image.title
        );
        assert!(
            !image.title.contains("&#") && !image.title.contains("&amp;"),
            "{}",
            image.title
        );
    }
}

#[test]
fn webb_page_replays_into_unique_images() {
    let images = webb::parse(WEBB);

    assert_eq!(images.len(), 50);
    let mut keys: Vec<String> = images.iter().map(Image::key).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 50);
    assert!(images.iter().all(|image| !image.title.is_empty()));
}

#[test]
fn browse_filter_and_set_a_roman_wallpaper() {
    let mut harness = Harness::new();

    let all = harness.screen(140, 40);
    assert!(all.contains("56 images"), "{all}");
    assert!(
        all.contains("Orion Nebula"),
        "newest dated images lead the list\n{all}"
    );

    harness.press(KeyCode::Tab);
    let roman_only = harness.screen(140, 40);
    assert!(roman_only.contains("6 of 56"), "{roman_only}");

    harness.press(KeyCode::Char('/'));
    harness.type_text("carina");
    harness.press(KeyCode::Enter);
    let filtered = harness.screen(140, 40);
    assert!(filtered.contains("1 of 56"), "{filtered}");
    assert!(
        filtered.contains("Credit:") && filtered.contains("NASA"),
        "{filtered}"
    );

    harness.press(KeyCode::Enter);
    harness.settle();
    let done = harness.screen(140, 40);
    assert!(
        done.contains("Wallpaper set: Carina Nebula Complex"),
        "{done}"
    );

    let wallpapers = harness.wallpapers.lock().unwrap();
    assert_eq!(wallpapers.len(), 1);
    assert!(
        wallpapers[0].ends_with("?w=3840&fit=clip"),
        "{}",
        wallpapers[0]
    );
}

#[test]
fn one_dead_source_leaves_the_other_usable() {
    let mut app = App::new(
        PreviewManager::disabled(),
        Arc::new(|source, emit| match source {
            Source::Roman => anyhow::bail!("science.nasa.gov is down"),
            Source::Webb => {
                emit(replay(source));
                Ok(())
            }
        }),
        Arc::new(|_| Ok(())),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.is_busy() && Instant::now() < deadline {
        app.pump();
    }

    let mut terminal = Terminal::new(TestBackend::new(140, 40)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let screen = terminal.backend().to_string();
    assert!(screen.contains("50 images"), "{screen}");
    assert!(
        screen.contains("Roman: science.nasa.gov is down"),
        "{screen}"
    );
}

fn screen_of(fetcher: firstlight::source::Fetcher) -> String {
    let mut app = App::new(PreviewManager::disabled(), fetcher, Arc::new(|_| Ok(())));
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.is_busy() && Instant::now() < deadline {
        app.pump();
    }
    let mut terminal = Terminal::new(TestBackend::new(140, 40)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    terminal.backend().to_string()
}

#[test]
fn the_last_good_catalogue_survives_going_offline() {
    let dir = std::env::temp_dir().join(format!("firstlight-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let online = firstlight::catalogue::remembering(
        dir.clone(),
        Arc::new(|source, emit| {
            emit(replay(source));
            Ok(())
        }),
    );
    assert!(screen_of(online).contains("56 images"));

    let offline = firstlight::catalogue::remembering(
        dir.clone(),
        Arc::new(|_, _| anyhow::bail!("no route to host")),
    );
    let screen = screen_of(offline);
    std::fs::remove_dir_all(&dir).unwrap();

    assert!(screen.contains("56 images"), "{screen}");
    assert!(screen.contains("Orion Nebula"), "{screen}");
    assert!(
        screen.contains("offline, showing the saved list"),
        "{screen}"
    );
}

#[test]
fn the_pick_of_the_day_is_stable_fresh_first_and_in_range() {
    use chrono::{Days, NaiveDate};
    let mut images = replay(Source::Roman);
    images.extend(replay(Source::Webb));
    firstlight::source::sort(&mut images);
    let release = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();

    for offset in 0..=3 {
        let day = release + Days::new(offset);
        assert_eq!(
            firstlight::source::pick_for(day, &images),
            Some(0),
            "day {day}"
        );
    }

    let mut rng = Rng(7);
    for _ in 0..500 {
        let day = release + Days::new(4 + rng.next(4000) as u64);
        let len = 1 + rng.next(images.len());
        let pick = firstlight::source::pick_for(day, &images[..len]).unwrap();
        assert!(pick < len);
        assert_eq!(
            firstlight::source::pick_for(day, &images[..len]),
            Some(pick)
        );
        if len > 1 {
            let next = firstlight::source::pick_for(day + Days::new(1), &images[..len]);
            assert_ne!(
                next,
                Some(pick),
                "the pick must change overnight ({day}, {len} images)"
            );
        }
    }
    assert_eq!(firstlight::source::pick_for(release, &[]), None);
}

/// Small deterministic generator, so a failing seed can be replayed.
struct Rng(u64);

impl Rng {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below
    }
}

#[test]
fn any_keys_at_any_size_keep_the_screen_drawable() {
    let keys = [
        KeyCode::Char('j'),
        KeyCode::Char('k'),
        KeyCode::Char('g'),
        KeyCode::Char('G'),
        KeyCode::Char('r'),
        KeyCode::Char('t'),
        KeyCode::Char('/'),
        KeyCode::Char('a'),
        KeyCode::Char('z'),
        KeyCode::Tab,
        KeyCode::BackTab,
        KeyCode::Esc,
        KeyCode::Enter,
        KeyCode::Backspace,
        KeyCode::PageDown,
        KeyCode::PageUp,
        KeyCode::Up,
        KeyCode::Down,
    ];

    for seed in 0..40 {
        let mut rng = Rng(seed);
        let mut harness = Harness::new();
        for step in 0..60 {
            harness.press(keys[rng.next(keys.len())]);
            let (width, height) = (1 + rng.next(200) as u16, 1 + rng.next(60) as u16);
            harness.screen(width, height);
            harness.settle();
            // Every wallpaper request must be for an image the catalogue holds.
            let known = |url: &String| {
                Source::ALL
                    .iter()
                    .any(|s| replay(*s).iter().any(|i| &i.wallpaper_url == url))
            };
            assert!(
                harness.wallpapers.lock().unwrap().iter().all(known),
                "seed {seed} step {step}"
            );
        }
    }
}

#[test]
fn parsers_survive_truncated_and_garbled_input() {
    for seed in 0..200 {
        let mut rng = Rng(seed);
        for text in [ROMAN, WEBB] {
            let mut cut = rng.next(text.len());
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            let garbled = format!("{}{}", &text[cut..], &text[..cut]);
            for input in [&text[..cut], &text[cut..], garbled.as_str()] {
                for image in roman::parse(input).into_iter().chain(webb::parse(input)) {
                    assert!(
                        image
                            .key()
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    );
                    assert!(image.wallpaper_url.starts_with("https://"), "seed {seed}");
                }
            }
        }
    }
}
