use audie_user_text::UserText;

use crate::picture::{Line, text_of};

type Piece<'a> = (f64, f64, f64, f64, &'a str);

/// `left`, `top`, `width` and `height` in pixels, in the order they come.
fn read(pieces: &[Piece<'_>]) -> String {
    let lines: Vec<Line> = pieces
        .iter()
        .map(|&(left, top, width, height, text)| Line {
            text: UserText::new(text),
            left,
            top,
            width,
            height,
            words: Vec::new(),
        })
        .collect();
    text_of(&lines).into_exposed()
}

/// As Vision gave it, and so are the others. A browser copies the same text.
#[test]
fn a_table_read_by_column_has_its_rows_back() {
    let text = read(&[
        (78.0, 68.0, 97.0, 37.0, "Móvel"),
        (78.0, 138.0, 84.0, 38.0, "Mesa"),
        (78.0, 209.0, 116.0, 38.0, "Cadeira"),
        (78.0, 282.0, 113.0, 36.0, "Estante"),
        (246.0, 68.0, 128.0, 37.0, "Material"),
        (246.0, 138.0, 202.0, 38.0, "Madeira clara"),
        (245.0, 211.0, 84.0, 36.0, "Ferro"),
        (243.0, 280.0, 84.0, 39.0, "Vidro"),
        (496.0, 67.0, 99.0, 42.0, "Lugar"),
        (497.0, 139.0, 71.0, 34.0, "Sala"),
        (497.0, 211.0, 123.0, 35.0, "Cozinha"),
        (499.0, 280.0, 137.0, 36.0, "Escritório"),
    ]);
    assert_eq!(
        text,
        "Móvel\tMaterial\tLugar\nMesa\tMadeira clara\tSala\nCadeira\tFerro\tCozinha\nEstante\tVidro\tEscritório"
    );
}

#[test]
fn an_empty_cell_keeps_its_place() {
    let text = read(&[
        (75.0, 69.0, 103.0, 36.0, "Turma"),
        (76.0, 141.0, 71.0, 31.0, "Azul"),
        (76.0, 212.0, 89.0, 31.0, "Verde"),
        (78.0, 286.0, 103.0, 30.0, "Branca"),
        (235.0, 67.0, 142.0, 41.0, "Segunda"),
        (235.0, 141.0, 126.0, 38.0, "Natação"),
        (235.0, 284.0, 100.0, 34.0, "Dança"),
        (429.0, 70.0, 108.0, 33.0, "Quarta"),
        (426.0, 212.0, 110.0, 32.0, "Xadrez"),
        (428.0, 283.0, 108.0, 32.0, "Pintura"),
        (581.0, 68.0, 99.0, 34.0, "Sexta"),
        (581.0, 144.0, 99.0, 29.0, "Teatro"),
        (580.0, 211.0, 116.0, 34.0, "Música"),
    ]);
    assert_eq!(
        text,
        "Turma\tSegunda\tQuarta\tSexta\nAzul\tNatação\t\tTeatro\nVerde\t\tXadrez\tMúsica\nBranca\tDança\tPintura\t"
    );
}

#[test]
fn a_cell_with_two_lines_is_one_cell() {
    let text = read(&[
        (76.0, 68.0, 94.0, 42.0, "Etapa"),
        (75.0, 137.0, 111.0, 38.0, "Pintura"),
        (76.0, 246.0, 71.0, 39.0, "Piso"),
        (75.0, 316.0, 130.0, 41.0, "Limpeza"),
        (251.0, 67.0, 186.0, 44.0, "O que fazer"),
        (256.0, 139.0, 343.0, 39.0, "Lixar a parede e passar"),
        (256.0, 175.0, 311.0, 37.0, "duas demãos de tinta"),
        (256.0, 246.0, 392.0, 39.0, "Trocar as peças quebradas"),
        (256.0, 319.0, 246.0, 37.0, "Tirar o pó e lavar"),
        (253.0, 355.0, 153.0, 38.0, "as janelas"),
        (697.0, 70.0, 96.0, 35.0, "Prazo"),
        (698.0, 141.0, 94.0, 32.0, "3 dias"),
        (698.0, 248.0, 96.0, 36.0, "2 dias"),
        (701.0, 322.0, 76.0, 31.0, "1 dia"),
    ]);
    assert_eq!(
        text,
        "Etapa\tO que fazer\tPrazo\nPintura\tLixar a parede e passar duas demãos de tinta\t3 dias\nPiso\tTrocar as peças quebradas\t2 dias\nLimpeza\tTirar o pó e lavar as janelas\t1 dia"
    );
}

#[test]
fn what_is_around_a_table_stays_around_it() {
    let text = read(&[
        (47.0, 55.0, 442.0, 52.0, "Escolas por cidade"),
        (47.0, 142.0, 453.0, 41.0, "Os números são do último ano."),
        (70.0, 227.0, 118.0, 43.0, "Cidade"),
        (76.0, 297.0, 171.0, 40.0, "Vila Serena"),
        (73.0, 366.0, 170.0, 43.0, "Porto Claro"),
        (73.0, 437.0, 167.0, 39.0, "Monte Azul"),
        (76.0, 504.0, 157.0, 38.0, "Rio Manso"),
        (293.0, 225.0, 78.0, 42.0, "Área"),
        (293.0, 301.0, 63.0, 31.0, "310"),
        (290.0, 366.0, 92.0, 46.0, "1.204"),
        (288.0, 434.0, 50.0, 39.0, "87"),
        (293.0, 505.0, 63.0, 34.0, "455"),
        (429.0, 227.0, 170.0, 45.0, "População"),
        (429.0, 296.0, 105.0, 44.0, "12.450"),
        (426.0, 366.0, 110.0, 45.0, "98.732"),
        (426.0, 434.0, 92.0, 42.0, "3.120"),
        (426.0, 502.0, 107.0, 45.0, "27.900"),
        (
            47.0,
            591.0,
            515.0,
            40.0,
            "A contagem inclui as escolas rurais.",
        ),
        (649.0, 235.0, 123.0, 27.0, "Escolas"),
        (649.0, 304.0, 39.0, 26.0, "18"),
        (649.0, 372.0, 42.0, 29.0, "74"),
        (649.0, 442.0, 21.0, 29.0, "5"),
        (649.0, 513.0, 37.0, 26.0, "31"),
    ]);
    assert_eq!(
        text,
        "Escolas por cidade\n\nOs números são do último ano.\n\nCidade\tÁrea\tPopulação\tEscolas\nVila Serena\t310\t12.450\t18\nPorto Claro\t1.204\t98.732\t74\nMonte Azul\t87\t3.120\t5\nRio Manso\t455\t27.900\t31\n\nA contagem inclui as escolas rurais."
    );
}

#[test]
fn a_form_has_each_answer_with_its_question() {
    let text = read(&[
        (46.0, 54.0, 102.0, 35.0, "Nome:"),
        (47.0, 123.0, 105.0, 29.0, "Turma:"),
        (47.0, 194.0, 95.0, 27.0, "Turno:"),
        (489.0, 55.0, 180.0, 29.0, "Marina Teles"),
        (486.0, 123.0, 65.0, 29.0, "Azul"),
        (486.0, 194.0, 99.0, 26.0, "Manha"),
    ]);
    assert_eq!(text, "Nome:\tMarina Teles\nTurma:\tAzul\nTurno:\tManha");
}

#[test]
fn a_page_in_two_columns_is_no_table() {
    let text = read(&[
        (
            47.0,
            86.0,
            656.0,
            34.0,
            "A reunião de março começou cedo e tratou da",
        ),
        (
            47.0,
            118.0,
            668.0,
            43.0,
            "obra da escola nova. O grupo decidiu trocar as",
        ),
        (
            42.0,
            157.0,
            699.0,
            39.0,
            "janelas antes do inverno. Na semana seguinte, a",
        ),
        (
            47.0,
            196.0,
            646.0,
            34.0,
            "equipe visitou o terreno e mediu cada sala. O",
        ),
        (
            44.0,
            235.0,
            656.0,
            34.0,
            "relatório final sai no fim do mês, com as fotos.",
        ),
        (
            848.0,
            55.0,
            696.0,
            34.0,
            "Na semana seguinte, a equipe visitou o terreno e",
        ),
        (
            847.0,
            89.0,
            657.0,
            36.0,
            "mediu cada sala. O relatório final sai no fim do",
        ),
        (
            848.0,
            128.0,
            690.0,
            37.0,
            "mês, com as fotos. A reunião de março começou",
        ),
        (
            845.0,
            162.0,
            665.0,
            37.0,
            "cedo e tratou da obra da escola nova. O grupo",
        ),
        (
            845.0,
            204.0,
            604.0,
            32.0,
            "decidiu trocar as janelas antes do inverno.",
        ),
    ]);
    assert!(!text.contains('\t'), "{text}");
    assert!(text.contains("tratou da obra da escola nova"), "{text}");
}

/// With the text in the middle of the cell, no line of the first column is beside one of the second.
#[test]
fn a_short_cell_in_the_middle_of_a_tall_one_is_in_its_row() {
    let text = read(&[
        (0.0, 0.0, 100.0, 40.0, "Etapa"),
        (0.0, 120.0, 100.0, 40.0, "Pintura"),
        (0.0, 220.0, 100.0, 40.0, "Piso"),
        (300.0, 0.0, 200.0, 40.0, "O que fazer"),
        (300.0, 100.0, 300.0, 40.0, "Lixar a parede"),
        (300.0, 140.0, 300.0, 40.0, "e pintar"),
        (300.0, 220.0, 200.0, 40.0, "Trocar as peças"),
    ]);
    assert_eq!(
        text,
        "Etapa\tO que fazer\nPintura\tLixar a parede e pintar\nPiso\tTrocar as peças"
    );
}

/// As Vision gave it, without the last number, and the reader of Ubuntu the next one.
#[test]
fn a_number_in_the_middle_of_cells_of_two_lines_is_in_their_row() {
    let text = read(&[
        (74.0, 67.0, 153.0, 40.0, "Pintura da"),
        (69.0, 104.0, 165.0, 43.0, "frente toda"),
        (71.0, 183.0, 174.0, 41.0, "Limpeza do"),
        (71.0, 223.0, 107.0, 42.0, "quintal"),
        (69.0, 299.0, 167.0, 40.0, "Jardim dos"),
        (69.0, 338.0, 108.0, 39.0, "fundos"),
        (71.0, 415.0, 134.0, 41.0, "Troca do"),
        (71.0, 452.0, 154.0, 42.0, "piso velho"),
        (310.0, 88.0, 24.0, 36.0, "2"),
        (310.0, 205.0, 24.0, 31.0, "5"),
        (310.0, 319.0, 43.0, 36.0, "12"),
        (546.0, 69.0, 317.0, 33.0, "Duas demãos de tinta"),
        (546.0, 107.0, 231.0, 36.0, "clara por dentro"),
        (546.0, 183.0, 308.0, 41.0, "Só depois que a tinta"),
        (543.0, 229.0, 281.0, 31.0, "secar por completo"),
        (546.0, 302.0, 257.0, 34.0, "Poda das árvores"),
        (545.0, 339.0, 204.0, 38.0, "e grama nova"),
        (546.0, 417.0, 284.0, 33.0, "Retirada do entulho"),
        (546.0, 457.0, 207.0, 31.0, "no mesmo dia"),
    ]);
    assert_eq!(
        text,
        "Pintura da frente toda\t2\tDuas demãos de tinta clara por dentro\n\
         Limpeza do quintal\t5\tSó depois que a tinta secar por completo\n\
         Jardim dos fundos\t12\tPoda das árvores e grama nova\n\
         Troca do piso velho\t\tRetirada do entulho no mesmo dia"
    );
    let text = read(&[
        (27.0, 30.0, 149.0, 24.0, "O que falta fazer"),
        (40.0, 84.0, 79.0, 20.0, "Pintura da"),
        (198.0, 85.0, 158.0, 19.0, "Duas demãos de tinta"),
        (149.0, 95.0, 15.0, 20.0, "2"),
        (39.0, 107.0, 83.0, 20.0, "frente toda"),
        (197.0, 108.0, 117.0, 20.0, "clara por dentro"),
        (39.0, 149.0, 89.0, 23.0, "Limpeza do"),
        (197.0, 150.0, 154.0, 22.0, "Só depois que a tinta"),
        (38.0, 172.0, 56.0, 24.0, "quintal"),
        (150.0, 162.0, 14.0, 19.0, "5"),
        (196.0, 174.0, 141.0, 20.0, "secar por completo"),
        (39.0, 216.0, 85.0, 21.0, "Jardim dos"),
        (149.0, 226.0, 26.0, 23.0, "12"),
        (196.0, 217.0, 131.0, 20.0, "Poda das árvores"),
        (38.0, 239.0, 56.0, 21.0, "fundos"),
        (195.0, 242.0, 105.0, 20.0, "e grama nova"),
        (
            25.0,
            289.0,
            778.0,
            22.0,
            "A feira abre cedo no sábado, e quem chega antes das oito encontra as frutas mais frescas. Depois das dez o",
        ),
        (
            26.0,
            313.0,
            515.0,
            21.0,
            "movimento cresce, as filas ficam longas e os preços começam a mudar.",
        ),
    ]);
    assert_eq!(
        text,
        "O que falta fazer\n\n\
         Pintura da frente toda\t2\tDuas demãos de tinta clara por dentro\n\
         Limpeza do quintal\t5\tSó depois que a tinta secar por completo\n\
         Jardim dos fundos\t12\tPoda das árvores e grama nova\n\n\
         A feira abre cedo no sábado, e quem chega antes das oito encontra as frutas mais frescas. Depois das dez o movimento cresce, as filas ficam longas e os preços começam a mudar."
    );
}

/// Two tables that are slanted, as Vision gave them. The rows say less than the columns there.
#[test]
fn a_slanted_table_has_no_cell_between_the_lines_of_another() {
    let apart = read(&[
        (105.0, 89.0, 45.0, 19.0, "Arroz"),
        (104.0, 122.0, 48.0, 20.0, "Feijão"),
        (98.0, 154.0, 63.0, 25.0, "Lentilha"),
        (264.0, 102.0, 28.0, 24.0, "2,0"),
        (260.0, 136.0, 28.0, 24.0, "0,0"),
        (256.0, 170.0, 30.0, 22.0, "3,5"),
        (420.0, 122.0, 30.0, 18.0, "Sul"),
        (416.0, 154.0, 45.0, 22.0, "Norte"),
        (412.0, 187.0, 48.0, 24.0, "Leste"),
    ]);
    assert!(!apart.contains('\t'), "{apart}");
    let off_center = read(&[
        (112.0, 76.0, 48.0, 26.0, "Arroz"),
        (108.0, 112.0, 48.0, 22.0, "Feijão"),
        (102.0, 145.0, 64.0, 26.0, "Lentilha"),
        (98.0, 178.0, 46.0, 23.0, "Milho"),
        (94.0, 214.0, 44.0, 20.0, "Aveia"),
        (268.0, 100.0, 28.0, 20.0, "2,0"),
        (264.0, 132.0, 30.0, 24.0, "0,0"),
        (260.0, 166.0, 30.0, 22.0, "3,5"),
        (256.0, 200.0, 28.0, 22.0, "1,0"),
        (252.0, 234.0, 28.0, 22.0, "0,5"),
        (426.0, 122.0, 30.0, 18.0, "Sul"),
        (422.0, 136.0, 44.0, 42.0, "Note"),
        (416.0, 189.0, 45.0, 24.0, "Leste"),
        (411.0, 223.0, 51.0, 24.0, "Oeste"),
        (406.0, 254.0, 57.0, 28.0, "Centro"),
    ]);
    assert!(!off_center.contains('\t'), "{off_center}");
}

/// Its rows are as close as the lines of a cell.
#[test]
fn a_tight_table_has_a_row_for_each_line() {
    let text = read(&[
        (0.0, 0.0, 100.0, 40.0, "Mesa"),
        (0.0, 45.0, 100.0, 40.0, "Cadeira"),
        (0.0, 90.0, 100.0, 40.0, "Banco"),
        (300.0, 0.0, 100.0, 40.0, "Sala"),
        (300.0, 45.0, 100.0, 40.0, "Cozinha"),
        (300.0, 90.0, 100.0, 40.0, "Jardim"),
    ]);
    assert_eq!(text, "Mesa\tSala\nCadeira\tCozinha\nBanco\tJardim");
}

#[test]
fn a_menu_beside_a_page_is_no_table() {
    let text = read(&[
        (0.0, 0.0, 100.0, 40.0, "Início"),
        (0.0, 170.0, 100.0, 40.0, "Sobre"),
        (0.0, 340.0, 100.0, 40.0, "Contato"),
        (
            300.0,
            0.0,
            900.0,
            40.0,
            "A escola abriu as portas em março, com três",
        ),
        (
            300.0,
            50.0,
            900.0,
            40.0,
            "turmas de manhã e duas de tarde, e recebeu",
        ),
        (
            300.0,
            100.0,
            900.0,
            40.0,
            "alunos de toda a cidade. As aulas de música",
        ),
        (
            300.0,
            150.0,
            900.0,
            40.0,
            "começam depois do recreio, na sala maior, e",
        ),
        (
            300.0,
            200.0,
            900.0,
            40.0,
            "os pais podem assistir da varanda. No fim do",
        ),
        (
            300.0,
            250.0,
            900.0,
            40.0,
            "ano, cada turma prepara uma peça curta e",
        ),
        (
            300.0,
            300.0,
            900.0,
            40.0,
            "convida os vizinhos para ver o resultado no",
        ),
        (
            300.0,
            350.0,
            900.0,
            40.0,
            "pátio coberto ao lado da quadra.",
        ),
    ]);
    assert!(!text.contains('\t'), "{text}");
}
