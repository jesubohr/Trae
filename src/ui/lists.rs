//! Result and download queue lists.

use std::path::Path;

use rune::{Color, Cx, El, ScrollSpec, SurfaceFit, col, el, row, text};

use super::app::App;
use super::base::{self, ButtonVariant, Shape, Size, Theme};
use super::button::Button;
use super::checkbox::Checkbox;
use super::icons;
use super::model::{Lookup, Model, Row, Tab};
use super::progress::Progress;
use crate::media::{format_duration, format_speed};
use crate::queue::{Job, State};

pub(super) fn content(s: &App, cx: &mut Cx<App>) -> El {
    let (body, footer) = match s.model.tab {
        Tab::Results => results(s, cx),
        Tab::Queue => queue(s, cx),
    };
    let mut root = col()
        .key("lists")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .gap(8.0)
        .child(body);
    if let Some(footer) = footer {
        root = root.child(footer);
    }
    root
}

fn results(s: &App, cx: &mut Cx<App>) -> (El, Option<El>) {
    let t = &s.theme;
    let m = &s.model;
    let body = match &m.lookup {
        Lookup::Busy => busy(t),
        Lookup::Failed(message) => failed(t, message),
        Lookup::Idle if m.results.is_empty() => empty(
            t,
            &icons::SEARCH,
            "Find music or video",
            "Search by title or paste a link above.",
        ),
        Lookup::Idle => results_list(s, cx.env().scale),
    };
    (
        body,
        if m.lookup == Lookup::Idle {
            results_footer(t, m)
        } else {
            None
        },
    )
}

fn busy(t: &Theme) -> El {
    let body = col()
        .gap(8.0)
        .items_center()
        .child(base::spinner_in(t, 20.0, t.ink_muted(), "Searching"))
        .child(
            text("Searching")
                .font(t.ty.sm)
                .color(t.ink_muted())
                .a11y_hidden(),
        );
    centered(body)
}

fn failed(t: &Theme, message: &str) -> El {
    let needs_sign_in = message.to_ascii_lowercase().contains("cookies")
        || message.to_ascii_lowercase().contains("sign in");
    let title = if needs_sign_in {
        "The service requires sign-in verification"
    } else {
        "The request failed"
    };
    col()
        .key("results-status")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0)
        .px(24.0)
        .py(24.0)
        .gap(12.0)
        .scroll(ScrollSpec::default())
        .child(
            text(title)
                .font(t.ty.md)
                .color(t.c.danger.fg)
                .wrap()
                .w_full()
                .min_w(0.0),
        )
        .child(
            text(message.to_owned())
                .font(t.ty.base)
                .color(t.ink_muted())
                .wrap()
                .w_full()
                .min_w(0.0),
        )
}

fn centered(body: El) -> El {
    col()
        .key("results-status")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .px(24.0)
        .center()
        .child(body)
}

fn empty(t: &Theme, icon: &'static rune::Icon, title: &'static str, hint: &'static str) -> El {
    centered(
        col()
            .items_center()
            .gap(8.)
            .child(
                el().size(48., 48.)
                    .radius(15.)
                    .fill(t.c.surface.bg)
                    .center()
                    .child(base::glyph(icon, 22., t.ink_muted())),
            )
            .child(text(title).font(t.ty.md).color(t.ink()))
            .child(text(hint).font(t.ty.sm).color(t.ink_muted())),
    )
}

fn results_list(s: &App, scale: f32) -> El {
    let (t, m) = (&s.theme, &s.model);
    let rows = m
        .results
        .iter()
        .enumerate()
        .map(|(index, result)| result_row(s, index, result, scale));
    let list = col()
        .key("results")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .gap(2.0)
        .scroll(ScrollSpec::default())
        .children(rows);
    base::bar(t, list)
}

