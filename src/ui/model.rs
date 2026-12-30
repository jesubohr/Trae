//! Downloader application state and background work.

use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::cookies::CookieBrowser;
use crate::media::{DEFAULT_HEIGHTS, Entry, Format, Kind, Resolved};
use crate::process::Cancel;
use crate::queue::{EnqueueError, Job, Manager};
use crate::tools::{self, Tool, Tools};
use crate::{thumbs, ytdlp};

const NOTICE_SECONDS: u64 = 4;
const MAX_HEIGHT_CHIPS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Results,
    Queue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup {
    Idle,
    Busy,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub entry: Entry,
    pub selected: bool,
}

enum Event {
    Resolved {
        seq: u64,
        result: Result<Resolved, String>,
    },
    Tools(Result<Tools, Vec<Tool>>),
    Thumb {
        url: String,
        path: PathBuf,
    },
}

pub struct Model {
    pub config: Config,
    pub tools: Result<Tools, Vec<Tool>>,
    pub jobs: Vec<Job>,
    pub tab: Tab,
    pub settings_open: bool,
    pub lookup: Lookup,
    pub results: Vec<Row>,
    /// Heights of a single resolved video. Empty when unknown.
    pub heights: Vec<u32>,
    pub thumbs: HashMap<String, PathBuf>,
    thumb_requests: async_channel::Sender<String>,
    thumbs_requested: HashSet<String>,
    pub notice: Option<String>,

    config_writer: std::sync::mpsc::Sender<Config>,
    manager: Manager,
    changed: super::inbox::Inbox<()>,
    events_tx: async_channel::Sender<Event>,
    events_rx: super::inbox::Inbox<Event>,
    lookup_cancel: Option<Cancel>,
    lookup_seq: u64,
    pub(super) notice_until: Option<Instant>,
}

impl Model {
    pub fn new(manager: Manager, changed: async_channel::Receiver<()>) -> Self {
        let config = Config::load();
        let tools = tools::locate();
        let jobs = manager.snapshot();
        let (events_tx, events_rx) = async_channel::unbounded();
        let tab = if jobs.is_empty() {
            Tab::Results
        } else {
            Tab::Queue
        };
        let (config_writer, saves) = std::sync::mpsc::channel::<Config>();
        thread::spawn(move || {
            while let Ok(config) = saves.recv() {
                saves.try_iter().last().unwrap_or(config).save();
            }
        });
        // A restored queue can contain hundreds of covers. Bound the concurrent requests.
        let (thumb_requests, requests) = async_channel::unbounded::<String>();
        for _ in 0..3 {
            let requests = requests.clone();
            let tx = events_tx.clone();
            thread::spawn(move || {
                while let Ok(url) = requests.recv_blocking() {
                    if let Some(path) = thumbs::fetch(&url) {
                        let _ = tx.try_send(Event::Thumb { url, path });
                    }
                }
            });
        }
        let mut model = Self {
            thumb_requests,
            config_writer,
            config,
            tools,
            jobs,
            tab,
            settings_open: false,
            lookup: Lookup::Idle,
            results: Vec::new(),
            heights: Vec::new(),
            thumbs: HashMap::new(),
            thumbs_requested: HashSet::new(),
            notice: None,
            manager,
            changed: changed.into(),
            events_tx,
            events_rx: events_rx.into(),
            lookup_cancel: None,
            lookup_seq: 0,
            notice_until: None,
        };
        model.request_job_thumbs();
        thread::spawn(thumbs::prune);
        model
    }

    /// Handles finished background work and queue updates.
    /// Returns true when visible state changed.
    pub fn poll(&mut self, waker: &std::task::Waker) -> bool {
        let mut changed = false;

        while self.changed.next(waker).is_some() {
            self.jobs = self.manager.snapshot();
            self.request_job_thumbs();
            changed = true;
        }

        while let Some(event) = self.events_rx.next(waker) {
            match event {
                Event::Resolved { seq, result } => {
                    if self.lookup_seq == seq {
                        self.on_resolved(result);
                        changed = true;
                    }
                }
                Event::Tools(found) => {
                    self.tools = found;
                    changed = true;
                }
                Event::Thumb { url, path } => {
                    if self.thumbs.insert(url, path).is_none() {
                        changed = true;
                    }
                }
            }
        }

        if self
            .notice_until
            .is_some_and(|until| Instant::now() >= until)
        {
            self.notice = None;
            self.notice_until = None;
            changed = true;
        }

        changed
    }

