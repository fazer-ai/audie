//! What is said in place of a mark, in the language of the text around it.

use std::cell::OnceCell;

use crate::language::{Lang, main_language};

#[derive(Clone, Copy)]
pub(super) enum Mark {
    Code,
    Quote,
    Done,
    NotDone,
}

pub(super) struct Words<'a> {
    text: &'a str,
    /// Found out only for a text with one of these marks: it takes a while.
    is_portuguese: OnceCell<bool>,
}

impl<'a> Words<'a> {
    pub(super) fn of(text: &'a str) -> Self {
        Self {
            text,
            is_portuguese: OnceCell::new(),
        }
    }

    pub(super) fn say(&self, mark: Mark) -> &'static str {
        let is_portuguese = *self.is_portuguese.get_or_init(|| {
            main_language(self.text, &[Lang::EnUs, Lang::PtBr]) == Some(Lang::PtBr)
        });
        match (mark, is_portuguese) {
            (Mark::Code, true) => "Exemplo de código omitido.",
            (Mark::Code, false) => "Code example omitted.",
            (Mark::Quote, true) => "Citação:",
            (Mark::Quote, false) => "Quote:",
            (Mark::Done, true) => "Feito.",
            (Mark::Done, false) => "Completed.",
            (Mark::NotDone, true) => "Não feito.",
            (Mark::NotDone, false) => "Not completed.",
        }
    }
}
