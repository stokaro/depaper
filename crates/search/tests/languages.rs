//! What a search finds in texts of different languages. `docs/search.md` has the
//! differences from paperless-ngx.

mod common;

use common::{entry, index};
use depaper_search::Language;

/// A text, words that find it in a query and in the simple search, words that
/// only the simple search finds, and words that do not find it.
type Case = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
);

#[test]
fn texts_in_many_languages_are_found() {
    let cases: &[Case] = &[
        (
            "Die Krankenversicherung der Gesellschaft schickt Rechnungen.",
            &["krankenversicherung", "Rechnungen", "GESELLSCHAFT"],
            // The parts of a compound word.
            &["versicherung", "kranken", "Rechnung"],
            &["krankenhaus"],
        ),
        (
            "Die Straße nach Köln ist größer. Überweisung für Müller.",
            &[
                "strasse",
                "STRASSE",
                "Straße",
                "koln",
                "Köln",
                "grosser",
                "muller",
                "uberweisung",
            ],
            &["weisung"],
            // Another spelling of the umlaut is another word.
            &["Koeln", "Mueller"],
        ),
        (
            "Une facture payée à l'hôtel. Les œuvres du garçon, l'été dernier.",
            &[
                "payee", "hôtel", "hotel", "l'hotel", "oeuvres", "œuvres", "garcon", "ete",
            ],
            &[],
            &["payer"],
        ),
        (
            "Договор аренды. Счёт за электричество и ещё одна страница.",
            &["договор", "ДОГОВОР", "счёт", "счет", "еще", "аренды"],
            &["электрич"],
            &["договора"],
        ),
        (
            "Рахунок за їжу та його підпис.",
            &["їжу", "рахунок", "підпис"],
            &[],
            &["іжу"],
        ),
        (
            "Ο λογαριασμός του ρεύματος και η Οδός Ερμού.",
            &["λογαριασμος", "λογαριασμός", "ΛΟΓΑΡΙΑΣΜΟΣ", "οδος", "ερμου"],
            &["ρευμα"],
            &[],
        ),
        (
            "Faktura za elektřinu, příliš žluťoučký kůň.",
            &["elektrinu", "elektřinu", "prilis", "zlutoucky", "KŮŇ"],
            &["faktur"],
            &["elektrina"],
        ),
        (
            "Łódź, umowa o pracę, płatność.",
            &["lodz", "ŁÓDŹ", "platnosc"],
            &[],
            &[],
        ),
        (
            "İstanbul faturası, IŞIK ve ışık, ığdır.",
            &[
                "istanbul",
                "İstanbul",
                "ISTANBUL",
                "isik",
                "ışık",
                "igdir",
                "faturası",
            ],
            &["fatura"],
            &[],
        ),
        (
            "فاتورة الكهرباء والعقد الجديد مُحَمَّد",
            &["فاتورة", "الكهرباء", "محمد", "مُحَمَّد"],
            &["كهرباء", "عقد"],
            &[],
        ),
        ("חשבונית מס עבור שָׁלוֹם", &["חשבונית", "שלום"], &[], &[]),
        (
            "我们收到了北京大学的发票和合同。",
            &["发票", "北京", "北京大学", "京大", "我们收到", "票"],
            &[],
            // Another set of characters.
            &["發票", "大北"],
        ),
        (
            "東京都の請求書です。カタカナとひらがな。",
            &[
                "東京",
                "京都",
                "請求書",
                "カタカナ",
                "カタ",
                "ひらがな",
                "都",
            ],
            &[],
            &["ヒラガナ", "都東"],
        ),
        (
            "전기 요금 청구서 및 계약서",
            &["요금", "청구서", "청구", "계약", "전"],
            &[],
            &["금요"],
        ),
        ("ใบแจ้งหนี้ค่าไฟฟ้า", &["ใบแจ้งหนี้", "ไฟฟ้า"], &[], &["ฟ้าไฟ"]),
        (
            "Invoice 請求書 Nr. 2025-117 für Müller GmbH",
            &["請求", "invoice 請求書", "2025-117", "117", "muller"],
            &["voice"],
            &["118"],
        ),
        (
            "Total 1.234,56 EUR and 1,234.56 USD, 12 345,67 PLN, 0.5% of 99",
            &["1.234,56", "1,234.56", "12 345,67", "0.5%", "234", "99"],
            &["34,5"],
            // The separators belong to the number.
            &["1234,56", "1234.56"],
        ),
        (
            "IBAN DE89 3704 0044 0532 0130 00 and FR7630006000011234567890189",
            &[
                "DE89 3704 0044",
                "de89",
                "3704",
                "0044 0532",
                "FR7630006000011234567890189",
            ],
            &["30006000011234567"],
            &["DE893704"],
        ),
        (
            "Paid on 31.12.2025, 2025-11-30, 10/29/2025 and 28 December 2025",
            &[
                "31.12.2025",
                "2025-11-30",
                "10/29/2025",
                "28 December",
                "12.2025",
            ],
            &["1.12.20"],
            &["2024-12-31"],
        ),
        (
            "Order A-1312/B, ref_no:77, mail john.doe@example.com",
            &[
                "A-1312/B",
                "a-1312",
                "1312/b",
                "ref_no",
                "john.doe@example.com",
                "doe",
            ],
            &["312/b", "@exam"],
            &["A1312"],
        ),
        (
            "John's don't O'Brien rock-n-roll e-mail",
            &["john's", "john", "o'brien", "brien", "rock-n-roll", "mail"],
            &["'b"],
            &["obrien", "email"],
        ),
        (
            "ﬁnance oﬃce ½ Ⅳ ｆｕｌｌｗｉｄｔｈ",
            &["finance", "office", "fullwidth", "iv"],
            &["ffice"],
            &[],
        ),
        (
            "en\u{ad}cyclo\u{200b}pedia",
            &["encyclopedia"],
            &["cyclop"],
            &[],
        ),
        // The parts of a letter one by one, as some programs write them.
        ("Mu\u{308}ller zahlt", &["müller", "muller"], &[], &[]),
    ];
    let mut index = index(None);
    index.put((1..).zip(cases).map(|(id, (text, ..))| entry(id, "", text)));
    let mut problems = Vec::new();
    for (id, (text, both, only_simple, nothing)) in (1..).zip(cases) {
        let words = |words: &'static [&str], in_query, in_simple| {
            let words = words.iter();
            words.map(move |word| (*word, in_query, in_simple))
        };
        let all = words(both, true, true)
            .chain(words(only_simple, false, true))
            .chain(words(nothing, false, false));
        for (word, in_query, in_simple) in all {
            if index.query(word).contains(&id) != in_query {
                problems.push(format!("the query {word} in {text}"));
            }
            if index.text(word).contains(&id) != in_simple {
                problems.push(format!("the simple search {word} in {text}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Other forms of a word, for each language of the setting.
#[test]
fn a_query_knows_the_forms_of_words() {
    let mut missing = Vec::new();
    for (language, text, others) in [
        // The stand-alone hamza at the end of a word gets a carrier before an
        // ending.
        (
            Language::Arabic,
            "افتداء أبنائهم",
            &["افتدائك", "أبناء", "ابناء"][..],
        ),
        (Language::Danish, "fakturaer", &["faktura"]),
        (Language::Dutch, "rekeningen", &["rekening"]),
        (
            Language::English,
            "The organizations paid invoices",
            &["organization", "invoice"],
        ),
        (Language::Finnish, "talossa", &["talo"]),
        (Language::French, "factures payées", &["facture", "payee"]),
        (
            Language::German,
            "Rechnungen der Häuser",
            &["Rechnung", "Hauser", "haus"],
        ),
        (Language::Greek, "λογαριασμοί", &["λογαριασμός"]),
        (Language::Hungarian, "számlák", &["számla"]),
        (Language::Italian, "fatture", &["fattura"]),
        (Language::Norwegian, "regninger", &["regning"]),
        (Language::Portuguese, "faturas", &["fatura"]),
        (Language::Romanian, "facturile", &["facturi"]),
        (
            Language::Russian,
            "Договоры и счета",
            &["договор", "договора", "счет"],
        ),
        (Language::Spanish, "facturas", &["factura"]),
        (Language::Swedish, "fakturor", &["faktura"]),
        (Language::Turkish, "kitaplar", &["kitap"]),
    ] {
        let mut index = index(Some(language));
        index.put([entry(1, "", text)]);
        let not_found = others.iter().filter(|word| index.query(word) != [1]);
        missing.extend(not_found.map(|word| (language, *word)));
    }
    assert!(missing.is_empty(), "{missing:?}");
}
