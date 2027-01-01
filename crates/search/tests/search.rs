//! Which documents a search finds, and in which order.

mod common;

use common::{TestIndex, entry, index};
use depaper_search::{Context, CustomText, Entry, Language, Named, Names, Search, Within};

fn sorted(mut ids: Vec<i64>) -> Vec<i64> {
    ids.sort_unstable();
    ids
}

fn archive() -> TestIndex {
    let mut index = index(Some(Language::English));
    // Days since 1970.
    let (march_2005, may_2026) = (12_857, 20_579);
    index.put([
        Entry {
            correspondent: Some(1),
            tags: vec![1, 2],
            storage_path: Some(1),
            original_name: Some("scan_0815.pdf".into()),
            checksum: "00ff17".into(),
            serial_number: Some(17),
            page_count: Some(3),
            created: march_2005,
            notes: vec![("Ask the zebra".into(), Some(1)), ("Done".into(), Some(2))],
            ..entry(
                1,
                "heating-invoice",
                "An invoice for heating with one secret",
            )
        },
        Entry {
            correspondent: Some(2),
            document_type: Some(1),
            created: may_2026,
            custom_fields: vec![
                (1, CustomText::Value("K-1312/B".into())),
                (2, CustomText::Label("policy gold".into())),
            ],
            barcodes: vec![("4006381333931".into(), "EAN13".into())],
            ..entry(2, "fox", "The quick brown foxes jump over the garden fence")
        },
        Entry {
            page_count: Some(12),
            created: may_2026,
            ..entry(3, "Straße", "A café in the garden. Annual report 6789")
        },
    ]);
    index
}

#[test]
fn queries_find_documents() {
    let index = archive();
    for (query, expected) in [
        ("fox", &[2][..]),
        ("FOXES", &[2]),
        ("garden", &[1, 2, 3]),
        ("garden cafe", &[3]),
        ("garden AND NOT cafe", &[1, 2]),
        ("cafe OR secret", &[1, 3]),
        ("title:fox", &[2]),
        ("title:garden", &[]),
        ("content:garden", &[2, 3]),
        ("correspondent:garden", &[1]),
        ("correspondent:\"garden club\"", &[1]),
        ("correspondent:\"club garden\"", &[]),
        ("correspondent:gar*", &[1]),
        ("correspondent:*", &[1, 2]),
        ("type:invoice", &[2]),
        ("invoice", &[1, 2]),
        ("tag:tax", &[1]),
        ("tag:\"tax 2025\"", &[1]),
        // The words are in two different tags.
        ("tag:\"2025 urgent\"", &[]),
        ("tag:letter", &[1]),
        ("path:private", &[1]),
        ("path:*", &[1]),
        ("original_filename:scan_0815.pdf", &[1]),
        ("checksum:00ff17", &[1]),
        ("checksum:00FF*", &[1]),
        ("asn:17", &[1]),
        ("asn:*", &[1]),
        ("page_count:[3 to 11]", &[1]),
        ("page_count:[3 to]", &[1, 3]),
        ("num_notes:2", &[1]),
        ("notes:zebra", &[1]),
        ("zebra", &[]),
        ("notes.user:alice", &[1]),
        ("custom_fields:1312", &[2]),
        ("custom_fields.value:\"policy gold\"", &[2]),
        ("custom_fields.value:(gold 1312)", &[2]),
        ("custom_fields:1312 NOT custom_fields:gold", &[]),
        ("custom_fields.name:contract", &[2]),
        ("barcodes:4006381333931", &[2]),
        ("barcodes.format:ean13", &[2]),
        ("created:2005", &[1]),
        ("created:[2005 to 2026]", &[1, 2, 3]),
        ("created:2005-03 invoice", &[1]),
        ("\"annual report\"", &[3]),
        ("\"report annual\"", &[]),
        ("\"brown jump\"", &[]),
        ("\"brown jump\"~2", &[2]),
        ("*ox*", &[2]),
        // Each part of a pattern can be a base form.
        ("invoices*", &[1, 2]),
        ("correspondent:gardens*", &[1]),
        ("jumping*", &[2]),
        ("*ences", &[2]),
        ("fo?es", &[2]),
        // `ed` alone is no form of another word.
        ("jum?ed", &[]),
        ("fence?", &[]),
        ("-title:fox", &[2]),
        ("cafe -content:garden", &[3]),
        ("*:*", &[1, 2, 3]),
        ("strasse", &[3]),
        ("", &[]),
    ] {
        assert_eq!(sorted(index.query(query)), expected, "{query}");
    }
}

/// An old installation has only the first of these for a letter. The rest are
/// documents that contain it inside of a longer word.
#[test]
fn one_asian_letter_finds_documents() {
    let mut index = index(Some(Language::English));
    index.put([
        entry(1, "", "会議は2024年に開催"),
        entry(2, "", "第3回総会"),
        entry(3, "", "第3期の報告と前回"),
        entry(4, "", "大会第3回"),
        entry(5, "", "第 3 回"),
        entry(6, "", "所得税"),
        Entry {
            tags: vec![1],
            ..entry(7, "", "3")
        },
    ]);
    index.names = Names::default();
    index
        .names
        .add(Named::Tag, [(1, "税金".into()), (2, "第2回".into())]);
    for (query, expected) in [
        ("会議は2024年", &[1][..]),
        ("年", &[1]),
        ("年 OR 税", &[1, 6, 7]),
        ("会", &[1, 2, 4]),
        ("tag:税", &[7]),
        ("tag:金", &[7]),
        ("tag:\"第2回\"", &[]),
        ("第3回", &[2, 3, 4, 5]),
        ("\"第3回\"", &[2, 4, 5]),
        ("\"第3\"", &[2, 3, 4, 5]),
        ("\"3回\"", &[2, 4, 5]),
        ("\"回\"", &[2, 3, 4, 5]),
        ("\"会第3回\"", &[4]),
        ("NOT 回", &[1, 6, 7]),
        ("年 fox", &[]),
    ] {
        assert_eq!(sorted(index.query(query)), expected, "{query}");
    }
}

