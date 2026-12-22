//! Trace replay uses the whole terminal, leaving the live preview untouched.
use super::{single_line, spinner};
use crate::{
    app::App,
    config::{Config, Keys},
    debugger::{Debugger, Inspection},
};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
    Frame,
};
use serde_json::Value;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

fn block(config: &Config, title: String) -> Block<'static> {
    Block::bordered()
        .border_type(config.ui.border.into())
        .border_style(config.theme.inactive_border)
        .title(Span::styled(format!(" {title} "), config.theme.doc_heading))
}

fn hint(keys: &Keys) -> &str {
    match keys.display() {
        Some("Up") => "↑",
        Some("Down") => "↓",
        Some("Left") => "←",
        Some("Right") => "→",
        Some(label) => label,
        None => "–",
    }
}

// Explicitly mark clipped text, matching the terminal's cell width.
fn clip(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let mut left = width - 1;
    let mut visible = String::new();
    for ch in text.chars() {
        let Some(rest) = left.checked_sub(ch.width().unwrap_or(0)) else {
            break;
        };
        left = rest;
        visible.push(ch);
    }
    visible.push('…');
    visible
}

pub(super) fn draw(frame: &mut Frame, app: &App, state: &Debugger) {
    let config = &app.config;
    let k = &config.keybinds.debug;
    let theme = &config.theme;
    let ready = if let Debugger::Ready(view) = state {
        Some(view)
    } else {
        None
    };
    let split_hints = frame.area().width < 75
        && frame.area().height >= 14
        && ready.is_some_and(Inspection::is_nested);
    let hint_rows = if config.no_hint {
        0
    } else if split_hints {
        2
    } else {
        1
    };
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(hint_rows),
    ])
    .areas(frame.area());
    let query = app.editor.text();
    let title = block(
        config,
        ready.map_or_else(|| "jqtrace · jaq 3".into(), Inspection::breadcrumb),
    )
    .border_style(theme.active_border);
    let line = if let Some(view) = ready {
        let s = view.current();
        if query.trim().is_empty() {
            Line::from(".")
        } else {
            let before = &query[..s.start];
            let after = &query[s.end..];
            let width = usize::from(header.width.saturating_sub(2));
            let prefix = if before.width() + s.expression.width() > width {
                if s.expression.width() + 2 <= width {
                    "… "
                } else {
                    ""
                }
            } else {
                before
            };
            let remaining = width.saturating_sub(prefix.width());
            Line::from(vec![
                Span::styled(prefix, theme.dim),
                Span::styled(clip(&s.expression, remaining), theme.selected_line),
                Span::styled(
                    clip(after, remaining.saturating_sub(s.expression.width())),
                    theme.dim,
                ),
            ])
        }
    } else {
        Line::from(query.as_str())
    };
    frame.render_widget(Paragraph::new(line).block(title), header);
    let compact = footer.width < 75;
    let mut hints = Vec::new();
    let mut navigation = Vec::new();
    let mut push = |key: &Keys, action: &'static str| {
        if let Some(label) = key.display() {
            hints.push((label.to_owned(), action));
        }
    };
    push(&k.close, "close");
    if let Some(view) = ready {
        if view.trace().nested.iter().any(|n| n.stage == view.stage) {
            push(&k.step_into, "into");
        }
        if view.is_nested() {
            push(&k.step_out, "out");
        }
    }
    if app.before_fix.is_some() && !matches!(state, Debugger::Loading) {
        push(&k.undo_fix, if compact { "undo" } else { "undo fix" });
    }
    match state {
        Debugger::Loading => {
            frame.render_widget(Paragraph::new(format!(" {} Tracing…", spinner(app))), body)
        }
        Debugger::Failed(error) => frame.render_widget(
            Paragraph::new(single_line(error))
                .wrap(Wrap { trim: false })
                .style(theme.error)
                .block(block(config, "Trace failed".into())),
            body,
        ),
        Debugger::Ready(view) => {
            if view.diagnostic().is_some_and(|d| d.suggestion.is_some()) {
                push(&k.fix, if compact { "fix" } else { "apply fix" });
            }
            if view.drop_count() > 0 && (view.diagnostic().is_none() || view.current().inputs > 1) {
                push(&k.next_dropped, if compact { "drop" } else { "dropped" });
            }
            let pair = |a: &Keys, b: &Keys| format!("{}{}", hint(a), hint(b));
            navigation.push((pair(&k.previous_stage, &k.next_stage), "stage"));
            if view.current().outputs > 1 || (view.dropped.is_some() && view.current().outputs > 0)
            {
                navigation.push((pair(&k.previous_value, &k.next_value), "value"));
            }
            let [steps, details] = if body.width < config.ui.portrait_threshold {
                let lines = (view.trace().stages.len() + 2)
                    .min(usize::from((body.height.saturating_mul(2) / 5).max(3)))
                    as u16;
                Layout::vertical([Constraint::Length(lines), Constraint::Min(0)]).areas(body)
            } else {
                Layout::horizontal([Constraint::Percentage(46), Constraint::Min(0)]).areas(body)
            };
            let max_rows = usize::from(steps.height.saturating_sub(7));
            if steps.width < body.width
                && view.trace().stages.len() <= max_rows
                && view.current().outputs > 0
            {
                let [top, values] = Layout::vertical([
                    Constraint::Length(view.trace().stages.len() as u16 + 2),
                    Constraint::Min(0),
                ])
                .areas(steps);
                pipeline(frame, config, view, top);
                outputs(frame, config, view, values);
            } else {
                pipeline(frame, config, view, steps);
            }
            inspect(frame, config, view, details);
        }
    }
    if !config.no_hint {
        let line = |items: Vec<(String, &'static str)>| {
            Line::from(
                items
                    .into_iter()
                    .flat_map(|(key, action)| {
                        [
                            Span::styled(format!("{key} "), theme.hint_key),
                            Span::styled(format!("{action} "), theme.hint_text),
                        ]
                    })
                    .collect::<Vec<_>>(),
            )
        };
        if split_hints {
            frame.render_widget(Paragraph::new(vec![line(hints), line(navigation)]), footer);
        } else {
            hints.extend(navigation);
            frame.render_widget(line(hints), footer);
        }
    }
}

