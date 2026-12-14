use std::time::{SystemTime, UNIX_EPOCH};

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
};
use ratatui_image::StatefulImage;

use crate::app::{App, Status};
use crate::preview::PreviewState;
use crate::source::{Image, Source};

const TEXT: Color = Color::Rgb(224, 222, 244);
const SUBTLE: Color = Color::Rgb(144, 140, 170);
const MUTED: Color = Color::Rgb(128, 124, 153);
const SURFACE: Color = Color::Rgb(57, 53, 82);
const IRIS: Color = Color::Rgb(196, 167, 231);
const GOLD: Color = Color::Rgb(246, 193, 119);
const FOAM: Color = Color::Rgb(156, 207, 216);
const LOVE: Color = Color::Rgb(235, 111, 146);

const WIDE: u16 = 90;
const SPINNER: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];

fn source_color(source: Source) -> Color {
    match source {
        Source::Roman => GOLD,
        Source::Webb => FOAM,
    }
}

pub fn draw(app: &mut App, frame: &mut Frame) {
    let visible = app.visible();
    app.clamp_selection(visible.len());

    let area = frame.area();
    let status_height = u16::from(!matches!(app.status, Status::None));
    let [body, status, footer] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(status_height),
        Constraint::Length(1),
    ])
    .areas(area);
    let [list, detail] = if area.width >= WIDE {
        let list_width = (area.width * 36 / 100).clamp(34, 54);
        Layout::horizontal([Constraint::Length(list_width), Constraint::Min(0)])
            .spacing(2)
            .areas(body)
    } else {
        Layout::vertical([Constraint::Percentage(42), Constraint::Min(0)])
            .spacing(1)
            .areas(body)
    };

    draw_list(app, frame, inset(list), &visible);
    draw_detail(app, frame, inset(detail));
    draw_status(app, frame, inset(status));
    draw_footer(app, frame, inset(footer));
}

fn inset(area: Rect) -> Rect {
    Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    }
}

fn draw_list(app: &App, frame: &mut Frame, area: Rect, visible: &[usize]) {
    let [title, tabs, _, rows] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);

    frame.render_widget(Line::from("Firstlight").fg(IRIS).bold(), title);
    frame.render_widget(
        Line::from(count_text(app, visible.len()))
            .fg(MUTED)
            .right_aligned(),
        title,
    );
    frame.render_widget(tabs_line(app), tabs);

    if visible.is_empty() {
        frame.render_widget(
            Paragraph::new(empty_text(app))
                .fg(SUBTLE)
                .wrap(Wrap { trim: true }),
            rows,
        );
        return;
    }

    let width = rows.width as usize;
    let items: Vec<ListItem> = visible
        .iter()
        .enumerate()
        .map(|(at, &i)| ListItem::new(row(&app.images[i], width, at == app.selected)))
        .collect();
    let list = List::new(items).highlight_style(Style::new().bg(SURFACE).bold());
    let mut state = ListState::default().with_selected(Some(app.selected));
    frame.render_stateful_widget(list, rows, &mut state);
}

fn count_text(app: &App, shown: usize) -> String {
    let count = if shown == app.images.len() {
        format!("{shown} images")
    } else {
        format!("{shown} of {}", app.images.len())
    };
    if app.loading.is_empty() {
        count
    } else {
        format!("{} {count}", spinner())
    }
}

fn tabs_line(app: &App) -> Line<'static> {
    if app.filtering || !app.filter.is_empty() {
        let cursor = if app.filtering { "▏" } else { "" };
        return Line::from(vec![
            Span::from("/ ").fg(MUTED),
            Span::from(format!("{}{cursor}", app.filter)).fg(TEXT),
        ]);
    }

    let tab = |label: &'static str, source: Option<Source>, color: Color| {
        if app.source == source {
            Span::from(label).fg(color).bold().underlined()
        } else {
            Span::from(label).fg(MUTED)
        }
    };
    let mut spans = vec![tab("All", None, TEXT)];
    for source in Source::ALL {
        spans.push(Span::from("  "));
        spans.push(tab(source.name(), Some(source), source_color(source)));
    }
    Line::from(spans)
}

fn empty_text(app: &App) -> String {
    if !app.filter.is_empty() {
        format!(
            "Nothing matches \"{}\". Press esc to clear the filter.",
            app.filter
        )
    } else if !app.loading.is_empty() {
        "Fetching the catalogue".to_string()
    } else if app.images.is_empty() {
        "No images arrived. Check the connection and start again.".to_string()
    } else {
        "No images from this source.".to_string()
    }
}

