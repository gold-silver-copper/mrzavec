//! The `?` help screen entries, shared with the language-gate corpus and the
//! pointer command catalog. Help text, catalog categories, and contextual
//! action labels deliberately live in one table so a new printable command
//! cannot silently become unreachable by pointer.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandCategory {
    Explore,
    Combat,
    Items,
    Equipment,
    Information,
    System,
}

impl CommandCategory {
    pub const ALL: [Self; 6] = [
        Self::Explore,
        Self::Combat,
        Self::Items,
        Self::Equipment,
        Self::Information,
        Self::System,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Explore => "Izslědovańje",
            Self::Combat => "Boj",
            Self::Items => "Prědmet",
            Self::Equipment => "Orųžje i brȯnja",
            Self::Information => "Informacija",
            Self::System => "Igra",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActionImportance {
    Utility,
    Fallback,
    Contextual,
    Urgent,
}

pub const COMMANDS_LABEL: &str = "⟨n:komanda:nom:pl:U⟩…";
pub const ACTIONS_LABEL: &str = "⟨n:možnosť:nom:pl:U⟩";
pub const TRAVEL_ACTION_LABEL: &str = "Idti tamo";
pub const EXPLORE_TOWARD_ACTION_LABEL: &str = "Izslědovati tamo";

/// Full-word status labels for the landscape sidebar, in row order. The stacked
/// 80-column status row keeps Rogue's abbreviations (`Stųp`, `Zdr`, `Brȯn`,
/// `Izk`) because the spelled-out set needs roughly 100 columns; these are the
/// words used where the sidebar has room. They live here, beside the other
/// player-visible labels, so the language corpus gate covers them.
pub const STATUS_SIDEBAR_LABELS: &[&str] =
    &["Stųpenj", "Zlåto", "Zdråvje", "Sila", "Brȯnja", "Izkušeńje"];

/// Hunger states, shared by the stacked status row and the sidebar.
pub const HUNGER_LABELS: &[&str] = &["", "Glåd", "Slabosť", "Nemoć"];

/// Introductory pointer guidance rendered before the complete keyboard command
/// list in the `?` help screen. These are templates, not command entries:
/// gestures must not masquerade as keyboard commands in `HELP_ENTRIES`.
pub const POINTER_HELP_HEADING: &str = "⟨n:igra:nom:U⟩ bez ⟨n:tipkovnica:gen⟩";
pub const POINTER_HELP_LINES: &[&str] = &[
    "Možno igrati bez ⟨n:tipkovnica:gen⟩: ⟨vim:dotykati⟩ ⟨n:ekran:acc⟩ ili ⟨vim:koristati⟩ ⟨n:myš:acc⟩.",
    "⟨vim:dotykati:U⟩ @ ili status za ⟨n:možnosť:acc:pl⟩.",
    "⟨vim:dotykati:U⟩ ⟨n:karta:acc⟩ za ⟨n:možnosť:acc:pl⟩ ⟨n:pozicija:gen⟩.",
    "⟨vim:dotykati:U⟩ jedin råz za ⟨n:možnosť:acc:pl⟩, ne za idti.",
    "⟨pp:izbrati:f:nom:U⟩ ⟨n:pozicija:nom⟩ jest ⟨pp:označiti:f⟩.",
    "⟨n:spis:nom:U⟩ ⟨v3:pokazati⟩ ⟨a:prigodny:možnosť:acc:pl⟩ ⟨n:možnosť:acc:pl⟩ i ne ⟨v3:odkryvati⟩ ⟨n:tajna:acc:pl⟩.",
    "⟨vim:izbirati:U⟩ ⟨n:možnosť:acc⟩; ⟨vim:vlåčiti⟩ vně i ⟨vim:pustiti⟩: ⟨n:možnosť:nom⟩ ne jest ⟨pp:izbrati:f⟩.",
    "⟨vim:dotykati:U⟩ ⟨pp:pokazati:f:acc⟩ ⟨n:knopka:acc⟩ za ⟨n:prědmet:acc⟩ ili ⟨n:směr:acc⟩.",
    "⟨vim:dotykati:U⟩ ⟨pp:pokazati:f:acc⟩ ⟨n:knopka:acc⟩ za ⟨n:potvŕđeńje:acc⟩ ili ⟨n:nastavjeńje:acc⟩.",
    "⟨vim:dotykati:U⟩ ← za nazad; Dalje → za ⟨a:slědujųći:strånica:acc⟩ ⟨n:strånica:acc⟩.",
    "⟨vim:dotykati:U⟩ vně, da ⟨v2:zatvoriti⟩ ⟨n:spis:acc⟩; Escape: ⟨v2:vråtiti⟩ sę ili ⟨v2:zatvoriti⟩ ⟨n:spis:acc⟩.",
    "⟨n:komanda:nom:pl:U⟩… ⟨v3:pokazati⟩ ⟨veś:acc:f:pl⟩ ⟨n:komanda:acc:pl⟩.",
    "Kȯgda igra ⟨v3:prositi⟩ ⟨n:směr:acc⟩, ⟨vim:dotykati⟩ ⟨n:karta:acc⟩.",
    "Idti tamo: ⟨v2:idti⟩ do ⟨a:znany:pozicija:gen⟩ ⟨n:pozicija:gen⟩.",
    "Izslědovati tamo: ⟨v2:idti⟩ k ⟨a:neznajemy:pozicija:dat⟩ ⟨n:pozicija:dat⟩.",
    "Igra ⟨v3:idti⟩ toliko blizko k ⟨a:neznajemy:pozicija:dat⟩ ⟨n:pozicija:dat⟩, koliko možno.",
    "V ⟨n:možnosť:loc:pl⟩ @ ⟨vim:izbirati⟩ izslědovati.",
    "x: ⟨v2:izslědovati⟩ avtomatično.",
    "S ⟨n:myš:ins⟩ ⟨vim:dotykati⟩ ⟨n:karta:acc⟩ dvukråtno za idti ili izslědovati.",
    "Bez ⟨n:myš:gen⟩ ⟨vim:izbirati⟩ Idti tamo ili Izslědovati tamo.",
    "Ne trěba dotykati dvukråtno.",
    "S ⟨n:pŕst:ins:pl⟩ ⟨v2:uveličiti⟩ ⟨n:karta:acc⟩.",
    "⟨v2:dvigati:U⟩ ⟨pp:uveličiti:f:acc⟩ ⟨n:karta:acc⟩ ⟨n:pŕst:ins⟩.",
    "Avtomatično ⟨v2:idti⟩ jedino po ⟨a:znany:karta:loc⟩ ⟨a:bezopasny:karta:loc⟩ ⟨n:karta:loc⟩.",
    "⟨v2:izběgati:U⟩ ⟨a:znany:pasť:acc:pl⟩ ⟨n:pasť:acc:pl⟩.",
    "⟨v2:prěstavati:U⟩ pri ⟨a:novy:komanda:loc⟩ ⟨n:komanda:loc⟩, ⟨n:opasnosť:loc⟩, ⟨n:odkryťje:loc⟩ ili ⟨n:sȯobčeńje:loc⟩.",
    "⟨v2:prěstavati:U⟩ takože pri ⟨n:škoda:loc⟩ ili ⟨a:novy:stųpenj:loc⟩ ⟨n:stųpenj:loc⟩.",
    "⟨v2:prěstavati:U⟩ takože, kȯgda igra ⟨v3:čekati⟩ ⟨n:izbor:acc⟩ ili ne može idti dalje.",
];
pub const HELP_COMMANDS_HEADING: &str = "⟨n:komanda:nom:pl:U⟩";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpEntry {
    pub command: char,
    pub description: &'static str,
    pub print: bool,
    pub category: CommandCategory,
    pub action_label: Option<&'static str>,
    pub action_priority: Option<u8>,
    pub action_importance: Option<ActionImportance>,
}

impl HelpEntry {
    const fn new(
        command: char,
        description: &'static str,
        print: bool,
        category: CommandCategory,
    ) -> Self {
        Self {
            command,
            description,
            print,
            category,
            action_label: None,
            action_priority: None,
            action_importance: None,
        }
    }

    const fn action(
        command: char,
        description: &'static str,
        category: CommandCategory,
        action_label: &'static str,
        action_priority: u8,
        action_importance: ActionImportance,
    ) -> Self {
        Self {
            command,
            description,
            print: true,
            category,
            action_label: Some(action_label),
            action_priority: Some(action_priority),
            action_importance: Some(action_importance),
        }
    }
}

use ActionImportance::{Contextual, Fallback, Urgent, Utility};
use CommandCategory::{Combat, Equipment, Explore, Information, Items, System};

pub const HELP_ENTRIES: &[HelpEntry] = &[
    HelpEntry::new('?', "\tpokazati pomoć", true, Information),
    HelpEntry::new('/', "\topoznati znak", true, Information),
    HelpEntry::new('h', "\tvlěvo", true, Explore),
    HelpEntry::new('j', "\tdolu", true, Explore),
    HelpEntry::new('k', "\tgorě", true, Explore),
    HelpEntry::new('l', "\tvpravo", true, Explore),
    HelpEntry::new('y', "\tgorě i vlěvo", true, Explore),
    HelpEntry::new('u', "\tgorě i vpravo", true, Explore),
    HelpEntry::new('b', "\tdolu i vlěvo", true, Explore),
    HelpEntry::new('n', "\tdolu i vpravo", true, Explore),
    HelpEntry::new('H', "\tběgati vlěvo", false, Explore),
    HelpEntry::new('J', "\tběgati dolu", false, Explore),
    HelpEntry::new('K', "\tběgati gorě", false, Explore),
    HelpEntry::new('L', "\tběgati vpravo", false, Explore),
    HelpEntry::new('Y', "\tběgati gorě i vlěvo", false, Explore),
    HelpEntry::new('U', "\tběgati gorě i vpravo", false, Explore),
    HelpEntry::new('B', "\tběgati dolu i vlěvo", false, Explore),
    HelpEntry::new('N', "\tběgati dolu i vpravo", false, Explore),
    HelpEntry::new(
        '\u{8}',
        "\tběgati vlěvo do ⟨n:prěškoda:gen⟩",
        false,
        Explore,
    ),
    HelpEntry::new('\u{a}', "\tběgati dolu do ⟨n:prěškoda:gen⟩", false, Explore),
    HelpEntry::new('\u{b}', "\tběgati gorě do ⟨n:prěškoda:gen⟩", false, Explore),
    HelpEntry::new(
        '\u{c}',
        "\tběgati vpravo do ⟨n:prěškoda:gen⟩",
        false,
        Explore,
    ),
    HelpEntry::new(
        '\u{19}',
        "\tběgati gorě i vlěvo do ⟨n:prěškoda:gen⟩",
        false,
        Explore,
    ),
    HelpEntry::new(
        '\u{15}',
        "\tběgati gorě i vpravo do ⟨n:prěškoda:gen⟩",
        false,
        Explore,
    ),
    HelpEntry::new(
        '\u{2}',
        "\tběgati dolu i vlěvo do ⟨n:prěškoda:gen⟩",
        false,
        Explore,
    ),
    HelpEntry::new(
        '\u{e}',
        "\tběgati dolu i vpravo do ⟨n:prěškoda:gen⟩",
        false,
        Explore,
    ),
    HelpEntry::new(
        '\0',
        "\t<SHIFT><dir>: běgati v ⟨toj:acc:f⟩ ⟨n:stråna:acc⟩",
        true,
        Explore,
    ),
    HelpEntry::new(
        '\0',
        "\t<CTRL><dir>: běgati do ⟨n:prěškoda:gen⟩",
        true,
        Explore,
    ),
    HelpEntry::action('x', "\tizslědovati", Explore, "izslědovati", 85, Contextual),
    HelpEntry::action(
        'f',
        "<dir>\tboriti sę do ⟨n:smŕť:gen⟩ ili skoro do ⟨n:smŕť:gen⟩",
        Combat,
        "boriti sę <dir>",
        100,
        Urgent,
    ),
    HelpEntry::action(
        't',
        "<dir>\tmetnųti něčto",
        Combat,
        "metnųti <dir>",
        45,
        Contextual,
    ),
    HelpEntry::action(
        'm',
        "<dir>\tidti i ⟨ničto:gen⟩ ne vzęti",
        Explore,
        "idti <dir> i ⟨ničto:gen⟩ ne vzęti",
        35,
        Contextual,
    ),
    HelpEntry::action(
        'z',
        "<dir>\tužiti žezlo",
        Combat,
        "užiti žezlo <dir>",
        40,
        Contextual,
    ),
    HelpEntry::action(
        '^',
        "<dir>\topoznati vid ⟨n:pasť:gen⟩",
        Explore,
        "opoznati pasť <dir>",
        30,
        Contextual,
    ),
    HelpEntry::action(
        's',
        "\tiskati pasť/⟨a:tajny:dvėri:acc:pl⟩ ⟨n:dvėri:acc:pl⟩",
        Explore,
        "iskati",
        20,
        Utility,
    ),
    HelpEntry::action('>', "\tidti dolu", Explore, "dolu", 90, Urgent),
    HelpEntry::action('<', "\tidti gorě", Explore, "gorě", 100, Urgent),
    HelpEntry::action('.', "\tčekati jedin hod", Explore, "čekati", 10, Utility),
    HelpEntry::action(',', "\tvzęti něčto", Explore, "vzęti", 95, Urgent),
    HelpEntry::action(
        'i',
        "\tpokazati ⟨n:torba:acc⟩",
        Items,
        "⟨n:torba:acc⟩",
        30,
        Fallback,
    ),
    HelpEntry::new('I', "\tpokazati jedin prědmet", true, Information),
    HelpEntry::action('q', "\tpiti napitȯk", Items, "piti", 60, Contextual),
    HelpEntry::action('r', "\tčitati svitȯk", Items, "čitati", 55, Contextual),
    HelpEntry::action('e', "\tjesti ⟨n:jeda:acc⟩", Items, "jesti", 50, Contextual),
    HelpEntry::action('w', "\tdŕžati orųžje", Equipment, "orųžje", 35, Contextual),
    HelpEntry::action(
        'W',
        "\tnositi ⟨n:brȯnja:acc⟩",
        Equipment,
        "⟨n:brȯnja:acc⟩",
        35,
        Contextual,
    ),
    HelpEntry::action(
        'T',
        "\tsjęti ⟨n:brȯnja:acc⟩",
        Equipment,
        "sjęti ⟨n:brȯnja:acc⟩",
        45,
        Contextual,
    ),
    HelpEntry::action(
        'P',
        "\tnaděti pŕstenj",
        Equipment,
        "pŕstenj",
        35,
        Contextual,
    ),
    HelpEntry::action(
        'R',
        "\tsjęti pŕstenj",
        Equipment,
        "sjęti pŕstenj",
        45,
        Contextual,
    ),
    HelpEntry::action('d', "\tostaviti prědmet", Items, "ostaviti", 25, Contextual),
    HelpEntry::action('c', "\tnazvati prědmet", Items, "nazvati", 20, Contextual),
    HelpEntry::new(
        'a',
        "\tpovtoriti ⟨a:poslědnji:komanda:acc⟩ ⟨n:komanda:acc⟩",
        true,
        System,
    ),
    HelpEntry::action(
        ')',
        "\tpokazati orųžje v ⟨n:rųka:loc⟩",
        Information,
        "orųžje",
        15,
        Fallback,
    ),
    HelpEntry::action(
        ']',
        "\tpokazati ⟨n:brȯnja:acc⟩",
        Information,
        "⟨n:brȯnja:acc⟩",
        14,
        Fallback,
    ),
    HelpEntry::action(
        '=',
        "\tpokazati ⟨n:pŕstenj:acc:pl⟩",
        Information,
        "⟨n:pŕstenj:acc:pl⟩",
        13,
        Fallback,
    ),
    HelpEntry::action(
        '@',
        "\tpokazati ⟨a:tvoj:stańje:acc⟩ ⟨n:stańje:acc⟩",
        Information,
        "⟨n:stańje:acc⟩",
        12,
        Fallback,
    ),
    HelpEntry::new('D', "\tpokazati, čto uže ⟨v2:znati⟩", true, Information),
    HelpEntry::new('o', "\tpokazati/měnjati ⟨n:opcija:acc:pl⟩", true, System),
    HelpEntry::new('\u{12}', "\tobnoviti ekran", true, System),
    HelpEntry::new(
        '\u{10}',
        "\tpovtoriti ⟨a:poslědnji:sȯobčeńje:acc⟩ ⟨n:sȯobčeńje:acc⟩",
        true,
        Information,
    ),
    HelpEntry::new(
        '\u{1b}',
        "\tanulovati ⟨n:komanda:acc⟩, ^[ jest knopka escape",
        true,
        System,
    ),
    HelpEntry::new('S', "\tshråniti ⟨n:igra:acc⟩", true, System),
    HelpEntry::new('Q', "\tizhod", true, System),
    HelpEntry::new('!', "\totvoriti shell", true, System),
    HelpEntry::action(
        'F',
        "<dir>\tboriti sę dokolě někto ne ⟨v3:umrěti⟩",
        Combat,
        "boriti sę do ⟨n:smŕť:gen⟩ <dir>",
        99,
        Urgent,
    ),
    HelpEntry::new(
        'v',
        "\tpokazati ⟨n:verzija:acc⟩, izdańje, čislo ⟨n:temnica:gen⟩",
        true,
        Information,
    ),
];