fn pipeline(frame: &mut Frame, config: &Config, view: &Inspection, area: Rect) {
    let theme = &config.theme;
    let stages = &view.trace().stages;
    let height = usize::from(area.height.saturating_sub(2));
    let start = view
        .stage
        .saturating_sub(height / 2)
        .min(stages.len().saturating_sub(height));
    let rows = stages
        .iter()
        .skip(start)
        .take(height)
        .map(|s| {
            let active = s.id == view.stage;
            let lost = s.inputs > 0 && s.outputs == 0;
            let style = if active {
                theme.selected_line
            } else if lost {
                theme.warning
            } else {
                theme.title
            };
            let branch = if view.trace().nested.iter().any(|n| n.stage == s.id) {
                "↘ "
            } else {
                ""
            };
            let marker = if active {
                "▶"
            } else if lost {
                "!"
            } else {
                " "
            };
            let width = usize::from(area.width.saturating_sub(2));
            let count = view.stage_drops(s.id);
            let label = if count > 0 && width >= 36 {
                format!("  ×{count}")
            } else {
                String::new()
            };
            let row = format!(
                "{marker}{:02}  {} → {}  {branch}{}",
                s.id + 1,
                s.inputs,
                s.outputs,
                s.expression
            );
            Line::from(vec![
                Span::styled(clip(&row, width.saturating_sub(label.width())), style),
                Span::styled(label, theme.warning),
            ])
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(rows).block(
            block(
                config,
                format!("Pipeline {}/{}", view.stage + 1, stages.len()),
            )
            .border_style(theme.active_border),
        ),
        area,
    );
}

fn outputs(frame: &mut Frame, config: &Config, view: &Inspection, area: Rect) {
    let stage = view.current();
    let height = usize::from(area.height.saturating_sub(2));
    let start = view
        .output
        .saturating_sub(height / 2)
        .min(stage.outputs.saturating_sub(height));
    let mut cursor = view.trace().replay().expect("trace has stages");
    let has_next = cursor.seek(stage.id + 1).is_some();
    let rows = (start..stage.outputs)
        .take(height)
        .map(|index| {
            let selected = view.dropped.is_none() && index == view.output;
            let value = if has_next || view.is_nested() {
                stage.links[index]
                    .sample
                    .map(|id| &view.trace().events[id].value)
            } else {
                view.trace().output.get(index)
            };
            let dropped = has_next && cursor.children(index).is_some_and(|range| range.is_empty());
            let style = if selected {
                config.theme.selected_line
            } else if dropped {
                config.theme.warning
            } else {
                config.theme.title
            };
            let marker = if selected { "▶" } else { " " };
            let status = if dropped { "×" } else { " " };
            Line::styled(
                clip(
                    &format!("{marker}{}{status} {}", index + 1, preview(value)),
                    usize::from(area.width.saturating_sub(2)),
                ),
                style,
            )
        })
        .collect::<Vec<_>>();
    let label = if has_next {
        "Stage values"
    } else if view.is_nested() {
        "Inner emissions"
    } else {
        "Results"
    };
    frame.render_widget(
        Paragraph::new(rows).block(block(config, format!("{label} · {}", stage.outputs))),
        area,
    );
}

fn preview(value: Option<&Value>) -> String {
    match value {
        None => "not sampled".into(),
        Some(value) => {
            // Avoid formatting multi-megabyte objects on every redraw.
            const MAX_PREVIEW_BYTES: usize = 512;
            let mut bytes = [0u8; MAX_PREVIEW_BYTES];
            let mut dest = &mut bytes[..];
            let truncated = serde_json::to_writer(&mut dest, value).is_err();
            let used = MAX_PREVIEW_BYTES - dest.len();
            let prefix = std::str::from_utf8(&bytes[..used]).unwrap_or_else(|e| {
                std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or_default()
            });
            let mut text = prefix.to_owned();
            if truncated {
                text.push('…');
            }
            text
        }
    }
}

fn inspect(frame: &mut Frame, config: &Config, view: &Inspection, area: Rect) {
    let theme = &config.theme;
    let stage = view.current();
    if let Some(d) = view.diagnostic() {
        let mut lines = vec![Line::styled(&d.message, theme.warning)];
        if let Some(edit) = &d.suggestion {
            let mut expression = stage.expression.clone();
            expression.replace_range(
                edit.start - stage.start..edit.end - stage.start,
                &edit.replacement,
            );
            lines.push(Line::styled(format!("→ {expression}"), theme.doc_code));
        }
        if stage.id > 0 || view.is_nested() {
            let first = view.dropped.unwrap_or(0);
            let count = if view.dropped.is_some() {
                1
            } else {
                stage.inputs.min(3)
            };
            lines.push(Line::styled(
                view.dropped.map_or_else(
                    || format!("Inputs · {}", stage.inputs),
                    |id| format!("Input #{}", id + 1),
                ),
                theme.doc_heading,
            ));
            for input in first..first + count {
                lines.push(Line::raw(preview(view.input(input))));
            }
        }
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(block(config, format!("{} · Empty stream", d.code))),
            area,
        );
        return;
    }
    if let Some(input) = view.dropped {
        let sample = view.input(input);
        frame.render_widget(
            Paragraph::new(vec![
                Line::styled(
                    format!("Input #{} produced no output.", input + 1),
                    theme.warning,
                ),
                Line::styled(format!("↳ {}", stage.expression), theme.doc_code),
                Line::default(),
                Line::raw(preview(sample)),
            ])
            .wrap(Wrap { trim: false })
            .block(block(config, "Dropped input".into())),
            area,
        );
        return;
    }
    let Some(path) = view.trace().ancestry(view.stage, view.output) else {
        frame.render_widget(
            Paragraph::new("No input from the previous stage")
                .block(block(config, "Output".into())),
            area,
        );
        return;
    };
    let [output, lineage] =
        Layout::vertical([Constraint::Percentage(40), Constraint::Min(0)]).areas(area);
    let value = path.last().and_then(|hop| hop.value);
    let text = if value.is_none() {
        "Value not sampled. Its lineage is still available.".to_owned()
    } else {
        preview(value)
    };
    frame.render_widget(
        Paragraph::new(text)
            .style(theme.doc_code)
            .wrap(Wrap { trim: false })
            .block(block(
                config,
                format!("Output {}/{}", view.output + 1, stage.outputs),
            )),
        output,
    );
    let input_title = if view.is_nested() {
        let entry = path[0].input;
        format!(
            "Input #{} · {}",
            entry + 1,
            clip(
                &preview(view.entry_value(entry)),
                usize::from(lineage.width.saturating_sub(18))
            )
        )
    } else {
        "Lineage · input → output".into()
    };
    let start = path
        .len()
        .saturating_sub(usize::from(lineage.height.saturating_sub(2)));
    let rows = path
        .iter()
        .skip(start)
        .map(|hop| {
            let index = format!("{:02} ", hop.stage + 1);
            let edge = format!("#{} → #{}  ", hop.input + 1, hop.output + 1);
            let width = usize::from(lineage.width.saturating_sub(2))
                .saturating_sub(index.width() + edge.width());
            Line::from(vec![
                Span::styled(index, theme.dim),
                Span::styled(edge, theme.success),
                Span::raw(clip(&preview(hop.value), width)),
            ])
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(rows).block(block(config, input_title)),
        lineage,
    );
}
