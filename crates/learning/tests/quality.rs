//! How good the labels of new letters are. `docs/automatic-matching.md` has the numbers of
//! larger archives, and of a comparison.

use std::collections::BTreeMap;

use depaper_learning::{Example, Group, Label, Language, Learner, Tuning};
use depaper_test_documents::letters::{self, Archive, Letter, letters};

fn names(letter: &Letter) -> Vec<(Group, String)> {
    let mut names = vec![
        (Group::Correspondent, letter.correspondent.clone()),
        (Group::DocumentType, letter.kind.clone()),
    ];
    names.extend(letter.tags.iter().map(|tag| (Group::Tag, tag.clone())));
    names
}

/// Of 1,000: the right senders, the wrong senders, the right types, the tags that are found,
/// and the wrong ones among the tags that are given.
fn shares(language: letters::Language, name: &str) -> [usize; 5] {
    let archive = Archive {
        language,
        senders: 40,
        errors: 30,
        seed: 3,
    };
    let letters = letters(archive, 500);
    let (learned, asked) = letters.split_at(300);
    let mut numbers = BTreeMap::new();
    for name in learned.iter().flat_map(names) {
        let next = u32::try_from(numbers.len()).unwrap();
        numbers.entry(name).or_insert(next);
    }
    let mut labels: Vec<_> = numbers.iter().collect();
    labels.sort_by_key(|(_, number)| **number);
    let labels = labels.into_iter().map(|((group, _), number)| Label {
        group: *group,
        id: i64::from(*number),
    });
    let language = Language::named(name);
    let mut learner = Learner::new(language, labels.collect(), Tuning::default());
    for letter in learned {
        learner.read(&Example {
            text: letter.text.clone(),
            labels: names(letter).iter().map(|name| numbers[name]).collect(),
        });
    }
    let model = learner.ready().finish();

    let [
        mut right,
        mut wrong,
        mut types,
        mut found,
        mut given,
        mut expected,
    ] = [0; 6];
    for letter in asked {
        let findings = model.predict(&letter.text);
        let best = |group| {
            let mut single = findings.single.iter();
            let best = single.find(|found| found.label.group == group);
            Some(best.filter(|found| found.confidence >= 0.3)?.label.id)
        };
        let number = |name: &(Group, String)| numbers.get(name).map(|number| i64::from(*number));
        let names = names(letter);
        match (best(Group::Correspondent), number(&names[0])) {
            (found, expected) if found == expected => right += 1,
            (None, _) => {}
            _ => wrong += 1,
        }
        types += usize::from(best(Group::DocumentType) == number(&names[1]));
        let tags: Vec<_> = names[2..].iter().filter_map(number).collect();
        given += findings.tags.len();
        expected += tags.len();
        let is_right = |tag: &&Label| tags.contains(&tag.id);
        found += findings.tags.iter().filter(is_right).count();
    }
    [
        1000 * right / asked.len(),
        1000 * wrong / asked.len(),
        1000 * types / asked.len(),
        1000 * found / expected,
        1000 * (given - found) / given,
    ]
}

#[test]
fn most_letters_get_the_right_labels() {
    for (language, name) in [
        (letters::Language::German, "de"),
        (letters::Language::English, "en"),
        (letters::Language::French, "fr"),
    ] {
        let shares = shares(language, name);
        let [right, wrong, types, found, wrong_tags] = shares;
        println!("{language:?}: {shares:?}");
        assert!(right >= 900 && wrong <= 30, "{language:?}: {shares:?}");
        assert!(types >= 900, "{language:?}: {shares:?}");
        assert!(
            found >= 800 && wrong_tags <= 120,
            "{language:?}: {shares:?}"
        );
    }
}
