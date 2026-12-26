//! The text markers of a page, as the word walk asks for them.

use std::time::Duration;

use audie_inplace::SurfaceError;
use audie_inplace::word_walk::{Leaves, Markers};

use crate::host::{Host, Step, Stretch};

/// Past these the pieces of text found so far have to do: the thread that asks also follows the
/// reading.
const MAX_ELEMENTS: usize = 4000;
const LEAVES_LIMIT: Duration = Duration::from_millis(500);

pub(super) struct Page<H: Host> {
    host: H,
    element: H::Element,
}

impl<H: Host> Page<H> {
    pub(super) fn new(host: H, element: H::Element) -> Self {
        Self { host, element }
    }

    pub(super) fn element(&self) -> &H::Element {
        &self.element
    }

    fn step(&self, step: Step, from: &H::Marker) -> Result<Option<H::Marker>, SurfaceError> {
        self.host.step(&self.element, step, from)
    }
}

impl<H: Host> Markers for Page<H> {
    type Marker = H::Marker;

    fn next_word_end(&self, at: &H::Marker) -> Result<Option<H::Marker>, SurfaceError> {
        self.step(Step::WordEnd, at)
    }

    fn previous_word_start(&self, at: &H::Marker) -> Result<Option<H::Marker>, SurfaceError> {
        self.step(Step::WordStart, at)
    }

    fn next(&self, at: &H::Marker) -> Result<Option<H::Marker>, SurfaceError> {
        self.step(Step::Character, at)
    }

    fn string(&self, from: &H::Marker, to: &H::Marker) -> Result<String, SurfaceError> {
        let stretch = Stretch::Marked(self.host.between(from, to));
        self.host.string(&self.element, &stretch)
    }

    fn same(&self, a: &H::Marker, b: &H::Marker) -> bool {
        self.host.same_place(a, b)
    }

    fn leaves(&self, at: &H::Marker) -> Result<Leaves<H::Marker>, SurfaceError> {
        let started = self.host.now();
        let mut leaves = Vec::new();
        let mut waiting: Vec<_> = self
            .host
            .element_at(&self.element, at)?
            .into_iter()
            .collect();
        let mut seen = 0;
        while let Some(node) = waiting.pop() {
            seen += 1;
            if seen > MAX_ELEMENTS
                || self.host.now().saturating_duration_since(started) >= LEAVES_LIMIT
            {
                tracing::debug!(
                    seen,
                    "in-place highlight: a container too large to walk whole"
                );
                break;
            }
            if self.host.role(&node).as_deref() == Some("AXStaticText") {
                let marked = self.host.marked_in(&self.element, &node)?;
                leaves.extend(marked.map(|marked| self.host.ends(&marked)));
            } else {
                // The last one in is the first one out.
                waiting.extend(self.host.children(&node).into_iter().rev());
            }
        }
        Ok(leaves)
    }
}
