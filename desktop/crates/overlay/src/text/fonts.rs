use std::thread::{self, JoinHandle};

use cosmic_text::fontdb::Database;
use cosmic_text::{FontSystem, LayoutGlyph, SwashCache, SwashImage};

/// The font of the system's own windows, the first one found.
#[cfg(target_os = "macos")]
const FAMILIES: &[&str] = &[".SF NS", "Helvetica Neue"];
#[cfg(target_os = "windows")]
// The name inside the file. "Segoe UI Variable Text" is how Windows calls one of its instances.
const FAMILIES: &[&str] = &["Segoe UI Variable", "Segoe UI"];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const FAMILIES: &[&str] = &[
    "Ubuntu Sans",
    "Ubuntu",
    "Adwaita Sans",
    "Cantarell",
    "Noto Sans",
    "DejaVu Sans",
];

/// The fonts of the system and the glyphs drawn so far.
///
/// Finding the fonts reads the header of every font file, which takes up to a second right after the
/// computer starts. It happens aside, and only the first view with text waits for it.
pub(crate) struct Fonts {
    loading: Option<JoinHandle<FontSystem>>,
    system: Option<Box<FontSystem>>,
    glyphs: SwashCache,
}

impl Fonts {
    pub(crate) fn load() -> Self {
        let loading = thread::Builder::new()
            .name("audie-fonts".to_owned())
            .spawn(find)
            .inspect_err(|error| tracing::warn!(%error, "no thread to look for fonts"))
            .ok();
        Self {
            loading,
            system: None,
            glyphs: SwashCache::new(),
        }
    }

    #[cfg(test)]
    pub(super) fn none() -> Self {
        let system = FontSystem::new_with_locale_and_db("pt-BR".into(), Database::new());
        Self {
            loading: None,
            system: Some(Box::new(system)),
            glyphs: SwashCache::new(),
        }
    }

    pub(super) fn system(&mut self) -> &mut FontSystem {
        let loading = &mut self.loading;
        self.system.get_or_insert_with(|| {
            let found = loading.take().and_then(|thread| thread.join().ok());
            Box::new(found.unwrap_or_else(find))
        })
    }

    /// The picture of a glyph with its line starting at `origin`, and the pixel it goes on.
    pub(super) fn glyph(
        &mut self,
        glyph: &LayoutGlyph,
        origin: (f32, f32),
    ) -> Option<(&SwashImage, i32, i32)> {
        let place = glyph.physical(origin, 1.0);
        self.system();
        let system = self.system.as_mut()?;
        let image = self.glyphs.get_image(system, place.cache_key).as_ref()?;
        Some((
            image,
            place.x + image.placement.left,
            place.y - image.placement.top,
        ))
    }

    /// Lets go of the glyphs, which come back as they are drawn again.
    pub(crate) fn forget_glyphs(&mut self) {
        self.glyphs = SwashCache::new();
    }
}

fn find() -> FontSystem {
    let mut fonts = FontSystem::new();
    if let Some(family) = family(fonts.db(), FAMILIES) {
        fonts.db_mut().set_sans_serif_family(family);
    }
    fonts
}

fn family(fonts: &Database, wanted: &[&'static str]) -> Option<&'static str> {
    wanted.iter().copied().find(|wanted| {
        fonts
            .faces()
            .any(|face| face.families.iter().any(|(name, _)| name == wanted))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_shaped_cannot_reach_a_log() {
        assert!(log::STATIC_MAX_LEVEL <= log::LevelFilter::Info);
    }

    #[test]
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn the_font_of_the_system_is_found() {
        // Windows 10 and Windows Server do not have the first one.
        let has_first = cfg!(target_os = "macos")
            || std::path::Path::new(r"C:\Windows\Fonts\SegUIVar.ttf").exists();
        let wanted = if has_first { FAMILIES[0] } else { FAMILIES[1] };
        assert_eq!(family(find().db(), FAMILIES), Some(wanted));
    }

    #[test]
    fn a_system_with_none_of_the_fonts_is_no_error() {
        assert_eq!(family(&Database::new(), FAMILIES), None);
    }
}
