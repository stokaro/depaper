//! Links that show a file to people without an account, on every database. The
//! rules for users and visitors are in `crates/http/tests/share_links.rs`.

mod common;
#[path = "common/many.rs"]
mod many;

use common::{NewDocument, NewFile, Test, TestDatabase, everything, named};
use depaper_core::{
    Actor, Correspondent, DatePart, Error, Filter, LinkState, LinkTime, LinkedFile, Object, Order,
    Selection, ShareLink, ShareLinkInput, SharedFile, User, UserInput, Visited,
};

const SHARES: [&str; 5] = [
    "view_document",
    "change_document",
    "view_sharelink",
    "add_sharelink",
    "delete_sharelink",
];

/// A second before the year 2031, in microseconds since 1970.
const END: i64 = 1_924_991_999_000_000;

async fn share(test: &Test, actor: &Actor, file: i64, expires_at: Option<i64>) -> ShareLink {
    let input = ShareLinkInput {
        file,
        pin_version: false,
        linked: LinkedFile::Archive,
        expires_at,
    };
    let link = test.archive.create_share_link(actor, &input).await;
    link.unwrap().object
}

/// The version that a visitor gets, or nothing for a link that is not valid.
async fn visited(test: &Test, link: &ShareLink) -> Option<SharedFile> {
    match test.archive.visit_share_link(&link.slug).await.unwrap() {
        Visited::File(shared) => Some(*shared),
        Visited::Nothing => None,
        other => panic!("the link leads to {other:?}"),
    }
}

async fn list(
    test: &Test,
    reader: &Actor,
    filters: Vec<Filter<ShareLink>>,
    order: Vec<Order<ShareLink>>,
) -> Vec<ShareLink> {
    let selection = Selection {
        filters,
        order,
        details: true,
        ..everything()
    };
    let list = test.archive.list(reader, selection).await.unwrap();
    list.objects.into_iter().map(|found| found.object).collect()
}

fn slugs(links: &[ShareLink]) -> Vec<&str> {
    links.iter().map(|link| &*link.slug).collect()
}

