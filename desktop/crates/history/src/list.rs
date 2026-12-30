//! The list of the history: pages, newest first, and search.

use audie_user_text::UserText;
use jiff::Timestamp;
use rusqlite::types::Value;
use rusqlite::{Row, params_from_iter};

use crate::store::{History, timestamp};
use crate::{EntryId, HistoryError, Kind};

/// The most entries a page has, whatever was asked for.
pub const MAX_PAGE: u32 = 200;

/// How much of the text the list has, in characters.
pub const PREVIEW_CHARS: usize = 300;

/// What to list. The default is everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListQuery {
    pub kind: Option<Kind>,
    pub favorites_only: bool,
    /// Finds the entries with every word, each by its beginning, whatever the case and the accents.
    /// Blank finds everything.
    pub search: UserText,
    /// [`Page::next`] of the page before.
    pub after: Option<Cursor>,
}

/// Where a page ends. It stays valid when entries come and go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub at: Timestamp,
    pub id: EntryId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub entries: Vec<EntrySummary>,
    /// None on the last page.
    pub next: Option<Cursor>,
}

/// An entry as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntrySummary {
    pub id: EntryId,
    pub kind: Kind,
    pub at: Timestamp,
    pub favorite: bool,
    /// The beginning of the text, at most [`PREVIEW_CHARS`] long.
    pub preview: UserText,
    /// Whether the text goes on after the preview.
    pub truncated: bool,
    pub language: Option<String>,
    pub has_audio: bool,
    /// Whether the text of a dictation is not what was heard.
    pub was_edited: bool,
    /// The name of the file a dictation was transcribed from.
    pub file: Option<String>,
}

impl History {
    /// One page of the entries `query` asks for, newest first, with at most `size` of them (from 1
    /// to [`MAX_PAGE`]).
    pub fn list(&self, query: &ListQuery, size: u32) -> Result<Page, HistoryError> {
        let size = size.clamp(1, MAX_PAGE);
        let mut filter = Filter::default();
        if let Some(kind) = query.kind {
            filter.and("kind = ?", [kind.as_str().to_owned().into()]);
        }
        if query.favorites_only {
            filter.and("favorite = 1", []);
        }
        if !query.search.is_blank() {
            let Some(words) = search_expression(query.search.expose()) else {
                return Ok(Page {
                    entries: Vec::new(),
                    next: None,
                });
            };
            filter.and(
                "id IN (SELECT rowid FROM entry_search WHERE entry_search MATCH ?)",
                [words.into()],
            );
        }
        if let Some(Cursor { at, id }) = query.after {
            filter.and(
                "(at, id) < (?, ?)",
                [at.as_millisecond().into(), id.0.into()],
            );
        }

        // One more than the page, to know whether there is a next one.
        let sql = format!(
            "SELECT id, kind, at, favorite, substr(text, 1, {}), language, audio_file IS NOT NULL,
                    raw_text IS NOT NULL AND trim(raw_text) <> trim(text),
                    CASE kind WHEN 'dictation' THEN source END
             FROM entry {} ORDER BY at DESC, id DESC LIMIT {}",
            PREVIEW_CHARS + 1,
            filter.sql,
            size + 1,
        );
        let mut entries = self
            .lock()
            .prepare_cached(&sql)?
            .query_map(params_from_iter(filter.values), summary)?
            .collect::<Result<Vec<_>, _>>()?;
        let size = size as usize;
        let more = entries.len() > size;
        entries.truncate(size);
        let next = entries.last().filter(|_| more).map(|last| Cursor {
            at: last.at,
            id: last.id,
        });
        Ok(Page { entries, next })
    }
}

/// The conditions of a query and the values bound to them.
#[derive(Default)]
struct Filter {
    sql: String,
    values: Vec<Value>,
}

impl Filter {
    fn and<const N: usize>(&mut self, condition: &str, values: [Value; N]) {
        self.sql.push_str(if self.sql.is_empty() {
            "WHERE "
        } else {
            " AND "
        });
        self.sql.push_str(condition);
        self.values.extend(values);
    }
}

fn summary(row: &Row<'_>) -> rusqlite::Result<EntrySummary> {
    let mut preview: String = row.get(4)?;
    let end = preview.char_indices().nth(PREVIEW_CHARS).map(|(at, _)| at);
    if let Some(end) = end {
        preview.truncate(end);
    }
    Ok(EntrySummary {
        id: EntryId(row.get(0)?),
        kind: row.get(1)?,
        at: timestamp(row, 2)?,
        favorite: row.get(3)?,
        preview: UserText::new(preview),
        truncated: end.is_some(),
        language: row.get(5)?,
        has_audio: row.get(6)?,
        was_edited: row.get(7)?,
        file: row.get(8)?,
    })
}

/// What the user typed as a full-text query: each word quoted, so nothing in it is an operator, and
/// matched by its beginning. None when there is no word in it.
fn search_expression(typed: &str) -> Option<String> {
    let words: Vec<String> = typed
        // A NUL would end the query for SQLite.
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .map(|word| format!("\"{}\"*", word.replace('"', "\"\"")))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}
