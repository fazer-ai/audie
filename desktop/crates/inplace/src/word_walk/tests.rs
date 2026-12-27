use std::cell::Cell;

use super::find::spaceless;
use super::*;

/// A page as Chromium splits it: a word is a run of letters and digits
/// or one other visible character. A marker is a UTF-16 offset in the
/// page's text.
struct Page {
    text: Vec<u16>,
    /// Leaves for the contenteditable walk: UTF-16 ranges.
    leaves: Vec<Range<u32>>,
    /// The next query fails, once.
    fail_once: Cell<bool>,
    /// Gives each half of a surrogate pair as a word of its own, as
    /// Chromium does with an emoji.
    split_pairs: bool,
}

impl Page {
    fn new(text: &str) -> Self {
        Self {
            text: text.encode_utf16().collect(),
            leaves: Vec::new(),
            fail_once: Cell::new(false),
            split_pairs: false,
        }
    }

    fn at(&self, i: u32) -> Option<char> {
        char::decode_utf16(self.text.get(i as usize..)?.iter().copied())
            .next()
            .and_then(Result::ok)
    }

    fn is_word(c: char) -> bool {
        c.is_alphanumeric()
    }

    fn fail(&self) -> Result<(), SurfaceError> {
        if self.fail_once.replace(false) {
            Err(SurfaceError::Failed)
        } else {
            Ok(())
        }
    }
}

/// A marker anchored on a contenteditable container: the word walk
/// does not move from it, and it holds no text.
const CONTAINER: u32 = u32::MAX;

impl Markers for Page {
    type Marker = u32;

    fn next_word_end(&self, at: &u32) -> Result<Option<u32>, SurfaceError> {
        self.fail()?;
        if *at == CONTAINER {
            return Ok(Some(CONTAINER));
        }
        let mut i = *at;
        while self.at(i).is_some_and(char::is_whitespace) {
            i += 1;
        }
        if self.split_pairs
            && self
                .text
                .get(i as usize)
                .is_some_and(|u| (0xD800..0xE000).contains(u))
        {
            return Ok(Some(i + 1));
        }
        let Some(c) = self.at(i) else {
            return Ok(None);
        };
        if !Self::is_word(c) || spaceless(c) {
            return Ok(Some(i + c.len_utf16() as u32));
        }
        while let Some(c) = self.at(i).filter(|c| Self::is_word(*c) && !spaceless(*c)) {
            i += c.len_utf16() as u32;
        }
        Ok(Some(i))
    }

    fn previous_word_start(&self, at: &u32) -> Result<Option<u32>, SurfaceError> {
        if *at == CONTAINER {
            return Ok(Some(CONTAINER));
        }
        let mut i = *at;
        let prev = |i: u32| {
            (i > 0).then(|| {
                let back = if (0xDC00..0xE000).contains(&self.text[i as usize - 1]) {
                    2
                } else {
                    1
                };
                (i - back, self.at(i - back).unwrap())
            })
        };
        let Some((j, c)) = prev(i) else {
            return Ok(None);
        };
        if !Self::is_word(c) || spaceless(c) {
            return Ok(Some(j));
        }
        while let Some((j, _)) = prev(i).filter(|(_, c)| Self::is_word(*c) && !spaceless(*c)) {
            i = j;
        }
        Ok(Some(i))
    }

    fn next(&self, at: &u32) -> Result<Option<u32>, SurfaceError> {
        if *at == CONTAINER {
            return Ok(Some(CONTAINER));
        }
        Ok(((*at as usize) < self.text.len()).then_some(at + 1))
    }

    fn string(&self, from: &u32, to: &u32) -> Result<String, SurfaceError> {
        if *from == CONTAINER || *to == CONTAINER {
            return Ok(String::new());
        }
        Ok(String::from_utf16_lossy(
            &self.text[*from as usize..*to as usize],
        ))
    }

    fn same(&self, a: &u32, b: &u32) -> bool {
        a == b
    }

    fn leaves(&self, _at: &u32) -> Result<Leaves<u32>, SurfaceError> {
        Ok(self.leaves.iter().map(|r| (r.start, r.end)).collect())
    }
}

/// The UTF-16 range of `needle` in `text`, from byte `from`.
fn range16(text: &str, needle: &str, from: usize) -> Range<u32> {
    let at = from + text[from..].find(needle).unwrap();
    let start = text[..at].encode_utf16().count() as u32;
    start..start + needle.encode_utf16().count() as u32
}

/// The page's text at the markers placed for `needle`, a range of the
/// selected text.
fn placed(walk: &mut WordWalk<u32>, page: &Page, raw: &str, needle: &str) -> Option<String> {
    let (a, b) = walk.markers(page, range16(raw, needle, 0)).unwrap()?;
    Some(page.string(&a, &b).unwrap())
}

#[test]
fn every_word_of_a_selection_lands_on_its_own_text() {
    let page_text = "Título. O leitor da fazer.ai destaca a palavra, sem abrir outra janela. Fim";
    let page = Page::new(page_text);
    let sel = range16(page_text, "O leitor", 0).start..range16(page_text, "janela.", 0).end;
    let raw = String::from_utf16(&page.text[sel.start as usize..sel.end as usize]).unwrap();
    let mut walk = WordWalk::new(&raw, sel.start, sel.end);
    for word in [
        "O",
        "leitor",
        "fazer.ai",
        "palavra,",
        "palavra",
        "janela.",
        "outra janela",
    ] {
        assert_eq!(placed(&mut walk, &page, &raw, word).as_deref(), Some(word));
    }
}

