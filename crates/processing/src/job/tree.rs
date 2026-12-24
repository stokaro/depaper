//! Lists of pages that do not fit the pages.
//!
//! A PDF names its pages in a tree, and each part of it says how many pages it
//! has. PDFium believes this number. If it is too high, the last pages cannot be
//! read, and if it is too low, nobody sees them.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::edit::replace_objects;
use super::source::{DEEPEST_TREE, MOST_PAGES};
use crate::error::Result;
use crate::pdf::{Dictionary, Object, PdfFile};

/// Leaves out entries without a page, and corrects the numbers. `file` is one
/// that qpdf wrote, and the new one takes its place. Returns what was wrong.
pub fn correct(file: &Path) -> Result<Option<String>> {
    let source = PdfFile::open(file)?;
    let root = source.catalog().and_then(|catalog| catalog.get("Pages"));
    let Some(root) = root.and_then(Object::as_reference) else {
        return Ok(None);
    };
    let mut tree = Tree {
        file: &source,
        seen: HashSet::new(),
        changed: HashMap::new(),
    };
    // Whoever reads the pages says why this is not possible.
    let Some(found) = tree.pages_below(root, 0).filter(|found| *found > 0) else {
        return Ok(None);
    };
    if tree.changed.is_empty() {
        return Ok(None);
    }
    let said = source.object(root).as_dictionary();
    let said = said.and_then(|root| source.number(root, "Count"));
    let changed = tree.changed;
    replace_objects(
        file,
        &source,
        |id| changed.contains_key(&id),
        |target| {
            for (id, node) in &changed {
                target.write(*id, &node.clone().into())?;
            }
            Ok(())
        },
    )?;
    Ok(Some(match said {
        Some(said) if said == found as f64 => "its list of pages has mistakes".into(),
        Some(said) => format!("it says that it has {said} pages, and it has {found}"),
        None => format!("it does not say how many pages it has, and it has {found}"),
    }))
}

struct Tree<'a> {
    file: &'a PdfFile,
    seen: HashSet<u32>,
    changed: HashMap<u32, Dictionary>,
}

impl Tree<'_> {
    /// How many pages this part of the tree has. There is no answer if a part
    /// stands in several places, or for something else that no repair explains.
    fn pages_below(&mut self, id: u32, depth: usize) -> Option<usize> {
        if !self.seen.insert(id) || depth > DEEPEST_TREE || self.seen.len() > MOST_PAGES {
            return None;
        }
        let object = self.file.object(id);
        let Some(node) = object.as_dictionary() else {
            // The object is not in the file.
            return matches!(object, Object::Null).then_some(0);
        };
        let Some(kids) = self.file.array(node, "Kids") else {
            return Some(1);
        };
        let mut found = 0;
        let mut kept = Vec::with_capacity(kids.len());
        for kid in kids {
            let count = match kid {
                Object::Null => 0,
                kid => self.pages_below(kid.as_reference()?, depth + 1)?,
            };
            if count > 0 {
                kept.push(kid.clone());
            }
            found += count;
        }
        let said = self.file.number(node, "Count");
        if kept.len() != kids.len() || said != Some(found as f64) {
            let node = node.clone().with("Kids", kept);
            let node = node.with("Count", found as i64);
            self.changed.insert(id, node);
        }
        Some(found)
    }
}
