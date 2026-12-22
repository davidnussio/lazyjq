//! A read-only snapshot of the query. Navigation never re-runs the filter.
use std::sync::Arc;

use crossterm::event::KeyEvent;
use jqtrace::{Diagnostic, Stage, Trace};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::{app::AppEvent, config::DebugKeybinds};

pub enum Debugger {
    Loading,
    Failed(String),
    Ready(Inspection),
}

pub struct Inspection {
    pub trace: Trace,
    pub stage: usize,
    pub output: usize,
    /// An upstream value selected while moving into a stage that discarded it.
    pub dropped: Option<usize>,
    // Sorted by stage and input. The number of entries is bounded by the
    // previous stages' emissions plus the root document.
    drops: Vec<(usize, usize)>,
}

impl Inspection {
    pub fn new(trace: Trace) -> Self {
        // Start at the first stream loss, or at the final result and its lineage.
        let stage = trace
            .diagnostics
            .first()
            .map_or_else(|| trace.stages.len() - 1, |d| d.stage);
        let mut drops = Vec::new();
        for step in &trace.stages {
            // Links are in input order. A single input can have many children.
            let mut next = 0;
            for link in &step.links {
                drops.extend((next..link.input).map(|input| (step.id, input)));
                next = link.input + 1;
            }
            drops.extend((next..step.inputs).map(|input| (step.id, input)));
        }
        Self {
            drops,
            trace,
            stage,
            output: 0,
            dropped: None,
        }
    }

    pub fn drop_count(&self) -> usize {
        self.drops.len()
    }

    fn next_dropped(&mut self) {
        if self.drops.is_empty() {
            return;
        }
        let index = self.dropped.map_or(0, |input| {
            self.drops
                .partition_point(|&pair| pair <= (self.stage, input))
        });
        let (stage, input) = self.drops[index % self.drops.len()];
        self.stage = stage;
        self.dropped = Some(input);
        self.output = self
            .current()
            .links
            .partition_point(|link| link.input < input);
    }

    pub fn current(&self) -> &Stage {
        &self.trace.stages[self.stage]
    }

    pub fn diagnostic(&self) -> Option<&Diagnostic> {
        self.trace
            .diagnostics
            .iter()
            .find(|d| d.stage == self.stage)
    }

    pub fn corrected(&self, mut query: String) -> Option<String> {
        let edit = self.diagnostic()?.suggestion.as_ref()?;
        query.get(edit.start..edit.end)?;
        query.replace_range(edit.start..edit.end, &edit.replacement);
        Some(query)
    }

    pub fn navigate(&mut self, key: &KeyEvent, k: &DebugKeybinds) {
        if k.next_dropped.matches(key) {
            self.next_dropped();
        } else if k.previous_stage.matches(key) && self.stage > 0 {
            self.output = self.dropped.take().unwrap_or_else(|| {
                self.current()
                    .links
                    .get(self.output)
                    .map_or(0, |link| link.input)
            });
            self.stage -= 1;
        } else if k.next_stage.matches(key) && self.stage + 1 < self.trace.stages.len() {
            if self.dropped.is_some() && self.current().outputs > 0 {
                return;
            }
            let mut cursor = self.trace.replay().expect("a compiled pipeline has stages");
            self.dropped = None;
            self.stage += 1;
            cursor.seek(self.stage);
            match cursor.children(self.output) {
                Some(range) if range.is_empty() && self.current().outputs > 0 => {
                    self.dropped = Some(self.output);
                    self.output = range.start;
                }
                Some(range) => self.output = range.start,
                None => self.output = 0,
            }
        } else if k.previous_value.matches(key) {
            self.dropped = None;
            self.output = self.output.saturating_sub(1);
        } else if k.next_value.matches(key) {
            let last = self.current().outputs.saturating_sub(1);
            if self.dropped.take().is_none() {
                self.output += 1;
            }
            self.output = self.output.min(last);
        }
    }
}

/// Keep tracing off both the render loop and the live preview worker. A detached
/// thread also lets the terminal exit if a non-emitting query never finishes.
pub fn start(
    query: String,
    input: Arc<Vec<Value>>,
    tx: mpsc::UnboundedSender<AppEvent>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("jqtrace".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(|| {
                let source = if query.trim().is_empty() { "." } else { &query };
                jqtrace::trace(source, input[0].clone())
                    .map(Inspection::new)
                    .map_err(|e| e.to_string())
            })
            .unwrap_or_else(|_| Err("Trace worker failed. Check the filter and input.".to_owned()));
            let _ = tx.send(AppEvent::Traced(result));
        })?;
    Ok(())
}
