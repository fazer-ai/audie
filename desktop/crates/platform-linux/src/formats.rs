//! Which formats of a clipboard are worth saving.

/// Questions about the selection, and requests with an effect. Not formats.
const NOT_FORMATS: [&str; 7] = [
    "TARGETS",
    "TIMESTAMP",
    "MULTIPLE",
    "SAVE_TARGETS",
    "DELETE",
    "INSERT_PROPERTY",
    "INSERT_SELECTION",
];

const PNG: &str = "image/png";

/// The places in `names` of the formats to save, text first, in case there is no time for all.
///
/// An app with an image offers to convert it to every format it knows, and each takes a while on a
/// screenshot, so the PNG is enough when there is one.
pub(crate) fn worth_saving(names: &[String]) -> Vec<usize> {
    let has_png = names.iter().any(|name| name == PNG);
    let is_worth = |name: &str| {
        !NOT_FORMATS.contains(&name) && (name == PNG || !has_png || !name.starts_with("image/"))
    };
    let mut worth: Vec<usize> = (0..names.len())
        .filter(|at| is_worth(&names[*at]))
        .collect();
    worth.sort_by_key(|at| is_image(&names[*at]));
    worth
}

/// What the person copied when it is there, and not another way of saying it.
pub(crate) fn is_image(name: &str) -> bool {
    name.starts_with("image/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(names: &[&str]) -> Vec<String> {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        worth_saving(&names)
            .into_iter()
            .map(|at| names[at].clone())
            .collect()
    }

    #[test]
    fn the_formats_are_saved_and_the_questions_are_not() {
        assert_eq!(
            saved(&[
                "TIMESTAMP",
                "TARGETS",
                "text/html",
                "UTF8_STRING",
                "SAVE_TARGETS"
            ]),
            ["text/html", "UTF8_STRING"]
        );
    }

    #[test]
    fn an_image_is_saved_once_and_after_the_text() {
        assert_eq!(
            saved(&["image/bmp", "image/png", "image/tiff", "text/html"]),
            ["text/html", "image/png"]
        );
        assert_eq!(
            saved(&["image/bmp", "image/jpeg"]),
            ["image/bmp", "image/jpeg"]
        );
    }
}
