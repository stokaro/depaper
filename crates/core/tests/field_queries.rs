//! Queries for the values of custom fields, and the order by such a value.

mod common;

use std::collections::BTreeMap;

use common::{NewDocument, Test, TestDatabase, everything, holders, input, owned_by};
use depaper_core::{
    Actor, CustomField, CustomFieldInput, DataType, Date, Document, DocumentInput, Error,
    FieldQuery, Grants, Month, Order, QueryProblem, SharingInput,
};
use depaper_texts::Text;
use serde_json::{Value, json};

/// A Saturday, for the dates that are relative.
fn today() -> Date {
    Date::from_calendar_date(2026, Month::December, 26).unwrap()
}

/// Seven documents, `d1` to `d7`, and a field of each type.
struct Archive {
    test: Test,
    fields: BTreeMap<&'static str, i64>,
    documents: Vec<i64>,
}

const TYPES: [(&str, DataType); 10] = [
    ("Text", DataType::String),
    ("Long", DataType::LongText),
    ("Web", DataType::Url),
    ("Day", DataType::Date),
    ("Done", DataType::Boolean),
    ("Number", DataType::Integer),
    ("Weight", DataType::Float),
    ("Amount", DataType::Monetary),
    ("Links", DataType::DocumentLink),
    ("Choice", DataType::Select),
];

impl Archive {
    async fn new(database: TestDatabase) -> Self {
        let test = Test::new(database).await;
        let mut fields = BTreeMap::new();
        for (name, data_type) in TYPES {
            let options = ["id of Alpha", "Zulu", "Alpha", "mike"]
                .map(|label| json!({ "id": format!("id of {label}"), "label": label }));
            let extra_data = match data_type {
                DataType::Select => json!({ "select_options": options }),
                _ => Value::Null,
            };
            let field = CustomFieldInput {
                name: Some(name.into()),
                data_type: Some(data_type),
                extra_data: Some(extra_data),
                ..Default::default()
            };
            let field = test
                .archive
                .create(&test.system, field, SharingInput::default());
            let field: CustomField = field.await.unwrap().shown().unwrap().object;
            fields.insert(name, field.id);
        }
        let mut documents = Vec::new();
        for number in 1..=7 {
            let document = NewDocument::titled(&format!("d{number}"));
            documents.push(document.insert(&test.database).await);
        }
        let archive = Self {
            test,
            fields,
            documents,
        };
        let links = [archive.id("d2"), archive.id("d3")];
        for (document, values) in [
            (
                "d1",
                json!({
                    "Text": "Hello World", "Long": "First long text", "Web": "https://example.test/a",
                    "Day": "2024-03-05", "Done": true, "Number": 5, "Weight": 1.5,
                    "Amount": "EUR11.10", "Choice": "id of Zulu", "Links": links,
                }),
            ),
            (
                "d2",
                json!({
                    "Text": "", "Long": "another", "Web": "https://example.test/B",
                    "Day": "2023-12-31", "Done": false, "Number": 10, "Weight": -2.25,
                    "Amount": "USD100.00", "Choice": "id of Alpha",
                }),
            ),
            (
                "d3",
                json!({
                    "Text": "hello world", "Long": null, "Web": null, "Day": null, "Done": null,
                    "Number": null, "Weight": null, "Amount": "9.99", "Choice": null,
                }),
            ),
            (
                "d5",
                json!({
                    "Text": null, "Long": "", "Day": "2026-12-26", "Number": -3, "Weight": 1000,
                    "Amount": "GBP-5.00", "Choice": "id of mike",
                }),
            ),
            (
                "d6",
                json!({
                    "Text": "100% _x\\y ÄRGER", "Day": "2027-01-01", "Number": 0, "Amount": null,
                    "Links": null,
                }),
            ),
        ] {
            archive.set(document, &values).await;
        }
        archive
    }

    fn id(&self, document: &str) -> i64 {
        let number: usize = document[1..].parse().unwrap();
        self.documents[number - 1]
    }

