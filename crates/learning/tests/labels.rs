//! Which labels a model gives, with a few short texts.

use depaper_learning::{Example, Group, Label, Language, Learner, Model, Trainer, Tuning};

const fn sender(id: i64) -> Label {
    let group = Group::Correspondent;
    Label { group, id }
}

const fn tag(id: i64) -> Label {
    let group = Group::Tag;
    Label { group, id }
}

fn example(text: &str, labels: &[u32]) -> Example {
    let (text, labels) = (text.into(), labels.into());
    Example { text, labels }
}

fn learn(labels: &[Label], examples: &[Example]) -> Model {
    let language = Language::named("en");
    let mut learner = Learner::new(language, labels.to_vec(), Tuning::default());
    for example in examples {
        learner.read(example);
    }
    learner.ready().finish()
}

/// The most probable sender, if the model is certain enough.
fn sender_of(model: &Model, text: &str) -> Option<i64> {
    let findings = model.predict(text);
    let first = findings.single.first()?;
    (first.confidence >= 0.3).then_some(first.label.id)
}

// The two have no word in common, also no small one.
const POWER: [&str; 4] = [
    "Electricity bill: meter counted 512 kilowatt hours, monthly payment changes",
    "Electricity meter was read, 498 kilowatt hours, monthly payment as before",
    "New price of a kilowatt hour of electricity, read your meter again",
    "Electricity: monthly payment of your meter is due",
];
const OPERA: [&str; 4] = [
    "Two tickets for the opera, row seven, the curtain rises at eight",
    "Opera season: tickets for the premiere, row three",
    "Curtain rises later, opera tickets stay valid",
    "Tickets for the opera ball, row nine",
];

#[test]
fn a_document_without_a_label_is_an_example_too() {
    // The smallest archive that can teach anything.
    let examples = [example(POWER[0], &[0]), example(OPERA[0], &[])];
    let model = learn(&[sender(7)], &examples);
    assert_eq!(sender_of(&model, POWER[0]), Some(7));
    assert_eq!(sender_of(&model, OPERA[0]), None);
    // Nothing is known about these words.
    assert_eq!(model.predict("zebra quilt"), Default::default());
    assert_eq!(model.predict(""), Default::default());
}

#[test]
fn a_label_without_documents_is_never_given() {
    let labels = [sender(1), tag(2), tag(3)];
    let mut examples = Vec::new();
    for (power, opera) in POWER.iter().zip(OPERA) {
        examples.push(example(power, &[0, 1]));
        examples.push(example(opera, &[]));
    }
    let model = learn(&labels, &examples);
    assert_eq!(model.len(), 2);
    for text in POWER {
        assert_eq!(model.predict(text).tags, [tag(2)], "{text}");
    }
    for text in OPERA {
        assert_eq!(model.predict(text).tags, [], "{text}");
    }
}

/// A power company with a tag, and an opera with another one.
fn two_senders() -> Model {
    let mut examples = Vec::new();
    for (power, opera) in POWER.iter().zip(OPERA) {
        examples.push(example(power, &[0, 2]));
        examples.push(example(opera, &[1, 3]));
    }
    examples.push(example("A recipe for soup with leek and potatoes", &[]));
    learn(&[sender(1), sender(2), tag(1), tag(2)], &examples)
}

#[test]
fn each_text_gets_its_own_labels() {
    let model = two_senders();
    for (power, opera) in POWER.into_iter().zip(OPERA) {
        for (text, id) in [(power, 1), (opera, 2)] {
            assert_eq!(sender_of(&model, text), Some(id), "{text}");
            assert_eq!(model.predict(text).tags, [tag(id)], "{text}");
        }
    }
}

#[test]
fn something_else_leaves_no_second_best_label() {
    // The water company writes nearly the same, and its label is not one of those to learn.
    let water = POWER.map(|text| text.replace("lectricity", "xcellent water"));
    let mut examples = Vec::new();
    for (power, water) in POWER.iter().zip(&water) {
        examples.push(example(power, &[0]));
        examples.push(example(water, &[]));
    }
    let model = learn(&[sender(1)], &examples);
    for (power, water) in POWER.iter().zip(&water) {
        assert_eq!(sender_of(&model, power), Some(1), "{power}");
        assert_eq!(sender_of(&model, water), None, "{water}");
    }
}

#[test]
fn a_model_survives_as_bytes_and_nothing_else_does() {
    let model = two_senders();
    let bytes = model.write();
    assert_eq!(
        bytes,
        two_senders().write(),
        "the same texts give the same model"
    );
    assert_eq!(Model::read(&bytes).as_ref(), Some(&model));
    for length in 0..bytes.len() {
        assert_eq!(Model::read(&bytes[..length]), None, "{length}");
    }
    let longer = [&bytes[..], &[0]].concat();
    assert_eq!(Model::read(&longer), None);
    // The signature of the server finds a wrong byte. But no byte may stop the program.
    for place in 0..bytes.len() {
        let mut wrong = bytes.clone();
        wrong[place] ^= 0x81;
        if let Some(model) = Model::read(&wrong) {
            let _ = model.predict(POWER[0]);
        }
    }
}

#[test]
fn a_process_learns_the_same() {
    let own = env!("CARGO_BIN_EXE_depaper-learning").as_ref();
    let labels = vec![sender(1), sender(2), tag(1), tag(2)];
    let examples: Vec<_> = (0..200_u32)
        .map(|number| {
            let (kind, of_kind) = (number % 2, (number / 2 % 4) as usize);
            let text = [POWER, OPERA][kind as usize][of_kind];
            example(&format!("{text} {number}"), &[kind, kind + 2])
        })
        .collect();
    let language = Language::named("en");
    let start = |memory| Trainer::start(own, memory, language, labels.clone());
    let mut trainer = start(256 << 20).unwrap();
    for examples in examples.chunks(30) {
        trainer.read(examples.to_vec()).unwrap();
    }
    while trainer.go_on().unwrap().is_some() {}
    let expected = learn(&labels, &examples).write();
    assert!(trainer.finish().unwrap() == expected);

    // Without enough memory, there is an error and no model.
    #[cfg(target_os = "linux")]
    {
        let train = || -> depaper_child::Result<Vec<u8>> {
            let mut trainer = start(1 << 20)?;
            trainer.read(examples.clone())?;
            while trainer.go_on()?.is_some() {}
            trainer.finish()
        };
        let error = train().unwrap_err().to_string();
        assert!(
            error.contains("the training of the automatic matching"),
            "{error}"
        );
        assert!(error.contains("memory"), "{error}");
    }
}