fn result_row(s: &App, index: usize, result: &Row, scale: f32) -> El {
    let (t, m) = (&s.theme, &s.model);
    let title = result.entry.title.clone();
    let selected = result.selected;
    let mut meta = Vec::new();
    if let Some(channel) = &result.entry.channel {
        meta.push(channel.clone());
    }
    if let Some(seconds) = result.entry.duration_secs {
        meta.push(format_duration(seconds));
    }
    let thumb = result
        .entry
        .thumbnail
        .as_deref()
        .and_then(|url| m.thumbs.get(url))
        .map(|path| path.as_path());
    let check = Checkbox::<App>::new(format!("result-{index}-check"), title.clone(), selected)
        .hide_label()
        .on_toggle(move |s: &mut App| s.model.toggle_result(index))
        .build(t)
        .a11y_hidden();
    let info = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(1.0)
        .child(
            text(title)
                .font(t.ty.base)
                .color(t.ink())
                .truncate()
                .min_w(0.0),
        )
        .child(
            text(meta.join(" · "))
                .font(t.ty.sm)
                .color(t.ink_muted())
                .truncate()
                .min_w(0.0),
        );
    let mut item = row()
        .key(format!("result-{index}"))
        .role("checkbox")
        .label(result.entry.title.clone())
        .checked(selected)
        .items_center()
        .focusable(true)
        .w_full()
        .gap(10.0)
        .px(8.)
        .py(8.)
        .radius(9.0)
        .round_as(t)
        .hover(t.c.hover)
        .on_press(move |s: &mut App| s.model.toggle_result(index))
        .child(check)
        .child(thumbnail(s, thumb, scale))
        .child(info);
    if selected {
        item = item.fill(t.c.surface.bg);
    }
    item
}

fn results_footer(t: &Theme, m: &Model) -> Option<El> {
    if m.results.is_empty() {
        return None;
    }
    let count = m.selected_count();
    let all_selected = m.all_selected();
    let mut footer = row().key("results-footer").w_full().items_center().gap(8.0);
    if m.results.len() > 1 {
        let label = if all_selected { "Clear" } else { "Select all" };
        footer = footer.child(
            Button::<App>::new("select-all", label)
                .variant(ButtonVariant::Ghost)
                .size(Size::Sm)
                .on_press(|s| s.model.toggle_all_results())
                .build(t),
        );
    }
    footer = footer.child(el().grow(1.0)).child(
        Button::<App>::new("download", format!("Download {count}"))
            .icon(&icons::ARROW_DOWN)
            .disabled(count == 0 || !m.ready())
            .on_press(|s| s.model.download_selected())
            .build(t),
    );
    Some(footer)
}

fn queue(s: &App, cx: &mut Cx<App>) -> (El, Option<El>) {
    let t = &s.theme;
    let m = &s.model;
    if m.jobs.is_empty() {
        return (
            empty(
                t,
                &icons::INBOX,
                "Queue is empty",
                "Your downloads will appear here.",
            ),
            None,
        );
    }
    let scale = cx.env().scale;
    let rows = m.jobs.iter().map(|job| queue_row(s, job, scale));
    let list = col()
        .key("queue")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .gap(2.0)
        .scroll(ScrollSpec::default())
        .children(rows);
    let body = base::bar(t, list);
    let has_finished = m.jobs.iter().any(|job| job.state.is_finished());
    let footer = has_finished.then(|| {
        row().key("queue-footer").w_full().justify_end().child(
            Button::<App>::new("clear", "Clear finished")
                .variant(ButtonVariant::Ghost)
                .size(Size::Sm)
                .on_press(|s| s.model.clear_finished())
                .build(t),
        )
    });
    (body, footer)
}

