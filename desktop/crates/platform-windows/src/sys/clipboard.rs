//! The clipboard, open for as short as possible: every other app waits meanwhile.
#![allow(unsafe_code, reason = "calls to the clipboard")]

use std::marker::PhantomData;

use audie_user_text::UserText;
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::Graphics::Gdi::{GetEnhMetaFileBits, HENHMETAFILE, SetEnhMetaFileBits};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::core::{Free, HSTRING, Owned};

use super::memory;
use crate::formats::{self, ENHANCED_METAFILE, MARKS, OWN_MARK, Offer, UNICODE_TEXT};
use crate::host::{BoardError, Contents, Seen, State};

pub(super) fn sequence() -> u32 {
    // SAFETY: it takes nothing.
    unsafe { GetClipboardSequenceNumber() }
}

pub(super) fn contents() -> Result<Seen<Contents>, BoardError> {
    let open = Open::new()?;
    let offers = open.offers();
    let chosen = formats::to_save(&offers);
    let saved: Vec<(u32, Vec<u8>)> = chosen
        .iter()
        .filter_map(|&format| Some((format, open.data(format)?)))
        .collect();
    if saved.is_empty() && !offers.is_empty() {
        return Err(BoardError::Failed);
    }
    if saved.len() < chosen.len() {
        // A promise whose app has quit, for one.
        tracing::debug!(lost = chosen.len() - saved.len(), "formats with no data");
    }
    Ok(open.seen(Contents(saved)))
}

pub(super) fn text() -> Result<Seen<Option<UserText>>, BoardError> {
    let open = Open::new()?;
    let text = open.data(UNICODE_TEXT);
    Ok(open.seen(text.map(|bytes| formats::to_text(&bytes))))
}

pub(super) fn replace(contents: &Contents, state: State) -> Result<Option<State>, BoardError> {
    // Made before anything is erased, so that a lack of memory leaves the clipboard as it is.
    let contents: Vec<(u32, Data)> = with_marks(contents)
        .iter()
        .map(|(format, bytes)| Some((*format, Data::new(*format, bytes)?)))
        .collect::<Option<_>>()
        .ok_or(BoardError::Failed)?;
    let open = Open::new()?;
    if !open.is_still(state) {
        return Ok(None);
    }
    // No two writes happen at the same number.
    let mark = sequence();
    let own = Data::new(registered(OWN_MARK), &mark.to_ne_bytes()).ok_or(BoardError::Failed)?;
    open.empty()?;
    if contents.is_empty() {
        return Ok(Some(State::Numbered(sequence())));
    }
    for (format, data) in contents {
        open.put(format, data)?;
    }
    open.put(registered(OWN_MARK), own)?;
    Ok(Some(State::Ours(mark)))
}

/// Nothing is marked when there is nothing, and what the user had keeps its own marks.
fn with_marks(contents: &Contents) -> Vec<(u32, Vec<u8>)> {
    let mut all = contents.0.clone();
    if all.is_empty() {
        return all;
    }
    for (name, value) in MARKS {
        let format = registered(name);
        if all.iter().all(|(other, _)| *other != format) {
            all.push((format, value.to_ne_bytes().to_vec()));
        }
    }
    all
}

