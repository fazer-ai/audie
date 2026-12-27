//! Counting words, and the function words that give a language away.

use super::Lang;

/// Characters of scripts written without spaces between words.
fn spaceless(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF // hiragana, katakana
        | 0x3400..=0x4DBF // CJK extension A
        | 0x4E00..=0x9FFF // CJK ideographs
    )
}

/// Words in `text`: runs of letters and digits, where a run in Japanese or
/// Chinese counts one word per two characters.
pub(super) fn word_count(text: &str) -> usize {
    text.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .filter(|w| w.chars().any(char::is_alphabetic))
        .map(|w| {
            let cjk = w.chars().filter(|c| spaceless(*c)).count();
            if cjk > 0 { cjk.div_ceil(2).max(1) } else { 1 }
        })
        .sum()
}

/// Common function words of the languages written in the Latin script
/// (the others are told apart by their script).
fn function_words(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::EnUs | Lang::EnGb => &[
            "the", "and", "of", "to", "is", "are", "was", "were", "with", "for", "this", "that",
            "these", "those", "you", "your", "it", "its", "not", "or", "but", "be", "been", "have",
            "has", "had", "will", "would", "can", "could", "should", "from", "at", "by", "an",
            "they", "we", "he", "she", "what", "which", "who", "when", "where", "how", "there",
            "their", "our", "my", "do", "does", "did", "if", "than", "then", "all", "any", "some",
            "just", "about", "into", "out", "up", "on", "in", "as", "so", "no", "yes", "please",
            "don't", "i", "me",
        ],
        Lang::PtBr => &[
            "o", "os", "a", "as", "de", "da", "do", "das", "dos", "em", "na", "no", "nas", "nos",
            "um", "uma", "uns", "umas", "para", "pra", "com", "que", "e", "é", "ao", "aos", "pela",
            "pelo", "pelas", "pelos", "isso", "isto", "este", "esta", "esse", "essa", "você",
            "não", "mais", "muito", "seu", "sua", "meu", "minha", "ele", "ela", "eles", "elas",
            "foi", "são", "está", "tem", "ou", "mas", "se", "sem", "como", "quando", "onde",
            "então", "já", "também", "depois", "porque", "até", "há", "nós", "vai",
        ],
        Lang::Es => &[
            "el", "la", "los", "las", "de", "del", "un", "una", "unos", "unas", "y", "en", "con",
            "por", "para", "que", "es", "son", "está", "no", "sí", "se", "lo", "le", "les", "al",
            "su", "sus", "mi", "yo", "tú", "él", "ella", "ellos", "pero", "como", "cuando",
            "donde", "muy", "más", "también", "este", "esta", "ese", "esa", "hay", "porque",
            "todo", "nos", "sin", "ya",
        ],
        Lang::Fr => &[
            "le", "la", "les", "un", "une", "des", "de", "du", "et", "en", "est", "sont", "dans",
            "pour", "avec", "sur", "par", "que", "qui", "ne", "pas", "il", "elle", "ils", "elles",
            "nous", "vous", "je", "tu", "on", "au", "aux", "ce", "cette", "ces", "son", "sa",
            "ses", "mon", "ma", "mes", "mais", "ou", "plus", "très", "aussi", "a", "été", "comme",
            "quand", "où",
        ],
        Lang::It => &[
            "il", "lo", "la", "i", "gli", "le", "un", "una", "uno", "di", "del", "della", "dei",
            "delle", "e", "è", "in", "con", "per", "che", "non", "si", "sono", "al", "alla", "ai",
            "da", "dal", "dalla", "ma", "come", "quando", "dove", "anche", "molto", "più",
            "questo", "questa", "quello", "quella", "mio", "mia", "suo", "sua", "io", "tu", "lui",
            "lei", "noi", "voi", "loro", "ha", "hanno", "perché", "tutto", "già", "nel", "nella",
        ],
        Lang::Hi | Lang::Ja | Lang::Zh => &[],
    }
}

/// How many words of `text` are function words of `a` but not of `b`, and
/// of `b` but not of `a`.
/// Function words count only between two languages in the Latin script:
/// next to another script, a Latin acronym ("IT") is no word.
pub(super) fn function_word_votes(text: &str, a: Lang, b: Lang) -> (usize, usize) {
    let (words_a, words_b) = (function_words(a), function_words(b));
    if words_a.is_empty() || words_b.is_empty() {
        return (0, 0);
    }
    let mut votes = (0, 0);
    for word in text
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .filter(|w| !w.is_empty())
    {
        let word = word.to_lowercase().replace('’', "'");
        let (in_a, in_b) = (
            words_a.contains(&word.as_str()),
            words_b.contains(&word.as_str()),
        );
        if in_a && !in_b {
            votes.0 += 1;
        } else if in_b && !in_a {
            votes.1 += 1;
        }
    }
    votes
}