    /// Adds values. The ones that the document has already stay.
    async fn set(&self, document: &str, values: &Value) {
        let system = &self.test.system;
        let opened = self
            .test
            .archive
            .open::<Document>(system, self.id(document));
        let opened = opened.await.unwrap();
        let old = opened.current().object.custom_fields.iter();
        let mut list: Vec<_> = old
            .map(|field| (field.field_id, field.value.as_ref().unwrap().json()))
            .collect();
        for (name, value) in values.as_object().unwrap() {
            list.push((self.fields[&**name], value.clone()));
        }
        let input = DocumentInput {
            custom_fields: Some(list),
            ..Default::default()
        };
        let sharing = SharingInput::default();
        let changed = opened.change(&input, &sharing, Default::default());
        changed.await.unwrap();
    }

    async fn list(
        &self,
        reader: &Actor,
        query: Option<&Value>,
        order: Vec<Order<Document>>,
    ) -> Result<String, Error> {
        let mut selection = everything::<Document>();
        if let Some(query) = query {
            let query = FieldQuery::read(&query.to_string())?;
            let filter = Document::with_field_values(query, today());
            selection.filters.push(filter);
        }
        selection.order = order;
        let list = self.test.archive.list(reader, selection).await?;
        assert_eq!(list.count, list.objects.len() as u64);
        let titles = list.objects.into_iter().map(|found| found.object.title);
        Ok(titles.collect::<Vec<_>>().join(" "))
    }

    /// The titles of the found documents.
    async fn found(&self, query: &Value) -> Result<String, Error> {
        let order = vec![Document::BY_ID];
        let found = self.list(&self.test.system, Some(query), order).await;
        // A workflow asks about one document, with its values in the memory.
        assert_eq!(
            format!("{:?}", self.fitting(query).await),
            format!("{found:?}"),
            "{query}"
        );
        found
    }

    async fn fitting(&self, query: &Value) -> Result<String, Error> {
        let system = &self.test.system;
        let mut titles = Vec::new();
        for id in &self.documents {
            let opened = self.test.archive.open::<Document>(system, *id).await?;
            let document = &opened.current().object;
            let values = document.custom_fields.iter();
            let values: Vec<_> = values
                .map(|field| (field.field_id, field.value.clone()))
                .collect();
            let query = FieldQuery::read(&query.to_string())?;
            let mut connection = self.test.database.connection().await?;
            if query
                .fits(system, &mut connection, today(), &values)
                .await?
            {
                titles.push(document.title.clone());
            }
        }
        Ok(titles.join(" "))
    }

    async fn check(&self, cases: &[(Value, &str)]) {
        for (query, expected) in cases {
            assert_eq!(self.found(query).await.unwrap(), *expected, "{query}");
        }
    }

    /// The place of the problem, as in the answer of the API.
    async fn place(&self, query: &Value) -> (Vec<usize>, Text) {
        match self.found(query).await {
            Err(Error::WrongQuery(problem)) => (problem.path, problem.message),
            other => panic!("{query}: {other:?}"),
        }
    }
}

/// Numbers that look random, and are the same in each run.
struct Dice(u64);

impl Dice {
    fn throw(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % sides
    }

    fn pick<T: Clone>(&mut self, list: &[T]) -> T {
        list[self.throw(list.len())].clone()
    }

    /// Mostly an operator and a value for this type.
    fn condition(&mut self, documents: &[i64]) -> Value {
        const TEXT: &[&str] = &["exact", "in", "icontains", "istartswith", "iendswith"];
        const NUMBER: &[&str] = &["exact", "in", "gt", "gte", "lt", "lte", "range"];
        const DAY: &[&str] = &["exact", "gt", "lte", "range", "year__exact", "week_day__in"];
        let link = |place: usize| documents[place % documents.len()];
        let (field, _) = self.pick(&TYPES);
        let (operators, values) = match self.pick(&TYPES[..]) {
            // Any type can get what belongs to another one.
            ("Choice", _) => (TEXT, vec![json!(5), json!(true), json!("x"), Value::Null]),
            _ => match field {
                "Day" => (
                    DAY,
                    vec![
                        json!("2024-03-05"),
                        json!("-1 year"),
                        json!(2026),
                        json!("today"),
                    ],
                ),
                "Done" => (
                    &["exact", "in"][..],
                    vec![json!(true), json!("no"), json!(1)],
                ),
                "Number" | "Weight" => {
                    (NUMBER, vec![json!(5), json!(-2.25), json!("10"), json!(0)])
                }
                "Amount" => (
                    NUMBER,
                    vec![json!("EUR11.10"), json!(9.99), json!("USD100"), json!(-5)],
                ),
                "Choice" => (
                    &["exact", "in"][..],
                    vec![json!("Zulu"), json!("id of mike"), json!("x")],
                ),
                "Links" => {
                    let [one, two] = [self.throw(7), self.throw(7)].map(link);
                    (
                        &["contains", "exact"][..],
                        vec![json!([one]), json!([one, two]), json!([])],
                    )
                }
                _ => (
                    TEXT,
                    vec![
                        json!("Hello World"),
                        json!("HELLO"),
                        json!("ärger"),
                        json!(""),
                        json!("t"),
                    ],
                ),
            },
        };
        let operator = match self.throw(6) {
            0 => "exists",
            1 => "isnull",
            _ => self.pick(operators),
        };
        let value = match operator {
            "exists" | "isnull" => json!(self.throw(2) == 0),
            "in" | "range" | "week_day__in" => json!([self.pick(&values), self.pick(&values)]),
            _ => self.pick(&values),
        };
        json!([field, operator, value])
    }

