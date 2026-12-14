use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc;
use std::thread;

use ratatui_image::picker::Picker;
use ratatui_image::protocol::StatefulProtocol;

use crate::cache;

/// Decoded previews kept in memory. Older ones reload from the disk cache.
const KEEP: usize = 24;

type Decoded = (String, Option<image::DynamicImage>);

pub struct PreviewManager {
    picker: Option<Picker>,
    cache: HashMap<String, StatefulProtocol>,
    order: VecDeque<String>,
    pending: HashSet<String>,
    failed: HashSet<String>,
    tx: mpsc::Sender<Decoded>,
    rx: mpsc::Receiver<Decoded>,
}

#[derive(PartialEq)]
pub enum PreviewState {
    Ready,
    Loading,
    Failed,
    Off,
}

impl Default for PreviewManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewManager {
    /// Asks the terminal which image protocol it speaks. Call before the first draw.
    pub fn new() -> Self {
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
        Self::with_picker(Some(picker))
    }

    /// Draws no previews and never touches the network.
    pub fn disabled() -> Self {
        Self::with_picker(None)
    }

    fn with_picker(picker: Option<Picker>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            picker,
            cache: HashMap::new(),
            order: VecDeque::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
        }
    }

    pub fn state(&self, key: &str) -> PreviewState {
        if self.picker.is_none() {
            PreviewState::Off
        } else if self.cache.contains_key(key) {
            PreviewState::Ready
        } else if self.failed.contains(key) {
            PreviewState::Failed
        } else {
            PreviewState::Loading
        }
    }

    pub fn ensure_loaded(&mut self, key: &str, url: &str) {
        let Some(picker) = &self.picker else { return };

        while let Ok((done, decoded)) = self.rx.try_recv() {
            self.pending.remove(&done);
            match decoded {
                Some(img) => {
                    self.cache
                        .insert(done.clone(), picker.new_resize_protocol(img));
                    self.order.push_back(done);
                }
                None => {
                    self.failed.insert(done);
                }
            }
        }
        while self.order.len() > KEEP {
            if let Some(old) = self.order.pop_front() {
                self.cache.remove(&old);
            }
        }

        if self.cache.contains_key(key) || self.pending.contains(key) || self.failed.contains(key) {
            return;
        }

        self.pending.insert(key.to_string());
        let tx = self.tx.clone();
        let key = key.to_string();
        let url = url.to_string();

        thread::spawn(move || {
            let decoded = cache::download(&url, "prev", &key)
                .ok()
                .and_then(|path| image::ImageReader::open(path).ok())
                .and_then(|reader| reader.with_guessed_format().ok())
                .and_then(|reader| reader.decode().ok());
            let _ = tx.send((key, decoded));
        });
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut StatefulProtocol> {
        self.cache.get_mut(key)
    }
}
