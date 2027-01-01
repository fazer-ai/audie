use super::{to_display, to_display_text};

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

#[test]
fn a_copied_table_pauses_between_its_cells_and_its_rows() {
    // As a browser copies them. The second has an empty cell, and the third a cell with two lines.
    assert_eq!(
        to_display_text("Cidade\tÁrea\nVila Serena\t310\nMonte Azul\t87"),
        "Cidade, Área;\nVila Serena, 310;\nMonte Azul, 87."
    );
    assert_eq!(
        to_display_text("Turma\tSegunda\tSexta\nAzul\t\tTeatro\nBranca\tDança\t"),
        "Turma, Segunda, Sexta;\nAzul, -, Teatro;\nBranca, Dança."
    );
    assert_eq!(
        to_display_text(
            "Etapa\tO que fazer\tPrazo\nPintura\tLixar a parede e passar\nduas demãos de tinta\t3 dias"
        ),
        "Etapa, O que fazer, Prazo;\nPintura, Lixar a parede e passar duas demãos de tinta, 3 dias."
    );
}

#[test]
fn a_sign_at_the_start_of_a_cell_stays() {
    let copied = "Exame\tValor\tFaixa\nHDL\t- 55\t> 40\nLDL\t+ 3\t# 2\nIdade\t*12*\t3. B";
    assert_eq!(
        to_display_text(copied),
        "Exame, Valor, Faixa;\nHDL, - 55, > 40;\nLDL, + 3, # 2;\nIdade, 12, 3. B."
    );
}

#[test]
fn what_is_around_a_copied_table_is_apart_from_it() {
    assert_eq!(
        to_display_text("As turmas:\n\nNome:\t**Azul**\nTurno:\tManhã.\n\nE só."),
        "As turmas:\n\nNome: Azul;\nTurno: Manhã.\n\nE só."
    );
}

#[test]
fn tabs_inside_code_are_no_table_and_hide_nothing_after_it() {
    for code in [
        "```\nnome\tidade\nana\t3\n```",
        "~~~~text\nnome\tidade\nana\t3\n~~~~",
        "- ```\n  nome\tidade\n  ana\t3\n  ```",
    ] {
        let copied = format!("Antes.\n\n{code}\n\nO resto do artigo.");
        let said = to_display_text(&copied);
        assert!(said.ends_with("O resto do artigo."), "{said}");
        assert!(!said.contains("idade"), "{said}");
        let table = "Turma\tDia\nAzul\t12\n";
        let said = to_display_text(&format!("{copied}\n\n{table}"));
        assert!(said.ends_with("Turma, Dia;\nAzul, 12."), "{said}");
    }
}

#[test]
fn tabs_before_the_lines_are_no_table() {
    let copied = "Leve:\n\n\tUm casaco\n\tDois livros\n\t\tE um mapa";
    assert_eq!(
        to_display_text(copied),
        "Leve:\n\nUm casaco.\n\nDois livros.\n\nE um mapa."
    );
}

/// The names given to each line of the display text of `text`.
fn columns(text: &str) -> Vec<Option<String>> {
    let display = to_display(text);
    assert_eq!(display.text, to_display_text(text));
    let mut at = 0;
    let mut names = Vec::new();
    for line in display.text.split_inclusive('\n') {
        if !line.trim().is_empty() {
            names.push(display.columns_at(at).map(str::to_owned));
        }
        at += line.len();
    }
    names
}

#[test]
fn each_row_of_a_table_has_the_names_of_its_columns_apart() {
    let names = Some("Cidade, Área (km²), Data".to_owned());
    let copied = "As cidades:\n\nCidade\tÁrea (km²)\tData\nVila Serena\t310\t3/8\nMonte Azul\t\t4/8\n\nE só.";
    assert_eq!(
        columns(copied),
        [None, None, names.clone(), names.clone(), None]
    );
    let written = "# As   cidades\n\n| Cidade | **Área** (km²) | Data |\n|---|---:|---|\n| Vila Serena | 310 | 3/8 |\n| Monte Azul |  | 4/8 |\n\nE só.\n\n| Turma | Dia |\n|---|---|\n| Azul | Sexta |";
    assert_eq!(
        columns(written),
        [
            None,
            None,
            names.clone(),
            names,
            None,
            None,
            Some("Turma, Dia".to_owned())
        ]
    );
}

#[test]
fn a_first_row_that_is_like_the_others_has_no_names() {
    for copied in [
        "Vila Serena\t310\nMonte Azul\t87\nRio Manso\t455",
        "2024\t310\n2025\t87\n2026\t455",
        "Azul\tDança\nVerde\tJudô\nBranca\tCoral",
        "US$ 12\tA-12\nUS$ 9\tA-13",
        "\tTotal\nJunho\t12\nJulho\t15",
    ] {
        assert!(columns(copied).iter().all(Option::is_none), "{copied}");
    }
    let quarters = "Setor\t1º trimestre\nVendas\t12 kg\nCompras\t10h30";
    assert!(columns(quarters)[1].is_some());
}