    pub fn submit(&mut self, query: String) {
        let Some(query) = ytdlp::Query::parse(&query) else {
            return;
        };
        let Ok(tools) = self.tools.clone() else {
            return;
        };
        if let Some(previous) = self.lookup_cancel.take() {
            previous.cancel();
        }
        let cancel = Cancel::default();
        self.lookup_cancel = Some(cancel.clone());
        self.lookup_seq += 1;
        let seq = self.lookup_seq;
        self.lookup = Lookup::Busy;
        self.tab = Tab::Results;
        self.settings_open = false;

        let cookies = self.config.cookies;
        let tx = self.events_tx.clone();
        thread::spawn(move || {
            let result = ytdlp::resolve(&tools, &query, cookies, &cancel);
            let _ = tx.try_send(Event::Resolved { seq, result });
        });
    }

    pub fn ready(&self) -> bool {
        self.tools.is_ok()
    }

    pub fn missing_tools(&self) -> Vec<Tool> {
        match &self.tools {
            Ok(_) => Vec::new(),
            Err(missing) => missing.clone(),
        }
    }

    pub fn missing_tool_names(&self) -> Vec<String> {
        self.missing_tools()
            .into_iter()
            .map(|tool| tool.name().to_string())
            .collect()
    }

    pub fn missing_tools_message(&self) -> Option<String> {
        let names = self.missing_tool_names();
        if names.is_empty() {
            None
        } else {
            Some(format!(
                "Missing {}. Run Install tools from the Start menu.",
                names.join(", ")
            ))
        }
    }

    pub fn recheck_tools(&mut self) {
        let tx = self.events_tx.clone();
        thread::spawn(move || {
            let _ = tx.try_send(Event::Tools(tools::locate()));
        });
    }

    /// Heights offered as chips. Real formats win over the default ladder.
    pub fn video_options(&self) -> Vec<u32> {
        let source: &[u32] = if self.heights.is_empty() {
            &DEFAULT_HEIGHTS
        } else {
            &self.heights
        };
        source.iter().copied().take(MAX_HEIGHT_CHIPS).collect()
    }

    /// The saved height when it is offered, otherwise the best quality.
    pub fn selected_height(&self) -> Option<u32> {
        self.config
            .video_height
            .filter(|h| self.video_options().contains(h))
    }

    pub fn format(&self) -> Format {
        match self.config.kind {
            Kind::Audio => Format::Mp3 {
                kbps: self.config.mp3_kbps,
            },
            Kind::Video => Format::Video {
                max_height: self.selected_height(),
            },
        }
    }

    pub fn set_kind(&mut self, kind: Kind) {
        self.config.kind = kind;
        self.save_config();
    }

    pub fn set_mp3_kbps(&mut self, kbps: u32) {
        self.config.mp3_kbps = kbps;
        self.save_config();
    }

    pub fn set_video_height(&mut self, height: Option<u32>) {
        self.config.video_height = height;
        self.save_config();
    }

    pub fn toggle_always_on_top(&mut self) {
        self.config.always_on_top = !self.config.always_on_top;
        self.save_config();
    }

    pub fn toggle_browser_cookies(&mut self) {
        self.config.cookies.enabled = !self.config.cookies.enabled;
        self.save_config();
    }

    pub fn set_cookie_browser(&mut self, browser: CookieBrowser) {
        self.config.cookies.browser = browser;
        self.save_config();
    }

    pub fn set_folder(&mut self, kind: Kind, path: PathBuf) {
        match kind {
            Kind::Audio => self.config.audio_dir = path,
            Kind::Video => self.config.video_dir = path,
        }
        self.save_config();
    }

    pub fn selected_count(&self) -> usize {
        self.results.iter().filter(|row| row.selected).count()
    }

    pub fn all_selected(&self) -> bool {
        self.selected_count() == self.results.len()
    }

    pub fn toggle_result(&mut self, index: usize) {
        if let Some(row) = self.results.get_mut(index) {
            row.selected = !row.selected;
        }
    }

    pub fn toggle_all_results(&mut self) {
        let selected = !self.all_selected();
        for row in &mut self.results {
            row.selected = selected;
        }
    }

    pub fn download_selected(&mut self) {
        let format = self.format();
        let dir = self.config.dir_for(format.kind()).clone();
        let (mut added, mut duplicates) = (0, 0);
        for row in self.results.iter_mut().filter(|row| row.selected) {
            match self.manager.enqueue(row.entry.clone(), format, dir.clone()) {
                Ok(_) => added += 1,
                Err(EnqueueError::Duplicate) => duplicates += 1,
            }
            row.selected = false;
        }
        if added > 0 {
            self.tab = Tab::Queue;
        }
        self.sync_jobs();
        let message = match (added, duplicates) {
            (0, 0) => return,
            (0, _) => "Already in the queue".to_string(),
            (n, 0) => format!("Added {n}"),
            (n, d) => format!("Added {n}, {d} already in the queue"),
        };
        self.show_notice(message);
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
    }