#[test]
fn parts_of_words_find_documents() {
    let index = archive();
    for (text, expected) in [
        ("voice", &[1][..]),
        ("secret inv", &[1]),
        ("NOT invoice", &[]),
        ("cafe", &[3]),
        ("STRASSE", &[3]),
        ("arden", &[2, 3]),
        ("fox*", &[]),
        ("fox fence", &[2]),
        ("report 67", &[3]),
        ("report 78", &[]),
        ("78", &[3]),
        // Only the title and the text count.
        ("club", &[]),
        (" ", &[]),
    ] {
        assert_eq!(sorted(index.text(text)), expected, "{text}");
    }
    assert!(index.simple("secret", Within::Title).is_empty());
    assert_eq!(index.simple("heating", Within::Title), [1]);
}

#[test]
fn a_match_in_the_title_is_worth_more() {
    let mut index = index(Some(Language::English));
    index.put([
        entry(1, "A letter", "about the pelican and other birds"),
        entry(2, "Pelican", "about the letter and other birds"),
        entry(3, "Birds", "and more birds"),
    ]);
    assert_eq!(index.query("pelican"), [2, 1]);
    assert_eq!(index.text("pelican"), [2, 1]);
    assert_eq!(index.query("pelican^0.1 OR title:birds"), [3, 2, 1]);
}

#[test]
fn a_query_narrows_the_simple_search() {
    let index = archive();
    let text = Search::of_words("garden", Within::TitleAndContent);
    let alone = index.hits(&text);
    let both = index.hits(&text.among(index.read("fox^100").unwrap()));
    assert_eq!(both.len(), 1);
    assert_eq!(both[0], *alone.iter().find(|hit| hit.id == 2).unwrap());
}

/// The numbers behind a score come from the documents that the user can see.
#[test]
fn hidden_documents_change_nothing() {
    let visible = || (1..=40).map(|id| entry(id, "Letter", &format!("word{} garden", id % 7)));
    let mut alone = index(Some(Language::English));
    alone.put(visible());
    let mut with_others = index(Some(Language::English));
    with_others.put(visible());
    with_others.put((41..=90).map(|id| Entry {
        correspondent: Some(1),
        ..entry(id, "Garden", "word1 word1 word2 and a hidden secret")
    }));
    let seen: Vec<_> = (1..=40).collect();
    for query in [
        "garden",
        "word1",
        "word1 OR word2",
        "word*",
        "\"word1 garden\"",
        "secret",
        "*:*",
        "garden correspondent:garden",
    ] {
        let search = alone.read(query).unwrap();
        let expected = alone.among(&search, &seen);
        let found = with_others.among(&search, &seen);
        assert_eq!(found, expected, "{query}");
    }
    let search = Search::of_words("ord1 gard", Within::TitleAndContent);
    let expected = alone.among(&search, &seen);
    let found = with_others.among(&search, &seen);
    assert_eq!((found.len(), &found), (6, &expected));
}

/// A saved view with `created:today` shows other documents on the next day.
#[test]
fn the_day_of_the_question_counts() {
    let mut index = index(None);
    let day = |number: i64, id| Entry {
        // 2026-05-06
        created: 20579 + number,
        ..entry(id, "Letter", "")
    };
    index.put([day(-1, 1), day(0, 2), day(1, 3)]);
    for (now, query, expected) in [
        (
            "2026-05-06T00:00:00+02:00[Europe/Berlin]",
            "created:today",
            &[2][..],
        ),
        (
            "2026-05-06T23:59:59+02:00[Europe/Berlin]",
            "created:today",
            &[2],
        ),
        (
            "2026-05-07T00:00:00+02:00[Europe/Berlin]",
            "created:today",
            &[3],
        ),
        (
            "2026-05-07T00:00:00+02:00[Europe/Berlin]",
            "created:yesterday",
            &[2],
        ),
        (
            "2026-05-07T00:00:00+02:00[Europe/Berlin]",
            "created:[-1 day to now]",
            &[2, 3],
        ),
        // The same moment as in Berlin, but another day.
        (
            "2026-05-06T18:00:00-04:00[America/New_York]",
            "created:today",
            &[2],
        ),
    ] {
        let context = Context {
            language: None,
            now: now.parse().unwrap(),
            sees_notes: true,
            sees_custom_fields: true,
            is_tolerant: false,
        };
        let search = Search::of_query(query, &context).unwrap();
        let hits = index.hits(&search);
        assert_eq!(
            sorted(hits.iter().map(|hit| hit.id).collect()),
            expected,
            "{now} {query}"
        );
    }
}

#[test]
fn an_unknown_name_finds_nothing() {
    let mut index = archive();
    index.names = Names::default();
    index
        .names
        .add(Named::Correspondent, [(2, "Water Works".into())]);
    for (query, expected) in [
        ("correspondent:garden", 0),
        ("correspondent:*", 1),
        ("tag:*", 0),
        ("garden", 2),
        ("NOT correspondent:garden", 3),
    ] {
        assert_eq!(index.query(query).len(), expected, "{query}");
    }
}

#[test]
fn a_new_name_counts_at_once() {
    let mut index = archive();
    index.names = Names::default();
    index
        .names
        .add(Named::Tag, [(1, "Rebate".into()), (2, "x".into())]);
    assert_eq!(index.query("tag:rebate"), [1]);
    assert!(index.query("tag:tax").is_empty());
}
