//! The operating system behind the traits of `audie-platform`. Each one has the same functions, in a
//! file of its own.

#[cfg_attr(target_os = "macos", path = "system/macos.rs")]
#[cfg_attr(target_os = "windows", path = "system/windows.rs")]
#[cfg_attr(target_os = "linux", path = "system/linux.rs")]
mod current;

#[cfg(target_os = "linux")]
pub(crate) use current::program;
pub(crate) use current::{
    Marks, READS_SCREEN, System, allow_support, guide, is_intel_on_apple, open_bar, reduced_motion,
    start_marks, support,
};

/// Why the word being read cannot be marked over other apps, by the code the window has a sentence
/// for. What a permission solves is not one: the window asks for it elsewhere.
pub(crate) fn highlight_problem() -> Option<&'static str> {
    use audie_inplace::capability::Capability;
    match current::capability() {
        Capability::Works | Capability::NeedsUser(_) => None,
        problem => Some(problem.code()),
    }
}
