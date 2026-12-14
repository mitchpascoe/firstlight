use std::collections::HashSet;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{DefaultTerminal, Frame};

use crate::preview::PreviewManager;
use crate::source::{self, Fetcher, Image, Source};
use crate::ui;

/// Makes an image the wallpaper.
pub type Setter = Arc<dyn Fn(&Image) -> Result<()> + Send + Sync>;

/// A preview loads once the selection has rested this long, so holding `j` costs nothing.
const PREVIEW_DELAY: Duration = Duration::from_millis(120);
const PAGE: usize = 10;

enum Msg {
    Images(Vec<Image>),
    SourceDone(Source, Result<(), String>),
    WallpaperDone(String, Result<(), String>),
}

pub(crate) enum Status {
    None,
    Working(String),
    Done(String),
    Failed(String),
}

pub struct App {
    pub(crate) images: Vec<Image>,
    seen: HashSet<String>,
    pub(crate) loading: Vec<Source>,
    pub(crate) selected: usize,
    selected_at: Instant,
    pub(crate) source: Option<Source>,
    pub(crate) filter: String,
    pub(crate) filtering: bool,
    pub(crate) status: Status,
    setting: bool,
    pub(crate) preview: PreviewManager,
    setter: Setter,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    should_exit: bool,
}

impl App {
    /// Starts loading every source in the background and returns at once.
    pub fn new(preview: PreviewManager, fetcher: Fetcher, setter: Setter) -> Self {
        let (tx, rx) = mpsc::channel();

        for source in Source::ALL {
            let (tx, fetcher) = (tx.clone(), fetcher.clone());
            thread::spawn(move || {
                let result = fetcher(source, &mut |images| {
                    let _ = tx.send(Msg::Images(images));
                });
                let _ = tx.send(Msg::SourceDone(source, result.map_err(|e| format!("{e:#}"))));
            });
        }

        Self {
            images: Vec::new(),
            seen: HashSet::new(),
            loading: Source::ALL.to_vec(),
            selected: 0,
            selected_at: Instant::now(),
            source: None,
            filter: String::new(),
            filtering: false,
            status: Status::None,
            setting: false,
            preview,
            setter,
            tx,
            rx,
            should_exit: false,
        }
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        while !self.should_exit {
            self.pump();
            terminal.draw(|frame| self.draw(frame))?;

            if event::poll(Duration::from_millis(50))? {
                if let Event::Key(key) = event::read()? {
                    if key.kind != KeyEventKind::Release {
                        self.handle_key(key);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        ui::draw(self, frame);
    }

    /// Takes in whatever the background threads have finished.
    pub fn pump(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Images(images) => self.add_images(images),
                Msg::SourceDone(source, result) => {
                    self.loading.retain(|s| *s != source);
                    if let Err(err) = result {
                        self.status = Status::Failed(format!("{}: {err}", source.name()));
                    }
                }
                Msg::WallpaperDone(title, result) => {
                    self.setting = false;
                    self.status = match result {
                        Ok(()) => Status::Done(format!("Wallpaper set: {title}")),
                        Err(err) => Status::Failed(err),
                    };
                }
            }
        }
    }

    /// True while a catalogue or a wallpaper is still on its way.
    pub fn is_busy(&self) -> bool {
        self.setting || !self.loading.is_empty()
    }

    fn add_images(&mut self, images: Vec<Image>) {
        let current = self.current().map(Image::key);

        for image in images {
            if self.seen.insert(image.key()) {
                self.images.push(image);
            }
        }
        source::sort(&mut self.images);

        // New arrivals sort in above the cursor. Stay on the same image unless
        // the cursor still rests at the top, where the newest image belongs.
        if self.selected > 0 {
            if let Some(key) = current {
                let visible = self.visible();
                if let Some(pos) = visible.iter().position(|&i| self.images[i].key() == key) {
                    self.selected = pos;
                }
            }
        }
    }

    pub(crate) fn visible(&self) -> Vec<usize> {
        let query = self.filter.to_lowercase();
        self.images
            .iter()
            .enumerate()
            .filter(|(_, img)| self.source.is_none_or(|source| img.source == source))
            .filter(|(_, img)| query.is_empty() || img.title.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect()
    }

    pub(crate) fn current(&self) -> Option<&Image> {
        self.visible().get(self.selected).map(|&i| &self.images[i])
    }

    pub(crate) fn selection_rested(&self) -> bool {
        self.selected_at.elapsed() >= PREVIEW_DELAY
    }

    pub(crate) fn clamp_selection(&mut self, len: usize) {
        self.selected = self.selected.min(len.saturating_sub(1));
    }

    fn select(&mut self, index: usize) {
        let last = self.visible().len().saturating_sub(1);
        let index = index.min(last);
        if index != self.selected {
            self.selected = index;
            self.selected_at = Instant::now();
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_exit = true;
        } else if self.filtering {
            self.handle_filter_key(key);
        } else {
            self.handle_browse_key(key);
        }
    }

    fn handle_browse_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.should_exit = true,
            KeyCode::Char('j') | KeyCode::Down => self.select(self.selected.saturating_add(1)),
            KeyCode::Char('k') | KeyCode::Up => self.select(self.selected.saturating_sub(1)),
            KeyCode::PageDown => self.select(self.selected.saturating_add(PAGE)),
            KeyCode::PageUp => self.select(self.selected.saturating_sub(PAGE)),
            KeyCode::Char('g') | KeyCode::Home => self.select(0),
            KeyCode::Char('G') | KeyCode::End => self.select(usize::MAX),
            KeyCode::Char('r') => self.select_random(),
            KeyCode::Char('t') => self.select_today(),
            KeyCode::Tab => self.cycle_source(true),
            KeyCode::BackTab => self.cycle_source(false),
            KeyCode::Char('/') => {
                self.filtering = true;
                self.status = Status::None;
            }
            KeyCode::Esc => {
                self.filter.clear();
                self.select(0);
            }
            KeyCode::Enter => self.set_wallpaper(),
            _ => {}
        }
    }

    fn handle_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.filtering = false;
                self.filter.clear();
            }
            KeyCode::Enter | KeyCode::Down | KeyCode::Tab => self.filtering = false,
            KeyCode::Backspace => {
                self.filter.pop();
            }
            KeyCode::Char(c) => self.filter.push(c),
            _ => return,
        }
        self.select(0);
    }

    fn cycle_source(&mut self, forward: bool) {
        let mut tabs = vec![None];
        tabs.extend(Source::ALL.map(Some));
        let at = tabs.iter().position(|tab| *tab == self.source).unwrap_or(0);
        let step = if forward { 1 } else { tabs.len() - 1 };
        self.source = tabs[(at + step) % tabs.len()];
        self.select(0);
    }

    /// Clears the filters and jumps to the pick of the day.
    fn select_today(&mut self) {
        self.filter.clear();
        self.source = None;
        if let Some(index) = source::pick_for(chrono::Local::now().date_naive(), &self.images) {
            self.select(index);
            self.status = Status::Done(format!("Today's pick: {}", self.images[index].title));
        }
    }

    fn select_random(&mut self) {
        let len = self.visible().len();
        if len > 1 {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.subsec_nanos() as usize);
            // Never land on the current image again.
            self.select((self.selected + 1 + nanos % (len - 1)) % len);
        }
    }

    fn set_wallpaper(&mut self) {
        if self.setting {
            return;
        }
        let Some(image) = self.current().cloned() else {
            return;
        };

        self.setting = true;
        self.status = Status::Working(format!("Fetching {}", image.title));
        let (tx, setter) = (self.tx.clone(), self.setter.clone());
        thread::spawn(move || {
            let result = setter(&image).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::WallpaperDone(image.title, result));
        });
    }
}