fn row(image: &Image, width: usize, selected: bool) -> Line<'static> {
    let format = match width {
        0..32 => "",
        32..52 => "%-d %b %y",
        _ => "%-d %b %Y",
    };
    let date = image
        .date
        .filter(|_| !format.is_empty())
        .map(|date| date.format(format).to_string())
        .unwrap_or_default();
    // Two columns for the marker and one at the right edge stay clear.
    let room = width.saturating_sub(2 + date.chars().count() + 3);
    let title = truncate(&image.title, room);
    let gap = width.saturating_sub(2 + title.chars().count() + date.chars().count() + 1);
    let marker = if selected { "▌ " } else { "● " };
    let date_color = if selected { SUBTLE } else { MUTED };

    Line::from(vec![
        Span::from(marker).fg(source_color(image.source)),
        Span::from(title).fg(TEXT),
        Span::from(" ".repeat(gap)),
        Span::from(date).fg(date_color),
        Span::from(" "),
    ])
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
        cut.push('…');
        cut
    }
}

fn draw_detail(app: &mut App, frame: &mut Frame, area: Rect) {
    let Some(image) = app.current().cloned() else {
        return;
    };

    let caption_height = if area.height >= 18 { 8 } else { 3 };
    let [picture, caption] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(caption_height)])
            .spacing(1)
            .areas(area);

    let key = image.key();
    if app.selection_rested() {
        app.preview.ensure_loaded(&key, &image.preview_url);
    }
    match app.preview.state(&key) {
        PreviewState::Ready => {
            if let Some(protocol) = app.preview.get_mut(&key) {
                frame.render_stateful_widget(StatefulImage::default(), picture, protocol);
            }
        }
        PreviewState::Loading => {
            frame.render_widget(
                Line::from(format!("{} Loading preview", spinner())).fg(MUTED),
                picture,
            );
        }
        PreviewState::Failed => {
            frame.render_widget(Line::from("No preview for this image").fg(MUTED), picture);
        }
        PreviewState::Off => {}
    }

    // The credit keeps its own rows at the bottom, so a long description never pushes it out.
    let credit_height = if caption_height > 3 { 2 } else { 1 };
    let [about, credit] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(credit_height)]).areas(caption);
    frame.render_widget(
        Paragraph::new(caption_lines(&image)).wrap(Wrap { trim: true }),
        about,
    );
    let room = credit.width as usize * credit_height as usize;
    frame.render_widget(
        Paragraph::new(truncate(
            &format!("Credit: {}", image.credit),
            room.saturating_sub(2),
        ))
        .fg(MUTED)
        .wrap(Wrap { trim: true }),
        credit,
    );
}

fn caption_lines(image: &Image) -> Vec<Line<'static>> {
    let mut meta = vec![Span::from(image.source.name()).fg(source_color(image.source))];
    if let Some(date) = image.date {
        meta.push(Span::from(format!("  {}", date.format("%-d %B %Y"))).fg(SUBTLE));
    }

    let mut lines = vec![
        Line::from(image.title.clone()).fg(TEXT).bold(),
        Line::from(meta),
    ];
    if !image.description.is_empty() {
        lines.push(Line::from(image.description.clone()).fg(SUBTLE));
    }
    lines
}

fn draw_status(app: &App, frame: &mut Frame, area: Rect) {
    let line = match &app.status {
        Status::None => return,
        Status::Working(text) => Line::from(format!("{} {text}", spinner())).fg(IRIS),
        Status::Done(text) => Line::from(format!("✓ {text}")).fg(FOAM),
        Status::Failed(text) => Line::from(format!("✗ {text}")).fg(LOVE),
    };
    frame.render_widget(line, area);
}

fn draw_footer(app: &App, frame: &mut Frame, area: Rect) {
    // Most useful first: a narrow terminal drops keys from the end, never mid-word.
    let keys: &[(&str, &str)] = if app.filtering {
        &[("enter", "keep"), ("esc", "clear"), ("type", "to filter")]
    } else {
        &[
            ("enter", "set wallpaper"),
            ("j/k", "move"),
            ("/", "filter"),
            ("tab", "source"),
            ("t", "today"),
            ("r", "random"),
            ("q", "quit"),
        ]
    };

    let mut spans = Vec::new();
    let mut used = 0;
    for (key, label) in keys {
        let gap = if spans.is_empty() { 0 } else { 3 };
        let width = gap + key.chars().count() + 1 + label.chars().count();
        if used + width > area.width as usize {
            break;
        }
        used += width;
        spans.push(Span::from(" ".repeat(gap)));
        spans.push(Span::from(*key).fg(TEXT));
        spans.push(Span::from(format!(" {label}")).fg(SUBTLE));
    }
    frame.render_widget(Line::from(spans), area);
}

fn spinner() -> &'static str {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    SPINNER[(millis / 90) as usize % SPINNER.len()]
}
