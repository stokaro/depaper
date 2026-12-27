//! Finds names in a template that nobody knows, before a document needs the template.

use std::collections::BTreeSet;

use minijinja::machinery::{Instruction, Instructions};

use super::{filters, globals, tests};

/// Where a name counts: the whole template, a loop, a `with` block or a macro.
#[derive(Default)]
struct Scope<'a> {
    names: BTreeSet<&'a str>,
    /// Names that a macro in this scope reads. Something can assign them further down, before
    /// the first call of the macro.
    later: Vec<&'a str>,
    is_macro: bool,
}

/// The variables, functions, filters and tests that have no meaning. A template with one of
/// them fails for each document, or for some.
///
/// A name that only one branch of an `if` assigns counts for the lines after it too.
pub(super) fn unknown<'a>(
    instructions: &'a Instructions<'a>,
    is_variable: impl Fn(&str) -> bool,
) -> BTreeSet<&'a str> {
    let steps = || (0..).map_while(|index| instructions.get(index).map(|step| (index, step)));
    let start = |step: &Instruction| match step {
        Instruction::BuildMacro(_, start, _) => Some(*start),
        _ => None,
    };
    let macros: BTreeSet<u32> = steps().filter_map(|(_, step)| start(step)).collect();

    let mut unknown = BTreeSet::new();
    let mut scopes = vec![Scope::default()];
    for (index, step) in steps() {
        if macros.contains(&index) {
            scopes.push(Scope {
                names: BTreeSet::from(["caller"]),
                is_macro: true,
                ..Scope::default()
            });
        }
        match step {
            Instruction::PushLoop(_) => scopes.push(Scope {
                names: BTreeSet::from(["loop"]),
                ..Scope::default()
            }),
            Instruction::PushWith => scopes.push(Scope::default()),
            Instruction::PopFrame | Instruction::PopLoopFrame | Instruction::BuildMacro(..) => {
                close(&mut scopes);
            }
            Instruction::StoreLocal(name) => {
                if let Some(scope) = scopes.last_mut() {
                    scope.names.insert(name);
                }
            }
            Instruction::Lookup(name) | Instruction::CallFunction(name, _) => {
                // A name with `=` is an operator of the engine.
                let is_known =
                    name.starts_with('=') || is_variable(name) || globals::is_known(name);
                if is_known || scopes.iter().any(|scope| scope.names.contains(name)) {
                    continue;
                }
                match scopes.iter().rposition(|scope| scope.is_macro) {
                    Some(inner) => scopes[inner].later.push(name),
                    None => _ = unknown.insert(*name),
                }
            }
            Instruction::ApplyFilter(name, ..) if !filters::is_known(name) => {
                unknown.insert(*name);
            }
            Instruction::PerformTest(name, ..) if !tests::is_known(name) => {
                unknown.insert(*name);
            }
            _ => {}
        }
    }
    for Scope { names, later, .. } in scopes {
        unknown.extend(later.into_iter().filter(|name| !names.contains(name)));
    }
    unknown
}

/// Ends the inner scope. What its macros still miss can come from the one around it. The
/// names of a macro itself do not count for that: it has read them too early.
fn close(scopes: &mut Vec<Scope<'_>>) {
    let Some(inner) = scopes.pop() else {
        return;
    };
    let is_missing = |name: &&str| inner.is_macro || !inner.names.contains(name);
    if let Some(outer) = scopes.last_mut() {
        outer
            .later
            .extend(inner.later.into_iter().filter(is_missing));
    }
}
