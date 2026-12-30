use super::{
    base::{ButtonVariant, Size, Theme},
    button::Button,
    checkbox::Checkbox,
    icons,
    input::Input,
    lists,
    model::{Model, Tab},
    segmented_control::SegmentedControl,
};
use crate::{
    cookies,
    media::{Kind, MP3_BITRATES},
    queue::Manager,
    storage,
    tray::{self, Tray, TrayAction},
    win, ytdlp,
};
use rune::{AppSpec, Cx, El, FileDialogOptions, TextEdit, Tx, col, el, row, text};
use std::{sync::Arc, time::Duration};

pub(super) struct App {
    pub model: Model,
    pub theme: Theme,
    pub images: Option<rune::ImageCache>,
    logo: Option<rune::Image>,
    query: TextEdit,
    tray: Option<Tray>,
    actions: super::inbox::Inbox<TrayAction>,
    waker: std::task::Waker,
    window: Option<win::Handle>,
}

pub fn run() {
    rune::App::new(AppSpec {
        min_size: Some((440., 500.)),
        setup: Some(|s: &mut App, wake| {
            let cache = rune::ImageCache::new(wake.clone());
            let logo = cache.load(crate::logo::png(64).expect("64px app icon"));
            logo.wait().expect("embedded logo decodes");
            s.logo = Some(logo);
            s.images = Some(cache);
            s.waker = Arc::new(super::inbox::WindowWake(wake)).into();
        }),
        poll: Some(poll),
        ..AppSpec::new("Trae - Media Downloader", (500., 660.), App::new, view)
    })
    .gpu_memory_policy(rune::GpuMemoryPolicy::Manual {
        block_size: (4 * 1024 * 1024)..(4 * 1024 * 1024),
    })
    .release_gpu_when_minimized(Duration::from_secs(5))
    .on_reopen(|s, _, _| {
        if let Some(handle) = s.window {
            handle.restore();
            return true;
        }
        false
    })
    .on_close_request(|s, _| {
        if s.tray.is_some()
            && let Some(handle) = s.window
        {
            handle.hide();
            return rune::CloseResponse::Defer;
        }
        rune::CloseResponse::Close
    })
    .on_close(|s, _| s.model.shutdown())
    .run();
}

impl App {
    fn new() -> Self {
        let (tx, changed) = async_channel::bounded(1);
        let manager = Manager::new(
            Arc::new(ytdlp::YtDlpRunner),
            storage::data_dir().join("queue.json"),
            tx,
        );
        let (sender, actions) = async_channel::unbounded();
        Self::with_model(
            Model::new(manager, changed),
            tray::create(sender).ok(),
            actions,
        )
    }

    fn with_model(
        model: Model,
        tray: Option<Tray>,
        actions: async_channel::Receiver<TrayAction>,
    ) -> Self {
        Self {
            model,
            theme: Theme::from_json(include_str!("slate.json"), true).expect("valid Slate theme"),
            images: None,
            logo: None,
            query: TextEdit::new(""),
            tray,
            actions: actions.into(),
            waker: std::task::Waker::noop().clone(),
            window: None,
        }
    }

    fn submit(&mut self) {
        self.model.submit(self.query.text.to_string());
    }
}