    pub fn toggle_settings(&mut self) {
        self.settings_open = !self.settings_open;
    }

    pub fn cancel_job(&mut self, id: u64) {
        self.manager.cancel(id);
        self.sync_jobs();
    }

    pub fn retry_job(&mut self, id: u64) {
        self.manager.retry(id);
        self.sync_jobs();
    }

    pub fn remove_job(&mut self, id: u64) {
        self.manager.remove(id);
        self.sync_jobs();
    }

    pub fn clear_finished(&mut self) {
        self.manager.clear_finished();
        self.sync_jobs();
    }

    pub fn reveal(&self, path: PathBuf) {
        thread::spawn(move || reveal_in_explorer(&path));
    }

    pub fn shutdown(&mut self) {
        if let Some(cancel) = self.lookup_cancel.take() {
            cancel.cancel();
        }
        self.manager.shutdown();
    }

    pub fn show_notice(&mut self, text: String) {
        self.notice = Some(text);
        self.notice_until = Some(Instant::now() + Duration::from_secs(NOTICE_SECONDS));
    }

    fn on_resolved(&mut self, result: Result<Resolved, String>) {
        self.lookup_cancel = None;
        match result {
            Err(message) => self.lookup = Lookup::Failed(message),
            Ok(resolved) if resolved.entries.is_empty() => {
                self.lookup = Lookup::Failed("Nothing found".to_string());
            }
            Ok(resolved) => {
                self.lookup = Lookup::Idle;
                // A single video is ready to download. A list needs a choice.
                let single = resolved.entries.len() == 1;
                self.heights = resolved.heights;
                self.results = resolved
                    .entries
                    .into_iter()
                    .map(|entry| Row {
                        entry,
                        selected: single,
                    })
                    .collect();
                let urls: Vec<String> = self
                    .results
                    .iter()
                    .filter_map(|row| row.entry.thumbnail.clone())
                    .collect();
                for url in urls {
                    self.request_thumb(&url);
                }
            }
        }
    }

    fn sync_jobs(&mut self) {
        self.jobs = self.manager.snapshot();
        self.request_job_thumbs();
    }

    fn save_config(&self) {
        let _ = self.config_writer.send(self.config.clone());
    }

    fn request_thumb(&mut self, url: &str) {
        if !self.thumbs_requested.insert(url.to_string()) {
            return;
        }
        let _ = self.thumb_requests.try_send(url.to_string());
    }

    fn request_job_thumbs(&mut self) {
        let urls: Vec<String> = self
            .jobs
            .iter()
            .filter_map(|job| job.entry.thumbnail.clone())
            .collect();
        for url in urls {
            self.request_thumb(&url);
        }
    }
}

/// Opens Explorer with the file selected. Falls back to the folder.
fn reveal_in_explorer(path: &Path) {
    let mut cmd = std::process::Command::new("explorer.exe");
    if path.is_file() {
        // Explorer needs the quotes around the path only, not around the whole argument.
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
    } else if let Some(dir) = path.parent() {
        cmd.arg(dir);
    }
    let _ = cmd.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, task::Waker};

    #[test]
    fn late_results_cannot_replace_a_newer_search() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = async_channel::bounded(1);
        let manager = Manager::new(
            Arc::new(ytdlp::YtDlpRunner),
            dir.path().join("queue.json"),
            tx,
        );
        let mut model = Model::new(manager, rx);
        model.lookup_seq = 2;
        model.lookup = Lookup::Busy;
        model.config.video_height = Some(1080);
        let entry = Entry {
            id: "one".into(),
            title: "First".into(),
            url: "https://example.org/one".into(),
            channel: None,
            duration_secs: None,
            thumbnail: None,
        };
        model
            .events_tx
            .try_send(Event::Resolved {
                seq: 2,
                result: Ok(Resolved {
                    entries: vec![entry.clone()],
                    heights: vec![720, 480],
                }),
            })
            .unwrap();
        model
            .events_tx
            .try_send(Event::Resolved {
                seq: 1,
                result: Err("old search".into()),
            })
            .unwrap();
        assert!(model.poll(Waker::noop()));
        assert_eq!(model.lookup, Lookup::Idle);
        assert_eq!(model.selected_count(), 1);
        assert_eq!(model.selected_height(), None);
        model.on_resolved(Ok(Resolved {
            entries: vec![entry.clone(), entry],
            heights: vec![],
        }));
        assert_eq!(model.selected_count(), 0);
        model.toggle_all_results();
        assert_eq!(model.selected_count(), 2);
    }
}
