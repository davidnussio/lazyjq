//! A read-only snapshot of the query. Navigation never re-runs the filter.
use std::sync::Arc;

use crossterm::event::KeyEvent;
use jqtrace::{Diagnostic, Nested, Plan, Stage, Trace};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::{app::AppEvent, config::DebugKeybinds};

pub enum Debugger {
    Loading,
    Failed(String),
    Ready(Inspection),
}

struct Parent {
    child: usize,
    stage: usize,
    output: usize,
    dropped: Option<usize>,
}

pub struct Inspection {
    root: Box<Trace>,
    parents: Vec<Parent>,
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
        let mut view = Self {
            root: Box::new(trace),
            parents: Vec::new(),
            stage,
            output: 0,
            dropped: None,
            drops: Vec::new(),
        };
        view.index_drops();
        view
    }

    fn index_drops(&mut self) {
        let mut drops = Vec::new();
        for step in &self.trace().stages {
            // Links are in input order. A single input can have many children.
            let mut next = 0;
            for link in &step.links {
                drops.extend((next..link.input).map(|input| (step.id, input)));
                next = link.input + 1;
            }
            drops.extend((next..step.inputs).map(|input| (step.id, input)));
        }
        self.drops = drops;
    }

    fn scopes(&self) -> impl Iterator<Item = &Nested> {
        self.parents
            .iter()
            .scan(self.root.as_ref(), |trace, parent| {
                let child = &trace.nested[parent.child];
                *trace = &child.trace;
                Some(child)
            })
    }

    pub fn trace(&self) -> &Trace {
        self.scopes().last().map_or(&self.root, |n| &n.trace)
    }

    pub fn is_nested(&self) -> bool {
        !self.parents.is_empty()
    }

    pub fn breadcrumb(&self) -> String {
        let mut title = String::from("jqtrace");
        for n in self.scopes() {
            title.push_str(&format!(" › {} #{}", n.kind, n.stage + 1));
        }
        if let Some(n) = self.scopes().last() {
            let entry = self
                .dropped
                .or_else(|| self.current().links.get(self.output).map(|l| l.input));
            if let Some(mut index) = entry {
                for stage in self.trace().stages[..self.stage].iter().rev() {
                    index = stage.links[index].input;
                }
                title.push_str(&format!(" · Entry {}/{}", index + 1, n.entries.len()));
                if n.entries.last().is_some_and(|e| e.input > 0) {
                    title.push_str(&format!(" · Parent input #{}", n.entries[index].input + 1));
                }
            }
        } else {
            title.push_str(" · jaq 3");
        }
        title
    }

    /// Entry ordinals belong to the enclosing call, independently of the active stage.
    pub fn entry_value(&self, entry: usize) -> Option<&Value> {
        let scope = self.scopes().last()?;
        scope.samples.get(scope.entries.get(entry)?.sample?)
    }

    pub fn input(&self, input: usize) -> Option<&Value> {
        if self.stage == 0 {
            return self.entry_value(input);
        }
        let trace = self.trace();
        let sample = trace.stages[self.stage - 1].links.get(input)?.sample?;
        Some(&trace.events[sample].value)
    }

    pub fn scope_path(&self) -> Vec<usize> {
        if !self.is_nested() {
            return Vec::new();
        }
        self.parents
            .iter()
            .map(|p| p.stage)
            .chain([self.stage])
            .collect()
    }

    fn enter(&mut self, stage: usize) -> bool {
        let Some(child) = self.trace().nested.iter().position(|n| n.stage == stage) else {
            return false;
        };
        // Child entries cover all invocations. Prefer emissions belonging
        // to the selected parent input, even when several values are equal.
        let nested = &self.trace().nested[child];
        let owner = self.dropped.or_else(|| {
            self.trace().stages[stage]
                .links
                .get(self.output)
                .map(|l| l.input)
        });
        let selection = owner.and_then(|id| {
            let first = nested.entries.partition_point(|e| e.input < id);
            if nested.entries.get(first)?.input != id {
                return None;
            }
            let links = &nested.trace.stages[0].links;
            let output = links.partition_point(|l| l.input < first);
            let dropped = links
                .get(output)
                .is_none_or(|l| nested.entries[l.input].input != id);
            Some((output, dropped.then_some(first)))
        });
        self.parents.push(Parent {
            child,
            stage,
            output: self.output,
            dropped: self.dropped,
        });
        self.stage = self.trace().diagnostics.first().map_or(0, |d| d.stage);
        (self.output, self.dropped) = if self.stage == 0 {
            selection.unwrap_or_default()
        } else {
            (0, None)
        };
        self.index_drops();
        true
    }

    fn leave(&mut self) {
        if let Some(parent) = self.parents.pop() {
            self.stage = parent.stage;
            self.output = parent.output;
            self.dropped = parent.dropped;
            self.index_drops();
        }
    }

    pub fn drop_count(&self) -> usize {
        self.drops.len()
    }

    pub fn stage_drops(&self, stage: usize) -> usize {
        self.drops.partition_point(|&(id, _)| id <= stage)
            - self.drops.partition_point(|&(id, _)| id < stage)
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
        &self.trace().stages[self.stage]
    }

    pub fn diagnostic(&self) -> Option<&Diagnostic> {
        self.trace()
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
        if k.step_into.matches(key) {
            self.enter(self.stage);
        } else if k.step_out.matches(key) {
            self.leave();
        } else if k.next_dropped.matches(key) {
            self.next_dropped();
        } else if k.previous_stage.matches(key) && self.stage > 0 {
            self.output = self.dropped.take().unwrap_or_else(|| {
                self.current()
                    .links
                    .get(self.output)
                    .map_or(0, |link| link.input)
            });
            self.stage -= 1;
        } else if k.next_stage.matches(key) && self.stage + 1 < self.trace().stages.len() {
            if self.dropped.is_some() && self.current().outputs > 0 {
                return;
            }
            self.dropped = None;
            self.stage += 1;
            let mut cursor = self
                .trace()
                .replay()
                .expect("a compiled pipeline has stages");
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
    path: Vec<usize>,
    input: Arc<Vec<Value>>,
    tx: mpsc::UnboundedSender<AppEvent>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("jqtrace".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(|| {
                let source = if query.trim().is_empty() { "." } else { &query };
                Plan::compile_nested(source)
                    .and_then(|plan| plan.run(input[0].clone(), Default::default()))
                    .map(|trace| {
                        let mut view = Inspection::new(trace);
                        if let Some((&target, parents)) = path.split_last() {
                            for &stage in parents {
                                view.output = 0;
                                view.dropped = None;
                                if !view.enter(stage) {
                                    return view;
                                }
                            }
                            if target < view.trace().stages.len() && target != view.stage {
                                view.stage = target;
                                view.output = 0;
                                view.dropped = None;
                            }
                        }
                        view
                    })
                    .map_err(|e| e.to_string())
            })
            .unwrap_or_else(|_| Err("Trace worker failed. Check the filter and input.".to_owned()));
            let _ = tx.send(AppEvent::Traced(result));
        })?;
    Ok(())
}