#[test]
fn a_range_inside_a_word_is_stepped_to_and_checked() {
    let page = Page::new("bem-vindo ao meio");
    let raw = "bem-vindo ao meio";
    let mut walk = WordWalk::new(raw, 0, 17);
    assert_eq!(placed(&mut walk, &page, raw, "ndo").as_deref(), Some("ndo"));
    assert_eq!(
        placed(&mut walk, &page, raw, "bem-vindo").as_deref(),
        Some("bem-vindo")
    );
}

#[test]
fn a_range_stepped_to_over_other_text_is_not_placed() {
    // The page changed after "um": what is a few characters on is not the
    // selected text anymore.
    let page = Page::new("um cinco dois");
    let raw = "um trens dois";
    let mut walk = WordWalk::new(raw, 0, 13);
    assert_eq!(placed(&mut walk, &page, raw, "tr"), None);
    assert_eq!(placed(&mut walk, &page, raw, "um").as_deref(), Some("um"));
}

#[test]
fn a_range_far_from_any_word_boundary_is_not_stepped_to() {
    let raw = format!("um {}", "a".repeat(60));
    let page = Page::new(&raw);
    let mut walk = WordWalk::new(&raw, 0, 63);
    assert!(walk.markers(&page, 3..3 + MAX_STEPS).unwrap().is_some());
    assert_eq!(walk.markers(&page, 3..4 + MAX_STEPS).unwrap(), None);
}

#[test]
fn line_breaks_and_a_bullet_between_words_are_skipped() {
    // The selected text has a paragraph break where the page has one
    // line break, and a bullet the page does not give as a word.
    let page = Page::new("Primeiro parágrafo.\n• Segundo item");
    let raw = "Primeiro parágrafo.\n\n• Segundo item";
    let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
    assert_eq!(
        placed(&mut walk, &page, raw, "Segundo").as_deref(),
        Some("Segundo")
    );
    assert_eq!(
        placed(&mut walk, &page, raw, "item").as_deref(),
        Some("item")
    );
}

#[test]
fn a_word_outside_the_selected_text_is_never_placed() {
    let page = Page::new("um dois três");
    let raw = "um dois três";
    let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
    // Past the end of the selected text.
    assert_eq!(walk.markers(&page, 10..14).unwrap(), None);
    // An empty range.
    assert_eq!(walk.markers(&page, 3..3).unwrap(), None);
}

#[test]
fn a_page_word_that_the_selection_lacks_does_not_shift_the_rest() {
    // The page reads an image's label where the selected text has none.
    let page = Page::new("antes Figura depois do fim");
    let raw = "antes depois do fim";
    let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
    assert_eq!(
        placed(&mut walk, &page, raw, "depois").as_deref(),
        Some("depois")
    );
    assert_eq!(placed(&mut walk, &page, raw, "fim").as_deref(), Some("fim"));
}

#[test]
fn a_failed_query_is_retried_from_where_the_walk_stopped() {
    let page = Page::new("um dois três quatro");
    let raw = "um dois três quatro";
    let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
    page.fail_once.set(true);
    assert_eq!(
        walk.markers(&page, range16(raw, "três", 0)),
        Err(SurfaceError::Failed)
    );
    assert_eq!(
        placed(&mut walk, &page, raw, "três").as_deref(),
        Some("três")
    );
}

#[test]
fn a_container_anchored_start_walks_the_leaves() {
    // A contenteditable: the selection's start marker anchors on the
    // container, the words are reached through its text leaves, and the
    // leaf before the selection is skipped.
    let text = "Antes da seleção. O leitor destaca a palavra.";
    let mut page = Page::new(text);
    let before = range16(text, "Antes da seleção.", 0);
    let selected = range16(text, "O leitor destaca a palavra.", 0);
    page.leaves = vec![before, selected.clone()];
    let raw = "O leitor destaca a palavra.";
    let mut walk = WordWalk::new(raw, CONTAINER, selected.end);
    for word in ["O", "destaca", "a palavra"] {
        assert_eq!(placed(&mut walk, &page, raw, word).as_deref(), Some(word));
    }
}

#[test]
fn half_an_emoji_does_not_end_the_leaf() {
    // Chromium gives each half of the emoji as a word, which reads as
    // U+FFFD: the words after it in the same leaf are still placed.
    // The words far past the emoji are out of reach of stepping one
    // character at a time from the last word placed.
    let raw = "Um emoji 🙂 no meio de uma frase comprida que vai bem longe até o fim.";
    let text = format!("Antes. {raw}");
    let mut page = Page::new(&text);
    page.split_pairs = true;
    let before = range16(&text, "Antes.", 0);
    let selected = range16(&text, raw, 0);
    page.leaves = vec![before, selected.clone()];
    let mut walk = WordWalk::new(raw, CONTAINER, selected.end);
    for word in ["emoji", "no", "comprida", "fim"] {
        assert_eq!(placed(&mut walk, &page, raw, word).as_deref(), Some(word));
    }
}

#[test]
fn half_an_emoji_in_the_page_words_is_skipped() {
    let raw = "Um emoji 🙂 no meio de uma frase comprida que vai bem longe até o fim.";
    let mut page = Page::new(raw);
    page.split_pairs = true;
    let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
    for word in ["emoji", "no", "comprida", "fim"] {
        assert_eq!(placed(&mut walk, &page, raw, word).as_deref(), Some(word));
    }
}