fn queue_row(s: &App, job: &Job, scale: f32) -> El {
    let (t, m) = (&s.theme, &s.model);
    let id = job.id;
    let title = job.entry.title.clone();
    let (status, color) = status_line(t, job);
    let thumb = job
        .entry
        .thumbnail
        .as_deref()
        .and_then(|url| m.thumbs.get(url))
        .map(|path| path.as_path());
    let actions = row().items_center().gap(10.0);
    let actions = match job.state {
        State::Queued | State::Downloading | State::Converting => actions.child(
            Button::<App>::new(format!("cancel-{id}"), "Cancel")
                .name(format!("Cancel: {title}"))
                .variant(ButtonVariant::Ghost)
                .icon_only(&icons::CLOSE)
                .on_press(move |s| s.model.cancel_job(id))
                .build(t),
        ),
        State::Completed => {
            let mut actions = actions;
            if let Some(path) = &job.output {
                let output = path.clone();
                actions = actions.child(
                    Button::<App>::new(format!("reveal-{id}"), "Show in folder")
                        .name(format!("Show in folder: {title}"))
                        .variant(ButtonVariant::Ghost)
                        .icon_only(&icons::FOLDER)
                        .on_press(move |s| s.model.reveal(output.clone()))
                        .build(t),
                );
            }
            actions.child(
                Button::<App>::new(format!("remove-{id}"), "Remove")
                    .name(format!("Remove: {title}"))
                    .variant(ButtonVariant::Ghost)
                    .icon_only(&icons::CLOSE)
                    .on_press(move |s| s.model.remove_job(id))
                    .build(t),
            )
        }
        State::Failed | State::Cancelled => actions
            .child(
                Button::<App>::new(format!("retry-{id}"), "Retry")
                    .name(format!("Retry: {title}"))
                    .variant(ButtonVariant::Ghost)
                    .icon_only(&icons::RETRY)
                    .on_press(move |s| s.model.retry_job(id))
                    .build(t),
            )
            .child(
                Button::<App>::new(format!("remove-{id}"), "Remove")
                    .name(format!("Remove: {title}"))
                    .variant(ButtonVariant::Ghost)
                    .icon_only(&icons::CLOSE)
                    .on_press(move |s| s.model.remove_job(id))
                    .build(t),
            ),
    };
    let mut info = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(3.0)
        .child(
            text(title)
                .font(t.ty.base)
                .color(t.ink())
                .truncate()
                .min_w(0.0),
        )
        .child(
            text(status)
                .font(t.ty.sm)
                .color(color)
                .wrap()
                .w_full()
                .min_w(0.0),
        );
    if matches!(job.state, State::Downloading | State::Converting) {
        let fraction = match job.state {
            State::Converting => 1.0,
            _ => job.progress.fraction,
        };
        let mut bar = Progress::new(format!("job-{id}-progress"), fraction).build(t);
        if job.state == State::Converting {
            bar = bar.opacity(0.65);
        }
        info = info.child(bar);
    }
    let mut item = row()
        .key(format!("job-{id}"))
        .w_full()
        .items_center()
        .gap(10.0)
        .px(8.)
        .py(8.)
        .radius(9.0)
        .round_as(t)
        .child(thumbnail(s, thumb, scale))
        .child(info)
        .child(actions);
    if job.state.is_active() {
        item = item.fill(t.c.surface.bg);
    }
    item
}

fn status_line(t: &Theme, job: &Job) -> (String, Color) {
    let format = job.format.label();
    match job.state {
        State::Queued => (format!("{format} · Waiting"), t.ink_muted()),
        State::Downloading => {
            let p = job.progress;
            let mut parts = vec![format!("{:.0}%", p.fraction * 100.0)];
            if let Some(speed) = p.speed {
                parts.push(format_speed(speed));
            }
            if let Some(seconds) = p.eta_secs {
                parts.push(format!("{} left", format_duration(seconds)));
            }
            (parts.join(" · "), t.ink_muted())
        }
        State::Converting => ("Converting".to_owned(), t.ink_muted()),
        State::Completed => (format!("{format} · Done"), t.c.success.fg),
        State::Failed => (
            job.error.clone().unwrap_or_else(|| "Failed".to_owned()),
            t.c.danger.fg,
        ),
        State::Cancelled => ("Cancelled".to_owned(), t.ink_muted()),
    }
}

fn thumbnail(s: &App, path: Option<&Path>, scale: f32) -> El {
    let t = &s.theme;
    let frame = el()
        .size(64., 36.)
        .radius(5.)
        .round_as(t)
        .clip_rounded(5.)
        .fill(t.c.subtle.bg);
    if let (Some(cache), Some(path)) = (&s.images, path) {
        let image = cache.file(path, 64., scale);
        if image.is_ready() {
            return frame.pixels_fit(image.pixels(), SurfaceFit::Fill);
        }
    }
    frame
        .center()
        .child(base::glyph(&icons::IMAGE, 16., t.ink_faint()))
}