fn poll(s: &mut App, _: f64, tx: &mut Tx) -> bool {
    if s.window.is_none() {
        s.window = win::Handle::find();
        if let Some(handle) = s.window {
            handle.set_icons();
            handle.set_always_on_top(s.model.config.always_on_top);
        }
    }
    while let Some(action) = s.actions.next(&s.waker) {
        match action {
            TrayAction::Show => {
                if let Some(handle) = s.window {
                    handle.restore();
                }
            }
            TrayAction::Quit => {
                tx.quit();
            }
        }
    }
    let changed = s.model.poll(&s.waker);
    if let Some(deadline) = s.model.notice_until {
        tx.wake_after(deadline.saturating_duration_since(std::time::Instant::now()));
    }
    if s.window.is_none() {
        tx.wake_after(Duration::from_millis(250));
    }
    changed
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let t = &s.theme;
    let m = &s.model;
    let mut page = col()
        .w_full()
        .h_full()
        .fill(t.c.page.bg)
        .px(20.)
        .py(18.)
        .gap(16.);
    let mut mark = el().key("app-logo").size(32., 32.).a11y_hidden();
    if let Some(logo) = &s.logo {
        mark = mark.pixels(logo.pixels());
    }
    let header = row()
        .w_full()
        .items_center()
        .gap(10.)
        .child(mark)
        .child(
            text(if m.settings_open { "Settings" } else { "Trae" })
                .font(t.ty.xl)
                .color(t.ink())
                .grow(1.),
        )
        .child(
            Button::<App>::new(
                "settings",
                if m.settings_open { "Back" } else { "Settings" },
            )
            .variant(ButtonVariant::Ghost)
            .icon_only(if m.settings_open {
                &icons::CLOSE
            } else {
                &icons::GEAR
            })
            .on_press(|s| s.model.toggle_settings())
            .build(t),
        );
    page = page.child(header);
    if let Some(message) = &m.notice {
        page = page.child(text(message.clone()).font(t.ty.sm).color(t.ink()));
    }
    if m.settings_open {
        return page.child(settings(s));
    }
    let search = Input::search("query", &s.query, |s: &mut App| &mut s.query)
        .name("Link or song title")
        .placeholder("Paste a link or search for a song")
        .clearable()
        .size(Size::Lg)
        .on_submit(App::submit)
        .build(t);
    page = page.child(
        row()
            .w_full()
            .gap(8.)
            .items_center()
            .child(col().grow(1.).shrink().min_w(0.).child(search))
            .child(
                Button::<App>::new("search", "Search")
                    .size(Size::Lg)
                    .icon_only(&icons::ARROW_RIGHT)
                    .disabled(!m.ready() || s.query.text.trim().is_empty())
                    .on_press(App::submit)
                    .build(t),
            ),
    );
    if let Some(message) = m.missing_tools_message() {
        page = page.child(
            row()
                .w_full()
                .items_center()
                .gap(8.)
                .child(
                    text(message)
                        .font(t.ty.sm)
                        .color(t.ink_muted())
                        .grow(1.)
                        .shrink(),
                )
                .child(
                    Button::<App>::new("recheck", "Check again")
                        .variant(ButtonVariant::Secondary)
                        .on_press(|s| s.model.recheck_tools())
                        .build(t),
                ),
        );
    }
    let queue = format!("Queue ({})", m.jobs.len());
    let tabs = SegmentedControl::<App>::new(
        "tabs",
        "Downloads",
        &["Results", &queue],
        usize::from(m.tab == Tab::Queue),
    )
    .full()
    .on_change(|s, i| {
        s.model
            .set_tab(if i == 0 { Tab::Results } else { Tab::Queue })
    })
    .build(t);
    page = page.child(tabs);
    if m.tab == Tab::Results {
        page = page.child(options(s));
    }
    page.child(lists::content(s, cx))
}

fn options(s: &App) -> El {
    let t = &s.theme;
    let m = &s.model;
    let audio = m.config.kind == Kind::Audio;
    let kind =
        SegmentedControl::<App>::new("format", "Format", &["MP3", "MP4"], usize::from(!audio))
            .size(Size::Sm)
            .on_change(|s, i| {
                s.model
                    .set_kind(if i == 0 { Kind::Audio } else { Kind::Video })
            })
            .build(t);
    let quality = if audio {
        let index = MP3_BITRATES
            .iter()
            .position(|v| *v == m.config.mp3_kbps)
            .unwrap_or(1);
        SegmentedControl::<App>::new(
            "bitrate",
            "Bitrate in kbps",
            &["128", "192", "256", "320"],
            index,
        )
        .size(Size::Sm)
        .full()
        .on_change(|s, i| s.model.set_mp3_kbps(MP3_BITRATES[i]))
        .build(t)
    } else {
        let heights = m.video_options();
        let mut labels = vec!["Best".to_owned()];
        labels.extend(heights.iter().map(|h| format!("{h}p")));
        let index = heights
            .iter()
            .position(|h| Some(*h) == m.selected_height())
            .map_or(0, |i| i + 1);
        SegmentedControl::<App>::new(
            "height",
            "Video height",
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            index,
        )
        .size(Size::Sm)
        .full()
        .on_change(move |s, i| {
            s.model
                .set_video_height(i.checked_sub(1).map(|j| heights[j]))
        })
        .build(t)
    };
    col()
        .w_full()
        .gap(8.)
        .child(
            row().w_full().items_center().gap(12.).child(kind).child(
                text(if audio {
                    "Audio quality (kbps)"
                } else {
                    "Video height"
                })
                .font(t.ty.sm)
                .color(t.ink_muted()),
            ),
        )
        .child(quality)
}