/// The number of a format with a name, the same for every app until the person signs out.
fn registered(name: &str) -> u32 {
    // SAFETY: the name ends in zero and outlives the call.
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

/// The clipboard, open by this thread.
struct Open {
    _thread: PhantomData<*const ()>,
}

impl Open {
    fn new() -> Result<Self, BoardError> {
        // With no window, nobody has to answer when another app empties what is written here.
        // SAFETY: it may have no window, and `drop` closes it.
        unsafe { OpenClipboard(None) }.map_err(|_| BoardError::Busy)?;
        Ok(Self {
            _thread: PhantomData,
        })
    }

    /// The number is taken while it is still open, so it is the one of what was read.
    fn seen<T>(&self, value: T) -> Seen<T> {
        Seen {
            value,
            sequence: sequence(),
        }
    }

    fn is_still(&self, state: State) -> bool {
        match state {
            State::Numbered(number) => sequence() == number,
            State::Ours(mark) => self
                .data(registered(OWN_MARK))
                .is_some_and(|bytes| bytes.starts_with(&mark.to_ne_bytes())),
        }
    }

    fn offers(&self) -> Vec<Offer> {
        let mut last = 0;
        std::iter::from_fn(|| {
            // SAFETY: the clipboard is open. It gives the one after `last`, and zero at the end.
            last = unsafe { EnumClipboardFormats(last) };
            (last != 0).then_some(last)
        })
        .map(|format| Offer {
            format,
            name: name_of(format),
        })
        .collect()
    }

    /// `None` when the app promised it and does not give it.
    fn data(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open. The handle belongs to it and is only read here.
        let handle = unsafe { GetClipboardData(format) }.ok()?;
        if format == ENHANCED_METAFILE {
            return metafile_bytes(HENHMETAFILE(handle.0));
        }
        // SAFETY: the formats that are saved are blocks of global memory, and the clipboard is still
        // open, so nobody frees or changes them.
        unsafe { memory::bytes_of(HGLOBAL(handle.0)) }
    }

    fn empty(&self) -> Result<(), BoardError> {
        // SAFETY: the clipboard is open.
        unsafe { EmptyClipboard() }.map_err(|_| BoardError::Failed)
    }

    fn put(&self, format: u32, data: Data) -> Result<(), BoardError> {
        let handle = data.handle();
        // SAFETY: the clipboard is open, and the handle is of the kind the format takes.
        unsafe { SetClipboardData(format, Some(handle)) }.map_err(|_| BoardError::Failed)?;
        data.belongs_to_the_system();
        Ok(())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it pairs with `OpenClipboard`, on the same thread.
        if let Err(error) = unsafe { CloseClipboard() } {
            tracing::warn!(%error, "the clipboard did not close");
        }
    }
}

/// `None` for the formats of the system.
fn name_of(format: u32) -> Option<String> {
    let mut name = [0; 256];
    // SAFETY: the length goes with the buffer.
    let length = unsafe { GetClipboardFormatNameW(format, &mut name) };
    let length = usize::try_from(length).ok().filter(|&length| length > 0)?;
    Some(String::from_utf16_lossy(&name[..length]))
}

/// A format ready to go on the clipboard, freed if it does not get there.
enum Data {
    Block(Owned<HGLOBAL>),
    Metafile(Owned<HENHMETAFILE>),
}

impl Data {
    fn new(format: u32, bytes: &[u8]) -> Option<Self> {
        if format != ENHANCED_METAFILE {
            return memory::block_of(bytes).ok().map(Self::Block);
        }
        // SAFETY: the length goes with the slice. Bytes that are no metafile give null.
        let metafile = unsafe { SetEnhMetaFileBits(bytes) };
        // SAFETY: it was made here and nobody else frees it.
        (!metafile.is_invalid()).then(|| Self::Metafile(unsafe { Owned::new(metafile) }))
    }

    fn handle(&self) -> HANDLE {
        match self {
            Self::Block(block) => HANDLE(block.0),
            Self::Metafile(metafile) => HANDLE(metafile.0),
        }
    }

    /// The clipboard frees it from now on.
    fn belongs_to_the_system(self) {
        fn let_go<T: Free + Default>(mut owned: Owned<T>) {
            drop(std::mem::take(&mut *owned));
        }
        match self {
            Self::Block(block) => let_go(block),
            Self::Metafile(metafile) => let_go(metafile),
        }
    }
}

fn metafile_bytes(metafile: HENHMETAFILE) -> Option<Vec<u8>> {
    // SAFETY: the clipboard is open and owns the metafile. With no buffer it gives the size.
    let size = unsafe { GetEnhMetaFileBits(metafile, None) };
    let mut bytes = vec![0; usize::try_from(size).ok()?];
    // SAFETY: the same, and the length goes with the buffer.
    let written = unsafe { GetEnhMetaFileBits(metafile, Some(&mut bytes)) };
    (written > 0).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::thread;

    use windows::Win32::Graphics::Gdi::{
        BITMAPINFOHEADER, CloseEnhMetaFile, CreateBitmap, CreateEnhMetaFileW, LineTo,
    };

    use windows::Win32::UI::Controls::EM_SETSEL;
    use windows::Win32::UI::WindowsAndMessaging::{WM_COPY, WM_PASTE};

    use super::super::station;
    use super::*;

    const BITMAP: u32 = 2;
    const DIB: u32 = 8;
    const FILES: u32 = 15;

    fn write(contents: &Contents) -> State {
        let now = State::Numbered(sequence());
        replace(contents, now).unwrap().unwrap()
    }

    fn lend_text() -> State {
        write(&formats::from_text(&UserText::new("ditado")))
    }

    /// Without the marks, which are only of ours.
    fn saved() -> Contents {
        let marks = MARKS.map(|(name, _)| registered(name));
        let mut contents = contents().unwrap().value;
        contents.0.retain(|(format, _)| !marks.contains(format));
        contents
    }

    fn metafile() -> Vec<u8> {
        // SAFETY: every argument may be missing.
        let canvas = unsafe { CreateEnhMetaFileW(None, None, None, None) };
        // SAFETY: the canvas is open.
        assert!(unsafe { LineTo(canvas, 40, 30) }.as_bool());
        // SAFETY: the canvas is open and not used after this.
        let metafile = unsafe { CloseEnhMetaFile(canvas) };
        metafile_bytes(metafile).unwrap()
    }

    /// 2x1, 32 bits.
    fn picture() -> Vec<u8> {
        let mut bytes = Vec::new();
        for field in [size_of::<BITMAPINFOHEADER>() as u32, 2, 1, 32 << 16 | 1] {
            bytes.extend(field.to_ne_bytes());
        }
        bytes.resize(size_of::<BITMAPINFOHEADER>(), 0);
        bytes.extend([1, 2, 3, 0, 4, 5, 6, 0]);
        bytes
    }

    #[test]
    fn every_kind_of_content_comes_back() {
        let _turn = station::enter();
        let before = Contents(vec![
            (
                UNICODE_TEXT,
                formats::from_text(&UserText::new("maçã 🍎")).0[0].1.clone(),
            ),
            (registered("HTML Format"), b"<b>x</b>".to_vec()),
            (DIB, picture()),
            (ENHANCED_METAFILE, metafile()),
            (FILES, vec![7; 40]),
            (registered("Preferred DropEffect"), vec![2, 0, 0, 0]),
        ]);
        write(&before);
        let first = saved();
        lend_text();
        assert_eq!(text().unwrap().value.unwrap().expose(), "ditado");
        write(&first);
        let last = saved();

        assert!(last == first);
        for (format, bytes) in &before.0 {
            let found = last.0.iter().find(|(other, _)| other == format);
            // Windows rounds the size of a block up.
            assert!(found.unwrap().1.starts_with(bytes), "format {format}");
        }
    }

    #[test]
    fn a_picture_offered_as_a_handle_is_saved() {
        let _turn = station::enter();
        write(&Contents::default());
        let pixels = [9_u32, 8, 7, 6];
        // SAFETY: the pixels are as many as the size says, in 32 bits each.
        let bitmap = unsafe { CreateBitmap(2, 2, 1, 32, Some(pixels.as_ptr().cast())) };
        {
            let open = Open::new().unwrap();
            open.empty().unwrap();
            // SAFETY: the clipboard is open and takes the bitmap.
            unsafe { SetClipboardData(BITMAP, Some(HANDLE(bitmap.0))) }.unwrap();
        }
        let saved = saved();
        assert_eq!(saved.0.len(), 1, "{saved:?}");
        write(&saved);
        let open = Open::new().unwrap();
        assert!(open.offers().iter().any(|offer| offer.format == BITMAP));
    }

    #[test]
    fn a_clipboard_with_nothing_that_can_be_saved_is_refused() {
        let _turn = station::enter();
        write(&Contents::default());
        {
            // The numbers from here on mean something only to the app that uses them.
            const PRIVATE: u32 = 0x200;
            let open = Open::new().unwrap();
            open.empty().unwrap();
            open.put(PRIVATE, Data::new(PRIVATE, &[1]).unwrap())
                .unwrap();
        }
        assert_eq!(contents().unwrap_err(), BoardError::Failed);
    }

    #[test]
    fn nothing_is_written_over_what_somebody_else_wrote() {
        let _turn = station::enter();
        let ours = lend_text();
        write(&formats::from_text(&UserText::new("do usuário")));
        assert_eq!(replace(&Contents::default(), ours), Ok(None));
        assert_eq!(text().unwrap().value.unwrap().expose(), "do usuário");
    }

    #[test]
    fn what_is_written_is_marked_and_an_empty_clipboard_is_really_empty() {
        let _turn = station::enter();
        lend_text();
        {
            let open = Open::new().unwrap();
            for (name, value) in MARKS {
                let data = open.data(registered(name)).unwrap();
                assert!(data.starts_with(&value.to_ne_bytes()), "{name}");
            }
        }
        write(&Contents::default());
        assert_eq!(Open::new().unwrap().offers(), []);
    }

    #[test]
    fn two_writes_of_ours_are_not_the_same() {
        let _turn = station::enter();
        let first = lend_text();
        let second = lend_text();
        assert_eq!(replace(&Contents::default(), first), Ok(None));
        assert!(replace(&saved(), second).unwrap().is_some());
        // What was saved from ours does not pass for ours.
        assert_eq!(replace(&Contents::default(), second), Ok(None));
    }

    #[test]
    fn reading_does_not_change_the_number() {
        let _turn = station::enter();
        lend_text();
        let number = sequence();
        assert_eq!(contents().unwrap().sequence, number);
        assert_eq!(text().unwrap().sequence, number);
        assert_eq!(sequence(), number);
    }

    #[test]
    fn a_promise_is_kept_and_does_not_count_as_a_write() {
        let _turn = station::enter();
        let _app = station::promise_text();
        let before = sequence();
        let seen = contents().unwrap();
        assert_eq!((seen.sequence, sequence()), (before, before));
        lend_text();
        write(&seen.value);
        assert_eq!(text().unwrap().value.unwrap().expose(), "prometido");
    }

    #[test]
    fn what_a_field_copied_can_be_pasted_after_a_dictation() {
        let _turn = station::enter();
        let source = station::Window::open(station::RICH_EDIT, "maçã 🍎", 0);
        let target = station::Window::open(station::RICH_EDIT, "", 0);
        write(&Contents::default());
        source.send(EM_SETSEL, 0, -1);
        source.send(WM_COPY, 0, 0);
        let copied = contents().unwrap();
        // It copies more than text.
        assert!(copied.value.0.len() > 2, "{copied:?}");
        lend_text();
        target.send(WM_PASTE, 0, 0);
        write(&copied.value);
        target.send(WM_PASTE, 0, 0);
        target.send(EM_SETSEL, 0, -1);
        target.send(WM_COPY, 0, 0);
        assert_eq!(text().unwrap().value.unwrap().expose(), "ditadomaçã 🍎");
    }

    #[test]
    fn a_clipboard_open_by_somebody_else_is_busy() {
        let _turn = station::enter();
        write(&Contents::default());
        let (opened, wait) = channel();
        let (release, released) = channel::<()>();
        let holder = thread::spawn(move || {
            let window = station::own_window();
            // SAFETY: the window is of this thread.
            unsafe { OpenClipboard(Some(window)) }.unwrap();
            opened.send(()).unwrap();
            assert!(released.recv().is_err());
            // SAFETY: this thread opened it.
            unsafe { CloseClipboard() }.unwrap();
        });
        wait.recv().unwrap();
        assert_eq!(contents().unwrap_err(), BoardError::Busy);
        let now = State::Numbered(sequence());
        assert_eq!(replace(&Contents::default(), now), Err(BoardError::Busy));
        drop(release);
        holder.join().unwrap();
        contents().unwrap();
    }
}
