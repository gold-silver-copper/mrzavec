//! Release-post form dump: the Interslavic announcement text for the
//! 2026-07-25 update is written here as `lang::speak` marker templates, so
//! every inflected surface form is produced by the `interslavic` crate rather
//! than typed from memory (INTERSLAVIC_TRANSLATION_GUIDANCE.md §1).
//!
//! `cargo run --example post_forms` prints the rendered post; the plain-text
//! rendering is what `scripts/check_lang.sh`'s `check-text` stage verifies.
use mrzavec::lang::speak;

/// Section heading, then its body lines. Headings are rendered separately so
/// the display layer's message-initial capitalization is not assumed here.
const POST: &[(&str, &[&str])] = &[
    (
        "",
        &[
            "Včera ⟨lp:byti:f⟩ ⟨pp:publikovati:f⟩ ⟨n:igra:nom⟩ Mŕzavec: věrny prěvod ⟨n:igra:gen⟩ Rogue 5.4.5 na međuslovjansky język.",
            "Dękujų za interes. Dneś jest ⟨a:novy:verzija:nom⟩ ⟨n:verzija:nom⟩.",
        ],
    ),
    (
        "⟨n:igra:nom:U⟩ v ⟨n:prěględka:loc⟩ ⟨v3:råbotati⟩ ⟨cav:bystry⟩",
        &[
            "Prěđe ⟨n:igra:nom⟩ ⟨lp:råbotati:f⟩ vsegda, takože tȯgda, kȯgda ⟨lp:čekati:f⟩ na tvoj hod.",
            "Nyně ⟨v3:råbotati⟩ jedino tȯgda, kȯgda sę ⟨v3:měnjati⟩ ⟨n:karta:nom⟩ ili ⟨n:sȯobčeńje:nom⟩.",
        ],
    ),
    (
        "⟨a:novy:obsluga:nom:U⟩ ⟨n:obsluga:nom⟩ bez ⟨n:tipkovnica:gen⟩",
        &[
            "⟨a:staly:spis:nom:U⟩ ⟨n:spis:nom⟩ ⟨n:komanda:gen:pl⟩ jest ⟨pp:odstråniti:m⟩; ⟨n:karta:nom⟩ ⟨v3:koristati⟩ ⟨veś:acc⟩ ⟨n:ekran:acc⟩.",
            "Dotyči @ ili status za možnosti. Dotyči ⟨n:karta:acc⟩ za možnosti ⟨n:pozicija:gen⟩.",
            "⟨a:izbrany:pozicija:nom:U⟩ ⟨n:pozicija:nom⟩ jest ⟨pp:označiti:f⟩. ⟨n:spis:nom:U⟩ ⟨v3:pokazati⟩ prigodne možnosti i ne ⟨v3:odkryvati⟩ tajny.",
        ],
    ),
    (
        "Izslědovati avtomatično",
        &[
            "⟨n:knopka:nom:U⟩ x: izslěduješ avtomatično.",
            "V možnosťah ⟨n:pozicija:gen⟩ ⟨vim:izbirati⟩ «Izslědovati tamo»: ⟨n:igra:nom⟩ ⟨v3:idti⟩ toliko blizko k ⟨a:neznajemy:pozicija:dat⟩ ⟨n:pozicija:dat⟩, koliko možno.",
            "Avtomatično ideš jedino po ⟨a:znany:karta:loc⟩ ⟨a:bezopasny:karta:loc⟩ ⟨n:karta:loc⟩ i izběgaješ znane pasti.",
        ],
    ),
    (
        "Po ⟨n:smŕť:loc⟩ ⟨v3:načinati⟩ sę ⟨a:novy:igra:nom⟩ ⟨n:igra:nom⟩",
        &[
            "Prěđe ⟨n:igra:nom⟩ sę ⟨lp:končati:f⟩ i trěba ⟨lp:byti:n⟩ osvěžiti ⟨n:strånica:acc⟩.",
            "Nyně ⟨vim:izbirati⟩ «Dalje» — i ⟨v3:načinati⟩ sę ⟨a:novy:temnica:nom⟩ ⟨n:temnica:nom⟩ s ⟨a:novy:karta:ins⟩ ⟨n:karta:ins⟩.",
        ],
    ),
    (
        "Pomoć",
        &[
            "⟨n:ekran:nom:U⟩ «?» i ⟨n:strånica:nom⟩ nyně ⟨v3p:opisyvati⟩ ⟨n:obsluga:acc⟩ s ⟨n:myš:ins⟩ i bez ⟨n:myš:gen⟩.",
        ],
    ),
];

/// Non-language tokens, dropped in `--gate` mode. Mirrors
/// `scripts/extract_page_text.py`, which skips `<kbd>` key letters, glyphs,
/// digit-bearing tokens, and URLs for the same reason: they are not
/// Interslavic words and cannot be classified by `check-text`.
fn gate_line(line: &str) -> String {
    line.split_whitespace()
        .filter(|tok| {
            let word = tok.trim_matches(|c: char| !c.is_alphanumeric());
            !(word.is_empty()
                || word.chars().any(|c| c.is_ascii_digit())
                || word.contains('/')
                || matches!(word, "x" | "grift" | "rs" | "mrzavec" | "Rogue" | "Dalje"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() {
    let gate = std::env::args().any(|a| a == "--gate");
    let emit = |text: String| {
        let text = if gate { gate_line(&text) } else { text };
        if !text.trim().is_empty() {
            println!("{text}");
        }
    };
    for (heading, lines) in POST {
        if !heading.is_empty() {
            emit(if gate {
                speak(heading)
            } else {
                format!("\n## {}\n", speak(heading))
            });
        }
        for line in *lines {
            emit(speak(line));
        }
    }
    emit(speak("⟨vim:igrati⟩ tu: grift.rs/mrzavec"));
}