fn settings(s: &App) -> El {
    let t = &s.theme;
    let c = &s.model.config;
    let mut body = col().w_full().gap(18.);
    for (kind, name, path) in [
        (Kind::Audio, "Music", &c.audio_dir),
        (Kind::Video, "Videos", &c.video_dir),
    ] {
        let dir = path.clone();
        body = body.child(
            row()
                .w_full()
                .gap(10.)
                .items_center()
                .child(
                    col()
                        .grow(1.)
                        .shrink()
                        .min_w(0.)
                        .gap(4.)
                        .child(text(name).font(t.ty.base).color(t.ink()))
                        .child(
                            text(path.display().to_string())
                                .font(t.ty.sm)
                                .color(t.ink_muted())
                                .truncate(),
                        ),
                )
                .child(
                    Button::<App>::new(format!("folder-{name}"), "Change")
                        .variant(ButtonVariant::Secondary)
                        .icon(&icons::FOLDER)
                        .on_press_tx(move |_, tx| {
                            let mut options = FileDialogOptions::new();
                            options.directory = Some(dir.clone());
                            tx.open_folder(options, move |s: &mut App, answer, _| match answer {
                                Ok(Some(path)) => s.model.set_folder(kind, path),
                                Err(_) => s
                                    .model
                                    .show_notice("Could not open the folder picker.".into()),
                                Ok(None) => {}
                            });
                        })
                        .build(t),
                ),
        );
    }
    body = body.child(
        Checkbox::<App>::new("pin", "Always on top", c.always_on_top)
            .on_toggle(|s| {
                s.model.toggle_always_on_top();
                if let Some(handle) = s.window {
                    handle.set_always_on_top(s.model.config.always_on_top);
                }
            })
            .build(t),
    );
    let labels: Vec<&str> = cookies::ALL.iter().map(|b| b.label()).collect();
    let selected = cookies::ALL
        .iter()
        .position(|b| *b == c.cookies.browser)
        .unwrap_or(0);
    body.child(
        col()
            .w_full()
            .gap(8.)
            .child(
                Checkbox::<App>::new(
                    "browser-cookies",
                    "Use browser cookies",
                    c.cookies.enabled,
                )
                .help("Lets YouTube and other sites verify your signed-in session. Cookies stay on this PC.")
                .on_toggle(|s| s.model.toggle_browser_cookies())
                .build(t),
            )
            .child(
                SegmentedControl::<App>::new("cookie-browser", "Browser for cookies", &labels, selected)
                    .size(Size::Sm)
                    .full()
                    .disabled(!c.cookies.enabled)
                    .on_change(|s, i| s.model.set_cookie_browser(cookies::ALL[i]))
                    .build(t),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn compact_window_can_switch_tabs_and_return_from_settings() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = async_channel::bounded(1);
        let manager = Manager::new(
            Arc::new(ytdlp::YtDlpRunner),
            dir.path().join("queue.json"),
            tx,
        );
        let mut model = Model::new(manager, rx);
        model.config.kind = Kind::Audio;
        model.results.push(super::super::model::Row {
            entry: crate::media::Entry {
                id: "test".into(),
                title: "Example track".into(),
                url: "https://example.org".into(),
                thumbnail: None,
                duration_secs: Some(180),
                channel: Some("Artist".into()),
            },
            selected: false,
        });
        let (_, actions) = async_channel::unbounded();
        let state = App::with_model(model, None, actions);
        let mut rt = Runtime::new(
            state,
            view,
            (440., 500.),
            Env {
                system_dark: true,
                scale: 1.,
            },
        );
        rt.frame(0.);
        for (key, selected) in [("result-0", true), ("result-0-check", false)] {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.1);
            assert_eq!(rt.state.model.results[0].selected, selected, "{key}");
        }
        for (key, tab, settings) in [
            ("tabs-1", Tab::Queue, false),
            ("settings", Tab::Queue, true),
            ("settings", Tab::Queue, false),
            ("tabs-0", Tab::Results, false),
        ] {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.1);
            assert_eq!(rt.state.model.tab, tab);
            assert_eq!(rt.state.model.settings_open, settings);
        }
    }
}
