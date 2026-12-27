//! Random text made of the pieces the rules react to.

/// Small deterministic generator (xorshift), so the property test needs
/// no extra crate and every failure is reproducible from its seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[(self.next() % items.len() as u64) as usize]
    }
}

/// What the random texts are made of.
const PIECES: &[&str] = &[
    "R$",
    "US$",
    "U$",
    "€",
    "$",
    "%",
    "º",
    "ª",
    "°",
    "°C",
    "h",
    ":",
    "/",
    "-",
    ".",
    ",",
    " ",
    " ",
    " ",
    "às",
    "das",
    "versão",
    "Version",
    "mil",
    "mi",
    "bi",
    "kg",
    "km/h",
    "m²",
    "x",
    "GB",
    "fev",
    "março",
    "29",
    "02",
    "ago",
    "mais",
    "de",
    "CPF",
    "IBGE",
    "fazer.ai",
    "www.",
    "@",
    "+",
    "=",
    "&",
    "_",
    "SKU",
    "XIV",
    "Dom",
    "século",
    "pessoas",
    "doses",
    "0",
    "1",
    "2",
    "5",
    "9",
    "00",
    "12",
    "31",
    "59",
    "99",
    "100",
    "1000",
    "2026",
    "1.234",
    "1.234,56",
    "0,5",
    "12.50",
    "18446744073709551616",
    "99999999999999999999999",
    "١",
    "٣",
    "۵",
    "१",
    "１",
    "\u{0301}",
    "é",
    "ç",
    "Ä",
    "🎉",
    "\u{200d}",
    "ß",
    "İ",
];

/// Up to 12 pieces glued together.
pub(super) fn text(seed: u64) -> String {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let len = 1 + rng.next() % 12;
    (0..len).map(|_| rng.pick(PIECES)).collect()
}
