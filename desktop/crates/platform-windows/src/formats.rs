//! Which clipboard formats are saved to be put back, and what goes with the ones written here.
//!
//! Windows makes some formats out of others when an app asks for them, and offers them after the ones
//! the app wrote. So leaving those out loses nothing.

use audie_user_text::UserText;

use crate::host::Contents;
use crate::lines;

const DIB: u32 = 8;
const RIFF: u32 = 11;
const WAVE: u32 = 12;
pub(crate) const UNICODE_TEXT: u32 = 13;
/// Its data is a handle, which `sys` turns into bytes and back.
pub(crate) const ENHANCED_METAFILE: u32 = 14;
const FILES: u32 = 15;
const LOCALE: u32 = 16;
const DIB_V5: u32 = 17;

/// The first number of the formats that apps register by name.
const FIRST_NAMED: u32 = 0xC000;

/// Points to a window of the app that copied, for OLE. Put back by another app it points nowhere.
const LIVE_OBJECT: &str = "DataObject";

/// The first two keep a write out of the history (Win+V), of the clipboard of other devices and of
/// the apps that follow the convention. The last says the same for the other devices alone.
pub(crate) const MARKS: [(&str, u32); 3] = [
    ("ExcludeClipboardContentFromMonitorProcessing", 1),
    ("CanIncludeInClipboardHistory", 0),
    ("CanUploadToCloudClipboard", 0),
];

/// Holds the number of a write of this app, so it can be told later that the clipboard is still ours.
pub(crate) const OWN_MARK: &str = "ai.fazer.audie.write";

/// A format an app offers. The ones of the system have no name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Offer {
    pub format: u32,
    pub name: Option<String>,
}

/// The offers to save, in order.
///
/// The rest is either made again by Windows (`CF_TEXT` from `CF_UNICODETEXT`, `CF_BITMAP` from
/// `CF_DIB`, `CF_METAFILEPICT` from `CF_ENHMETAFILE`) or a handle that means something only to the
/// app that wrote it.
pub(crate) fn to_save(offers: &[Offer]) -> Vec<u32> {
    let mut image = false;
    offers
        .iter()
        .filter(|offer| match offer.format {
            // Both come from the same picture. The first is the app's.
            DIB | DIB_V5 => !std::mem::replace(&mut image, true),
            FIRST_NAMED.. => ![Some(LIVE_OBJECT), Some(OWN_MARK)].contains(&offer.name.as_deref()),
            4..=6 | RIFF | WAVE | UNICODE_TEXT | ENHANCED_METAFILE | FILES | LOCALE => true,
            _ => false,
        })
        .map(|offer| offer.format)
        .collect()
}

pub(crate) fn from_text(text: &UserText) -> Contents {
    let bytes = lines::for_windows(text.expose())
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_ne_bytes)
        .collect();
    Contents(vec![(UNICODE_TEXT, bytes)])
}

/// `CF_UNICODETEXT` ends at the first zero, and what comes after it is not text.
pub(crate) fn to_text(bytes: &[u8]) -> UserText {
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|&pair| u16::from_ne_bytes(pair))
        .take_while(|&unit| unit != 0)
        .collect();
    UserText::new(lines::from_app(&String::from_utf16_lossy(&units)))
}