on_every_system! {
    async fn a_link_leads_to_its_file(test: TestDatabase) {
        let test = &Test::new(test).await;
        let database = &test.database;
        let (anna, _) = test.user("anna", &SHARES).await;
        let actor = test.actor(anna).await;
        let clinic = test.create::<Correspondent>(named("Clinic")).await.object.id();
        let new = NewDocument {
            owner: Some(anna),
            correspondent: Some(clinic),
            ..NewDocument::titled("Rent")
        };
        let document = new.insert(database).await;
        let link = share(test, &actor, document, None).await;
        let input = ShareLinkInput {
            file: document,
            pin_version: true,
            linked: LinkedFile::Original,
            expires_at: None,
        };
        let first = test.archive.create_share_link(&actor, &input).await.unwrap().object;
        let always = NewFile::default().insert_version(database, document).await;
        let of_version = share(test, &actor, always, None).await;
        let newest = NewFile::default().insert_version(database, document).await;
        let shared = visited(test, &link).await.unwrap();
        assert_eq!(shared.version.id, newest);
        assert_eq!(visited(test, &first).await.unwrap().version.id, document);
        // The creator has no permission to view correspondents.
        assert_eq!(shared.version.file_name("pdf"), "2024-03-31 Rent.pdf");
        assert_eq!(visited(test, &of_version).await.unwrap().version.id, always);
        // The address is exact in every database.
        for other in [link.slug.to_lowercase(), link.slug[1..].into(), format!("{} ", link.slug)] {
            let nothing = test.archive.visit_share_link(&other).await.unwrap();
            assert!(matches!(nothing, Visited::Nothing), "{other}");
        }

        // The first document shows the scan now, and each link the file of before.
        let of_anna = |title| NewDocument { owner: Some(anna), ..NewDocument::titled(title) };
        let [root, scan] = [of_anna("Contract"), of_anna("Scan")];
        let (root, scan) = (root.insert(database).await, scan.insert(database).await);
        let [of_root, of_scan] =
            [share(test, &actor, root, None).await, share(test, &actor, scan, None).await];
        let input = ShareLinkInput { file: scan, ..input };
        let fixed = test.archive.create_share_link(&actor, &input).await.unwrap().object;
        let admin = &many::administrator(test).await;
        many::join_documents(test, admin, root, &[scan], None).await.unwrap().unwrap();
        for (link, file) in [(&of_root, root), (&of_scan, scan), (&fixed, scan)] {
            assert_eq!(visited(test, link).await.unwrap().version.id, file);
        }

        test.archive.delete_share_link(&actor, link.id()).await.unwrap();
        assert!(visited(test, &link).await.is_none());
        let again = test.archive.delete_share_link(&actor, link.id()).await;
        assert!(matches!(again, Err(Error::NotFound)));
    }

    async fn a_list_says_which_links_work(test: TestDatabase) {
        let test = &Test::new(test).await;
        let (anna, _) = test.user("anna", &SHARES).await;
        let (berta, _) = test.user("berta", &SHARES).await;
        let [actor, other] = [test.actor(anna).await, test.actor(berta).await];
        let mut documents = Vec::new();
        for title in ["Beta", "alpha", "Gamma"] {
            let new = NewDocument::titled(title);
            documents.push(new.insert(&test.database).await);
        }
        let beta = share(test, &actor, documents[0], Some(END)).await;
        let alpha = share(test, &actor, documents[1], None).await;
        let gamma = share(test, &actor, documents[2], Some(1_000_000)).await;
        let of_other = share(test, &other, documents[0], None).await;

        let [by_creation, by_end, by_title] =
            [ShareLink::BY_CREATION, ShareLink::BY_END, ShareLink::BY_TITLE];
        for (order, expected) in [
            (vec![], [&beta, &alpha, &gamma]),
            (vec![by_creation.descending()], [&gamma, &alpha, &beta]),
            (vec![by_end], [&gamma, &beta, &alpha]),
            (vec![by_end.descending()], [&beta, &gamma, &alpha]),
            (vec![by_title], [&alpha, &beta, &gamma]),
        ] {
            let expected = expected.map(|link| &*link.slug);
            assert_eq!(slugs(&list(test, &actor, vec![], order).await), expected);
        }
        let end = |part, value, offsets| ShareLink::at_part(LinkTime::End, part, value, offsets);
        for (filter, expected) in [
            (ShareLink::at(LinkTime::End, END..), vec![&beta]),
            (ShareLink::at(LinkTime::End, ..END), vec![&gamma]),
            (ShareLink::at(LinkTime::Creation, END..), vec![]),
            (end(DatePart::Month, 12, vec![]), vec![&beta]),
            (end(DatePart::Month, 1, vec![]), vec![&gamma]),
            (end(DatePart::Day, 1, vec![(0, 3600)]), vec![&beta, &gamma]),
        ] {
            let expected: Vec<_> = expected.iter().map(|link| &*link.slug).collect();
            assert_eq!(slugs(&list(test, &actor, vec![filter], vec![]).await), expected);
        }

        let states = async |reader: &Actor| {
            let links = list(test, reader, vec![], vec![]).await;
            let details = links.into_iter().map(|link| link.details.unwrap());
            let details = details.map(|details| (details.state, details.creator.map(|(id, _)| id)));
            details.collect::<Vec<_>>()
        };
        let mine = Some(anna);
        let (works, ended) = (LinkState::Works, LinkState::Expired);
        assert_eq!(states(&actor).await, [(works, mine), (works, mine), (ended, mine)]);
        assert_eq!(test.archive.stopped_share_links().await.unwrap(), (0, 3));

        // Somebody else gets the first document, and its file is lost.
        test.sql("UPDATE depaper_document_files SET lost_files = 'original' WHERE id = 2").await;
        test.sql(&format!("UPDATE depaper_documents SET owner_id = {berta} WHERE id = 1")).await;
        let inactive = UserInput { is_active: Some(false), ..Default::default() };
        test.change::<User>(berta, inactive).await;
        let (stopped, lost) = (LinkState::CreatorWithoutRight, LinkState::FileMissing);
        let expected = [(stopped, mine), (lost, mine), (ended, mine), (stopped, Some(berta))];
        assert_eq!(states(&test.system).await, expected);
        for link in [&beta, &of_other] {
            assert!(visited(test, link).await.is_none());
        }
        assert_eq!(test.archive.stopped_share_links().await.unwrap(), (2, 3));

        // The new owner may end the links of others, and those of the first user
        // are hidden without the document.
        let of_document = test.archive.share_links_of(&actor, documents[0], false).await;
        assert!(matches!(of_document, Err(Error::Forbidden(_))));
        let of_document = test.archive.share_links_of(&other, documents[0], false).await.unwrap();
        let of_document: Vec<_> = of_document.into_iter().map(|found| found.object).collect();
        assert_eq!(slugs(&of_document), [&*of_other.slug, &*beta.slug]);
        test.archive.delete_share_link(&other, beta.id()).await.unwrap();
        let foreign = test.archive.delete_share_link(&other, alpha.id()).await;
        // Everybody may change a document without an owner.
        foreign.unwrap();
        assert_eq!(slugs(&list(test, &actor, vec![], vec![]).await), [&*gamma.slug]);
    }
}
