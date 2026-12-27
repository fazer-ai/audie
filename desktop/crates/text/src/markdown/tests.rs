use super::to_display_text;

#[test]
fn strips_common_markdown_formatting_without_losing_flow() {
    let markdown = r#"
## Heading

This is **important** and includes a [helpful link](https://example.com/docs/getting-started).

- First bullet
- Second bullet with `snake_case` inline code

> Quoted thought
"#;

    let spoken = to_display_text(markdown);
    assert!(spoken.contains("Heading."));
    assert!(spoken.contains("This is important and includes a helpful link."));
    assert!(spoken.contains("First bullet."));
    assert!(spoken.contains("Second bullet with snake case inline code."));
    assert!(spoken.contains("Quote: Quoted thought."));
    assert!(!spoken.contains("##"));
    assert!(!spoken.contains("**"));
    assert!(!spoken.contains('`'));
}

#[test]
fn handles_code_fences_and_fallback_links_intentionally() {
    let markdown = r#"
See <https://example.com/docs/api-reference>.

```rust
fn main() {
println!("hello");
}
```
"#;

    let spoken = to_display_text(markdown);
    assert!(spoken.contains("example com docs api reference"));
    assert!(spoken.contains("Code example omitted."));
    assert!(!spoken.contains("```"));
    assert!(!spoken.contains("println!"));
}

#[test]
fn preserves_ordered_list_and_task_list_structure() {
    let markdown = r#"
1. Install dependencies
2. Run tests

- [x] Ship fix
- [ ] Write follow-up
"#;

    let spoken = to_display_text(markdown);
    assert!(spoken.contains("1. Install dependencies."));
    assert!(spoken.contains("2. Run tests."));
    assert!(spoken.contains("Completed. Ship fix."));
    assert!(spoken.contains("Not completed. Write follow-up."));
}

#[test]
fn keeps_contractions_and_quoted_words_intact() {
    assert_eq!(
        to_display_text("I don't know, it's fine. We'll see."),
        "I don’t know, it’s fine. We’ll see."
    );
    assert_eq!(
        to_display_text("Kokoro's voice isn't 'quoted' here."),
        "Kokoro’s voice isn’t ‘quoted’ here."
    );
    assert_eq!(to_display_text("rock 'n' roll"), "rock ‘n’ roll.");
}

#[test]
fn normalizes_real_repository_markdown_without_raw_markup_artifacts() {
    let spoken = to_display_text(include_str!("fixtures/readme.md"));

    assert!(spoken.contains("fazer.ai audie"));
    assert!(!spoken.contains("```"));
    assert!(!spoken.contains("## "));
    assert!(!spoken.contains("**"));
    assert!(spoken.len() > 1000);
}

#[test]
fn decodes_named_and_numeric_html_entities_in_html_blocks() {
    let markdown = r#"
<span>AT&amp;T uses smart quotes: &#8217;hello&#8217; and &#x2014; dash.</span>
"#;

    let spoken = to_display_text(markdown);
    assert!(spoken.contains("AT&T uses smart quotes: ’hello’ and — dash."));
}

#[test]
fn preserves_unknown_or_incomplete_entities_as_literal_text() {
    let markdown = r#"
Keep &custom; visible and preserve dangling &entity text.
"#;

    let spoken = to_display_text(markdown);
    assert!(spoken.contains("Keep &custom; visible and preserve dangling &entity text."));
}

#[test]
fn a_list_copied_from_a_page_is_read() {
    let copied = "Leve para a viagem:\n\n    Um casaco\n    • Dois livros\n\nE boa viagem.";
    assert_eq!(
        to_display_text(copied),
        "Leve para a viagem:\n\nUm casaco.\n\nDois livros.\n\nE boa viagem."
    );
}

#[test]
fn what_stands_for_a_mark_is_in_the_language_of_the_text() {
    let spoken = to_display_text(
        "Rode este comando antes de abrir o aplicativo:\n\n```sh\nls\n```\n\n> Não esqueça de salvar.",
    );
    assert!(spoken.contains("Exemplo de código omitido."), "{spoken}");
    assert!(spoken.contains("Citação: Não esqueça"), "{spoken}");
}

#[test]
fn an_ampersand_that_starts_no_entity_takes_nothing_with_it() {
    let line = "<div>Smith & Sons will pay &lt;all&gt; of it tomorrow; and Q&A</div>";
    assert_eq!(
        to_display_text(line),
        "Smith & Sons will pay <all> of it tomorrow; and Q&A."
    );
}

#[test]
fn the_minus_of_an_indented_amount_is_no_bullet() {
    let copied =
        "Extrato de hoje:\n\n    -€ 5\n    - Dois livros\n    -5 °C\n    -----\n    -Leite";
    assert_eq!(
        to_display_text(copied),
        "Extrato de hoje:\n\n-€ 5.\n\nDois livros.\n\n-5 °C.\n\nLeite."
    );
}
