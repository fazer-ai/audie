//! The operating system behind the traits of `audie-platform`. Each one has the same functions, in a
//! file of its own.

#[cfg_attr(target_os = "macos", path = "system/macos.rs")]
#[cfg_attr(target_os = "windows", path = "system/windows.rs")]
#[cfg_attr(target_os = "linux", path = "system/linux.rs")]
mod current;

pub(crate) use current::{
    Marks, READS_WITH_MODEL, System, allow_support, ask_about_screen_again, guide,
    is_intel_on_apple, open_bar, reads_screen, reads_screen_so_far, reduced_motion, start_marks,
    support,
};
#[cfg(target_os = "linux")]
pub(crate) use current::{look_at_screen, program};

/// Why the word being read cannot be marked over other apps, by the code the window has a sentence
/// for. What a permission solves is not one: the window asks for it elsewhere.
pub(crate) fn highlight_problem() -> Option<&'static str> {
    use audie_inplace::capability::Capability;
    match current::capability() {
        Capability::Works | Capability::NeedsUser(_) => None,
        problem => Some(problem.code()),
    }
}