    fn query(&mut self, levels: usize, documents: &[i64]) -> Value {
        match self.throw(if levels == 0 { 3 } else { 6 }) {
            0..=2 => self.condition(documents),
            3 => json!(["NOT", self.query(levels - 1, documents)]),
            word => {
                let word = ["AND", "OR"][word - 4];
                let queries = [(); 2].map(|()| self.query(levels - 1, documents));
                json!([word, queries])
            }
        }
    }
}

fn depth(levels: usize) -> Value {
    (1..levels).fold(json!(["Number", "gt", 4]), |query, _| json!(["NOT", query]))
}

on_every_system! {
    async fn a_condition_finds_the_values_of_its_type(database: TestDatabase) {
        let archive = Archive::new(database).await;
        let number = archive.fields["Number"];
        let [d1, d2, d3] = ["d1", "d2", "d3"].map(|name| archive.id(name));
        archive.check(&[
            (json!(["Text", "exact", "hello world"]), "d3"),
            (json!(["Text", "exact", " Hello World "]), "d1"),
            (json!(["Text", "exact", ""]), "d2"),
            (json!(["Text", "exact", "a\0b"]), ""),
            (json!(["Text", "icontains", "WORLD"]), "d1 d3"),
            (json!(["Text", "icontains", "ärger"]), "d6"),
            (json!(["Text", "icontains", "%"]), "d6"),
            (json!(["Text", "icontains", "_"]), "d6"),
            (json!(["Text", "icontains", "\\"]), "d6"),
            (json!(["Text", "icontains", ""]), "d1 d2 d3 d6"),
            (json!(["Text", "istartswith", "HELLO"]), "d1 d3"),
            (json!(["Text", "iendswith", "ärger"]), "d6"),
            (json!(["Text", "in", ["Hello World", "", "x"]]), "d1 d2"),
            (json!(["Text", "exists", true]), "d1 d2 d3 d5 d6"),
            (json!(["Text", "exists", false]), "d4 d7"),
            (json!(["Text", "isnull", true]), "d5"),
            (json!(["Text", "isnull", "false"]), "d1 d2 d3 d6"),
            (json!(["Long", "exact", "another"]), "d2"),
            (json!(["Web", "icontains", "HTTPS://EXAMPLE.test/b"]), "d2"),

            (json!(["Number", "exact", "5"]), "d1"),
            (json!(["Number", "exact", 5.0]), "d1"),
            (json!(["Number", "exact", 1e15]), ""),
            (json!(["Number", "in", [5, "10"]]), "d1 d2"),
            (json!([number, "gt", 4]), "d1 d2"),
            (json!(["Number", "gte", 5]), "d1 d2"),
            (json!(["Number", "lt", 0]), "d5"),
            (json!(["Number", "lte", 0]), "d5 d6"),
            (json!(["Number", "range", [5, 10]]), "d1 d2"),
            (json!(["Number", "range", [10, 5]]), ""),
            (json!(["Weight", "exact", "1e3"]), "d5"),
            (json!(["Weight", "lt", 0.5]), "d2"),

            (json!(["Amount", "gt", 10]), "d1 d2"),
            (json!(["Amount", "gt", "USD50.00"]), "d2"),
            (json!(["Amount", "gt", "11.105"]), "d2"),
            (json!(["Amount", "exact", "usd 11.1"]), "d1"),
            (json!(["Amount", "exact", "9.99"]), "d3"),
            (json!(["Amount", "in", ["EUR11.10", -5]]), "d1 d5"),
            (json!(["Amount", "range", ["USD9", "EUR12"]]), "d1 d3"),
            (json!(["Amount", "istartswith", "eur1"]), "d1"),
            (json!(["Amount", "iendswith", "00"]), "d2 d5"),
            (json!(["Amount", "isnull", true]), "d6"),

            (json!(["Done", "exact", true]), "d1"),
            (json!(["Done", "exact", 0]), "d2"),
            (json!(["Done", "in", [true, "no"]]), "d1 d2"),
            (json!(["Choice", "exact", "Zulu"]), "d1"),
            // A label on the first choice is also the ID of another one.
            (json!(["Choice", "exact", "id of Alpha"]), "d2"),
            (json!(["Choice", "exact", "zulu"]), ""),
            (json!(["Choice", "in", ["id of Zulu", "Alpha", "nothing"]]), "d1 d2"),
            (json!(["Choice", "in", ["nothing"]]), ""),

            // A link has two ends.
            (json!(["Links", "contains", [d1]]), "d2 d3"),
            (json!(["Links", "contains", [d3, d2]]), "d1"),
            (json!(["Links", "contains", [d2.to_string(), d2]]), "d1"),
            (json!(["Links", "contains", [d1, d2]]), ""),
            (json!(["Links", "contains", []]), "d1 d2 d3"),
            (json!(["Links", "exact", [d2]]), ""),
            (json!(["Links", "exact", [d2, d3]]), "d1"),
            (json!(["Links", "in", [[d1], [d2, d3]]]), "d1 d2 d3"),
            (json!(["Links", "exact", []]), ""),
            (json!(["Links", "isnull", true]), "d6"),
        ]).await;
    }

    async fn conditions_can_be_combined(database: TestDatabase) {
        let archive = Archive::new(database).await;
        let large = json!(["Number", "gt", 4]);
        let expensive = json!(["Amount", "gt", 50]);
        let d1 = archive.id("d1");
        archive.check(&[
            (json!(["NOT", large]), "d3 d4 d5 d6 d7"),
            (json!(["AND", [large, expensive]]), "d2"),
            (json!(["and", [large, ["not", expensive]]]), "d1"),
            (json!(["Or", [expensive, ["Text", "isnull", true]]]), "d2 d5"),
            (json!(["NOT", ["AND", [large, ["NOT", expensive]]]]), "d2 d3 d4 d5 d6 d7"),
            (json!(["AND", [["NOT", ["Text", "exists", true]], ["Day", "exists", 0]]]), "d4 d7"),
            (json!(["OR", vec![large.clone(); 20]]), "d1 d2"),
            (json!(["OR", vec![json!(["Number", "in", vec![5; 50]]); 20]]), "d1"),
            // Each list of links is a condition too.
            (json!(["Links", "in", vec![[d1]; 20]]), "d2 d3"),
            (depth(10), "d3 d4 d5 d6 d7"),
        ]).await;
    }

    async fn a_date_can_be_relative_or_only_a_part(database: TestDatabase) {
        let archive = Archive::new(database).await;
        archive.check(&[
            (json!(["Day", "exact", "2024-03-05"]), "d1"),
            (json!(["Day", "exact", "2024-3-5"]), "d1"),
            (json!(["Day", "gt", "2024-03-05"]), "d5 d6"),
            (json!(["Day", "lte", "2024-03-05"]), "d1 d2"),
            (json!(["Day", "in", ["today", "2024-03-05"]]), "d1 d5"),
            (json!(["Day", "exact", "Now"]), "d5"),
            (json!(["Day", "exact", "in 6 days"]), "d6"),
            (json!(["Day", "exact", "+6 days"]), "d6"),
            (json!(["Day", "lt", "tomorrow"]), "d1 d2 d5"),
            (json!(["Day", "gt", "yesterday"]), "d5 d6"),
            (json!(["Day", "range", ["-1 week", "in 1 week"]]), "d5 d6"),
            (json!(["Day", "gte", "-3 years"]), "d1 d2 d5 d6"),
            (json!(["Day", "gte", "33 months ago"]), "d5 d6"),
            (json!(["Day", "lt", "last year"]), "d1 d2"),

            (json!(["Day", "year__exact", 2024]), "d1"),
            (json!(["Day", "year__range", [2023, "2024"]]), "d1 d2"),
            (json!(["Day", "year__gt", 2024]), "d5 d6"),
            (json!(["Day", "year__isnull", true]), "d3"),
            // The first days of 2027 belong to the last week of 2026.
            (json!(["Day", "iso_year__exact", 2026]), "d5 d6"),
            (json!(["Day", "week__exact", 53]), "d6"),
            (json!(["Day", "quarter__exact", 4]), "d2 d5"),
            (json!(["Day", "quarter__in", [1]]), "d1 d6"),
            (json!(["Day", "month__exact", 12]), "d2 d5"),
            (json!(["Day", "month__exact", 13]), ""),
            (json!(["Day", "day__exact", 31]), "d2"),
            // 1 is Sunday, or Monday.
            (json!(["Day", "week_day__exact", 1]), "d2"),
            (json!(["Day", "week_day__exact", 7]), "d5"),
            (json!(["Day", "iso_week_day__exact", 7]), "d2"),
            (json!(["Day", "iso_week_day__gte", 5]), "d2 d5 d6"),
        ]).await;
    }

    async fn a_problem_has_its_place_in_the_query(database: TestDatabase) {
        let archive = Archive::new(database).await;
        let right = json!(["Number", "gt", 4]);
        let no_operator = |kind| Text::NoOperatorOfField { kind };
        let too_many = |place: &[usize]| {
            (place.to_vec(), Text::TooManyConditions { conditions: 20 })
        };
        for (query, (path, message)) in [
            (json!(["Links", "in", vec![[1]; 21]]), too_many(&[2])),
            (json!(["Links", "in", vec![[1]; 1000]]), too_many(&[2])),
            (json!(["OR", [right, ["Links", "in", vec![[1]; 20]]]]), too_many(&[1, 1, 2])),
        ] {
            assert_eq!(archive.place(&query).await, (path, message), "{query}");
        }
        let many = |count: usize| json!((1..=count).collect::<Vec<_>>());
        for (query, path) in [
            (json!(["Links", "contains", many(1001)]), vec![2]),
            (json!(["Links", "exact", many(1001)]), vec![2]),
            (
                json!(["OR", [["Number", "in", many(600)], ["Weight", "in", many(600)]]]),
                vec![1, 1, 2],
            ),
        ] {
            let expected = (path, Text::TooManyValues { values: 1000 });
            assert_eq!(archive.place(&query).await, expected, "{path:?}", path = expected.0);
        }
        for (query, path, message) in [
            (json!(["Nothing", "gt", 4]), vec![0], Text::NoFieldOfQuery),
            (json!(["number", "gt", 4]), vec![0], Text::NoFieldOfQuery),
            (json!([999, "gt", 4]), vec![0], Text::NoFieldOfQuery),
            (json!(["Text", "gt", "a"]), vec![1], no_operator("string")),
            (json!(["Choice", "icontains", "Z"]), vec![1], no_operator("select")),
            (json!(["Number", "GT", 4]), vec![1], no_operator("integer")),
            (json!(["Number", "year__exact", 4]), vec![1], no_operator("integer")),
            (json!(["Day", "hour__exact", 4]), vec![1], no_operator("date")),
            (json!(["Day", "year__exists", true]), vec![1], no_operator("date")),
            (json!(["Number", "exact", "x"]), vec![2], Text::NoWholeNumber),
            (json!(["Number", "exact", 5.5]), vec![2], Text::NoWholeNumber),
            (json!(["Number", "exact", null]), vec![2], Text::FieldNull),
            (json!(["Number", "in", []]), vec![2], Text::FieldEmpty),
            (json!(["Number", "in", 5]), vec![2], Text::NoList),
            (json!(["Number", "in", vec![5; 1001]]), vec![2], Text::TooManyValues { values: 1000 }),
            (json!(["Number", "in", [5, "x"]]), vec![2, 1], Text::NoWholeNumber),
            (json!(["Number", "range", [5]]), vec![2], Text::NoRange),
            (json!(["Weight", "exact", "NaN"]), vec![2], Text::NoNumber),
            (json!(["Amount", "gt", "EURx"]), vec![2], Text::NoNumber),
            (json!(["Done", "exact", "x"]), vec![2], Text::NoBoolean),
            (json!(["Text", "exact", ["a"]]), vec![2], Text::NoText),
            (json!(["Day", "exact", "05.03.2024"]), vec![2], Text::NoDateOfQuery),
            (json!(["Day", "exact", "2024-02-30"]), vec![2], Text::NoDateOfQuery),
            (json!(["Links", "contains", 1]), vec![2], Text::NoList),
            (json!(["Links", "contains", [1, "x"]]), vec![2, 1], Text::NoWholeNumber),
            (
                json!(["OR", [right, ["AND", [["Number", "gt", "x"], right]]]]),
                vec![1, 1, 1, 0, 2],
                Text::NoWholeNumber,
            ),
            (json!(["NOT", ["Number", "zz", 4]]), vec![1, 1], no_operator("integer")),
        ] {
            assert_eq!(archive.place(&query).await, (path, message), "{query}");
        }
    }

    async fn the_list_has_the_order_of_a_field(database: TestDatabase) {
        let archive = Archive::new(database).await;
        for (field, up, down) in [
            ("Number", "d5 d6 d1 d2 d3 d4 d7", "d2 d1 d6 d5 d3 d4 d7"),
            ("Weight", "d2 d1 d5 d3 d4 d6 d7", "d5 d1 d2 d3 d4 d6 d7"),
            ("Amount", "d5 d3 d1 d2 d6 d4 d7", "d2 d1 d3 d5 d6 d4 d7"),
            ("Day", "d2 d1 d5 d6 d3 d4 d7", "d6 d5 d1 d2 d3 d4 d7"),
            ("Done", "d2 d1 d3 d4 d5 d6 d7", "d1 d2 d3 d4 d5 d6 d7"),
            // The names of the choices count.
            ("Choice", "d2 d5 d1 d3 d4 d6 d7", "d1 d5 d2 d3 d4 d6 d7"),
            // An empty text is a value. Upper and lower case are the same.
            ("Text", "d2 d6 d1 d3 d5 d4 d7", "d1 d3 d6 d2 d5 d4 d7"),
            ("Long", "d5 d2 d1 d3 d4 d6 d7", "d1 d2 d5 d3 d4 d6 d7"),
            ("Links", "d1 d2 d3 d6 d4 d5 d7", "d1 d2 d3 d6 d4 d5 d7"),
        ] {
            let order = Document::by_field(archive.fields[field]);
            for (order, expected) in [(order, up), (order.descending(), down)] {
                let list = archive.list(&archive.test.system, None, vec![order]).await;
                assert_eq!(list.unwrap(), expected, "{field}");
            }
        }
        let done = Document::by_field(archive.fields["Done"]);
        let order = vec![done, Document::BY_TITLE.descending()];
        let list = archive.list(&archive.test.system, None, order).await.unwrap();
        assert_eq!(list, "d2 d1 d3 d7 d6 d5 d4");

        let by = |names: &[&str]| {
            let orders = names.iter().map(|name| Document::by_field(archive.fields[name]));
            orders.collect::<Vec<_>>()
        };
        let three = by(&["Done", "Text", "Number", "Text"]);
        archive.list(&archive.test.system, None, three).await.unwrap();
        let four = by(&["Done", "Text", "Number", "Day"]);
        let list = archive.list(&archive.test.system, None, four).await;
        let Err(Error::Invalid(problems)) = list else { panic!("{list:?}") };
        let problem = problems.into_iter().next().unwrap();
        assert_eq!(problem.message, Text::TooManyFields { fields: 3 });

        let order = vec![Document::by_field(999)];
        let list = archive.list(&archive.test.system, None, order).await;
        let Err(Error::Invalid(problems)) = list else { panic!("{list:?}") };
        assert_eq!(problems.into_iter().next().unwrap().field, "ordering");
    }

    async fn a_query_shows_nothing_that_is_hidden(database: TestDatabase) {
        let archive = Archive::new(database).await;
        let (owner, _) = archive.test.user("anna", &[]).await;
        let (user, _) = archive.test.user("ben", &["view_document"]).await;
        let grants = Grants { view: holders(&[user], &[]), change: holders(&[], &[]) };
        for document in &archive.documents {
            let sharing = SharingInput {
                grants: (*document == archive.id("d2")).then(|| input(&grants)),
                ..owned_by(Some(owner))
            };
            let system = &archive.test.system;
            let opened = archive.test.archive.open::<Document>(system, *document).await.unwrap();
            let input = DocumentInput::default();
            let change = opened.change(&input, &sharing, Default::default());
            change.await.unwrap();
        }
        let ben = archive.test.actor(user).await;
        let id = |name: &str| archive.fields[name];
        for (query, expected) in [
            (json!([id("Number"), "gt", 4]), "d2"),
            (json!(["NOT", [id("Number"), "gt", 100]]), "d2"),
            (json!([id("Choice"), "exact", "id of Alpha"]), "d2"),
            // Only somebody who sees the fields knows the names of the choices.
            (json!([id("Choice"), "exact", "Alpha"]), ""),
        ] {
            let list = archive.list(&ben, Some(&query), Vec::new()).await;
            assert_eq!(list.unwrap(), expected, "{query}");
        }
        // The IDs of the choices have the order Alpha, Zulu, mike. The names have another one.
        let clerk = archive.test.user("clerk", &["view_document"]).await.0;
        let all = owned_by(Some(clerk));
        for document in &archive.documents {
            let system = &archive.test.system;
            let opened = archive.test.archive.open::<Document>(system, *document).await.unwrap();
            let input = DocumentInput::default();
            let change = opened.change(&input, &all, Default::default());
            change.await.unwrap();
        }
        let clerk = archive.test.actor(clerk).await;
        let order = vec![Document::by_field(id("Choice"))];
        let list = archive.list(&clerk, None, order).await;
        assert_eq!(list.unwrap(), "d2 d1 d5 d3 d4 d6 d7");

        let query = json!(["Number", "gt", 4]);
        let list = archive.list(&ben, Some(&query), Vec::new()).await;
        assert!(matches!(list, Err(Error::WrongQuery(_))), "{list:?}");
    }

    /// `found` compares the list with the answer for each document. Most random queries
    /// are wrong for their field, and then both ways must say the same too.
    async fn random_queries_have_the_same_answer_for_one_document(database: TestDatabase) {
        let archive = Archive::new(database).await;
        let mut dice = Dice(2026);
        let (mut good, mut with_some) = (0, 0);
        for _ in 0..1000 {
            let query = dice.query(2, &archive.documents);
            if let Ok(found) = archive.found(&query).await {
                good += 1;
                with_some += i32::from(!found.is_empty());
            }
        }
        assert!(good > 400 && with_some > 250, "{good} {with_some}");
    }
}

