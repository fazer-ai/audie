//! The installed fonts.
#![allow(unsafe_code, reason = "the attributes of a font are untyped")]

use audie_inplace::color::Rgba;
use audie_user_text::UserText;
use objc2::msg_send;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSFont, NSFontDescriptor, NSFontDescriptorSymbolicTraits, NSFontFamilyAttribute,
    NSFontWeightBold, NSFontWeightRegular,
};
use objc2_core_foundation::{CFArray, CFRetained, CFString, CFType};
use objc2_core_text::CTFontManagerCopyAvailableFontFamilyNames;
use objc2_foundation::{NSDictionary, NSString};

use super::{Mac, font};
use crate::font_guess::SYSTEM_FAMILY;
use crate::host::{Face, Style, Typefaces};

/// The threads these run on have no pool of their own.
impl Typefaces for Mac {
    fn face(&self, family: &str, style: Style) -> Option<Face> {
        autoreleasepool(|_| {
            let found = if family == SYSTEM_FAMILY {
                system(style)
            } else {
                in_family(family, style)
            };
            describe(&*found?)
        })
    }

    fn face_named(&self, name: &str, size: f64) -> Option<Face> {
        autoreleasepool(|_| describe(&*font::named(name, size)?))
    }

    fn widths(&self, name: &str, size: f64, texts: &[&UserText]) -> Option<Vec<f64>> {
        autoreleasepool(|_| {
            let font = font::named(name, size)?;
            let attributes = font::attributes(&font, Rgba::hex(0));
            let width = |text: &&UserText| font::width(text.expose(), &attributes);
            Some(texts.iter().map(width).collect())
        })
    }

    fn families(&self) -> Vec<String> {
        // SAFETY: it takes nothing and gives an owned array.
        let names = unsafe { CTFontManagerCopyAvailableFontFamilyNames() };
        // SAFETY: an array of Core Foundation objects, whose types are checked below.
        let names = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(names) };
        names
            .iter()
            .filter_map(|name| name.downcast::<CFString>().ok())
            .map(|name| name.to_string())
            .filter(|name| !name.starts_with('.'))
            .collect()
    }
}

fn describe(font: &NSFont) -> Option<Face> {
    Some(Face {
        name: font.fontName().to_string(),
        family: font.familyName()?.to_string(),
        ascent: font.ascender(),
        descent: -font.descender(),
        leading: font.leading(),
        fixed: font
            .fontDescriptor()
            .symbolicTraits()
            .contains(NSFontDescriptorSymbolicTraits::TraitMonoSpace),
    })
}

fn system(style: Style) -> Option<Retained<NSFont>> {
    // Its italic has a private name that no weight stands for.
    if style.italic {
        return None;
    }
    let weight = if style.bold {
        // SAFETY: a constant of the framework, set before any code of ours runs.
        unsafe { NSFontWeightBold }
    } else {
        // SAFETY: as above.
        unsafe { NSFontWeightRegular }
    };
    Some(NSFont::systemFontOfSize_weight(style.size, weight))
}

fn in_family(family: &str, style: Style) -> Option<Retained<NSFont>> {
    type Traits = NSFontDescriptorSymbolicTraits;
    let mut wanted = Traits::empty();
    wanted.set(Traits::TraitBold, style.bold);
    wanted.set(Traits::TraitItalic, style.italic);

    // SAFETY: a constant of the framework, set before any code of ours runs.
    let key = unsafe { NSFontFamilyAttribute };
    let name = NSString::from_str(family);
    let attributes = NSDictionary::from_slices(&[key], &[(*name).as_ref()] as &[&AnyObject]);
    // SAFETY: a family name under the key for it.
    let plain = unsafe { NSFontDescriptor::fontDescriptorWithFontAttributes(Some(&attributes)) };
    // The binding says it is never nil, and it is for a family that is not installed.
    // SAFETY: the method takes the bits of the traits and gives a descriptor or nil.
    let styled: Option<Retained<NSFontDescriptor>> =
        unsafe { msg_send![&*plain, fontDescriptorWithSymbolicTraits: wanted.bits()] };
    // By name: from the descriptor, AppKit sometimes gives no font while another thread asks for one.
    let font = font::named(&styled?.postscriptName()?.to_string(), style.size)?;

    let traits = font.fontDescriptor().symbolicTraits();
    let is_it = font.familyName()?.to_string().eq_ignore_ascii_case(family)
        && traits & (Traits::TraitBold | Traits::TraitItalic) == wanted;
    is_it.then_some(font)
}