#[test]
fn a_wrong_form_needs_no_database() {
    let right = r#"["a", "gt", 4]"#;
    let many = format!(r#"["OR", [{}]]"#, vec![right; 21].join(", "));
    for (query, path, message) in [
        ("x", vec![], Text::NoJson),
        ("5", vec![], Text::NoFieldQuery),
        ("{}", vec![], Text::NoFieldQuery),
        ("[]", vec![], Text::NoFieldQuery),
        (r#"["a", "gt", 4, 5]"#, vec![], Text::NoFieldQuery),
        (r#"["AND", []]"#, vec![1], Text::NoQueries),
        (r#"["OR", {}]"#, vec![1], Text::NoQueries),
        (r#"["NOT", []]"#, vec![1], Text::NoFieldQuery),
        (r#"["XOR", [["a", "gt", 4]]]"#, vec![0], Text::NoLogicalWord),
        (r#"["a", "gt"]"#, vec![0], Text::NoLogicalWord),
        (r#"["AND", ["a", "gt", 4]]"#, vec![1, 0], Text::NoFieldQuery),
        (r#"[null, "gt", 4]"#, vec![0], Text::NoFieldOfQuery),
        (r#"[["a"], "gt", 4]"#, vec![0], Text::NoFieldOfQuery),
        (r#"["a", 5, 4]"#, vec![1], Text::NoText),
        (
            &many,
            vec![1, 20],
            Text::TooManyConditions { conditions: 20 },
        ),
        (
            &depth(11).to_string(),
            vec![1; 10],
            Text::QueryTooDeep { levels: 10 },
        ),
    ] {
        let expected = Err(QueryProblem { path, message });
        assert_eq!(FieldQuery::read(query), expected, "{query}");
    }
}
