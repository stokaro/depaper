//! Runs a template with `minijinja`. This is the only module that uses
//! `minijinja::machinery`, which has no stable interface.
//!
//! # Why
//!
//! Templates of users are written for Jinja2 and Python. `minijinja` reads the
//! same language, but it has no way to change an operator from outside, and two
//! common things need that: `'%05d' % asn`, and a missing correspondent that is
//! equal to the text `none`. So this module takes the syntax tree from the
//! parser, builds it again with functions in the place of the operators, and
//! gives it back to the library. Users cannot write the names of these
//! functions, because they begin with `=`.
//!
//! The engine starts without any filter, test or function. Those of the library
//! have other rules for some values, and only a few of them count their work.
//!
//! # An update of `minijinja`
//!
//! 1. Change the exact version in `Cargo.toml`. If this module still compiles,
//!    the syntax tree has the same nodes.
//! 2. Read the changelog for new nodes, new instructions and changed costs of
//!    the fuel. A new node must be named in [`statement`] or [`expression`].
//! 3. Run the tests of this crate. `tests/language.rs` compares some hundred
//!    templates with the text that Jinja2 gives, and `tests/limits.rs` has the
//!    templates that ask for too much.
//! 4. Run `cargo xtask compare check`, which has the answers of the reference.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use minijinja::machinery::{self, CodeGenerator, Instruction, Span, ast::*};
use minijinja::syntax::SyntaxConfig;
use minijinja::{AutoEscape, Environment, Error, ErrorKind, UndefinedBehavior, Value};

use super::{filters, globals, operators, tests, text};

/// The steps that one template may use up, see [`super::budget`]. It is not a
/// time, so a template gives the same name on a busy computer.
const FUEL: u64 = 500_000;

/// The longest result, in bytes. A name is always shorter, and a text for a mail or a
/// webhook should be.
const OUTPUT: usize = 64 * 1024;

/// How deep macros and loops can call each other.
const DEPTH: usize = 100;

static ENGINE: LazyLock<Environment<'static>> = LazyLock::new(|| {
    let mut engine = Environment::empty();
    engine.set_undefined_behavior(UndefinedBehavior::Strict);
    engine.set_fuel(Some(FUEL));
    engine.set_recursion_limit(DEPTH);
    // The errors know their place in the template.
    engine.set_debug(true);
    engine.set_formatter(text::write);
    operators::add(&mut engine);
    globals::add(&mut engine);
    filters::add(&mut engine);
    tests::add(&mut engine);
    engine
});

/// Runs a template. The caller limits the length of the source and gives a
/// stack that is large enough for it.
pub(super) fn run(source: &str, values: Value) -> Result<String, Error> {
    let tree = machinery::parse(source, "template", syntax()?)?;
    let tree = statement(&tree)?;
    let mut code = CodeGenerator::new("template", source);
    code.compile_stmt(&tree);
    let (instructions, blocks) = code.finish();
    let mut text = String::new();
    let mut output = machinery::make_string_output(&mut text);
    let none = AutoEscape::None;
    machinery::eval(&ENGINE, &instructions, values, &blocks, &mut output, none)?;
    match text.len() <= OUTPUT {
        true => Ok(text),
        false => Err(refused("the text is too long")),
    }
}

/// Checks only the syntax.
pub(super) fn parse(source: &str) -> Result<(), Error> {
    statement(&machinery::parse(source, "template", syntax()?)?).map(drop)
}

/// The names in a template that nobody knows: variables, and then filters and tests. A
/// template with one of them fails for each document, or for some.
pub(super) fn unknown_names(
    source: &str,
    is_variable: impl Fn(&str) -> bool,
) -> Result<BTreeSet<String>, Error> {
    let tree = statement(&machinery::parse(source, "template", syntax()?)?)?;
    let mut code = CodeGenerator::new("template", source);
    code.compile_stmt(&tree);
    let (instructions, _) = code.finish();
    let steps = (0..).map_while(|index| instructions.get(index));
    let unknown = steps.filter_map(|step| match step {
        Instruction::ApplyFilter(name, ..) if !filters::is_known(name) => Some(*name),
        Instruction::PerformTest(name, ..) if !tests::is_known(name) => Some(*name),
        _ => None,
    });
    let mut unknown: BTreeSet<_> = unknown.map(str::to_owned).collect();

    let mut engine = Environment::empty();
    engine.set_syntax(syntax()?);
    let variables = engine
        .template_from_str(source)?
        .undeclared_variables(false);
    let variables = variables.into_iter();
    unknown.extend(variables.filter(|name| !is_variable(name) && !globals::is_known(name)));
    Ok(unknown)
}

fn syntax() -> Result<SyntaxConfig, Error> {
    let mut syntax = SyntaxConfig::builder();
    syntax.trim_blocks(true).lstrip_blocks(true).build()
}

fn function<'a>(name: &'a str, args: Vec<Expr<'a>>, span: Span) -> Expr<'a> {
    let expr = Expr::Var(Spanned::new(Var { id: name }, span));
    let args = args.into_iter().map(CallArg::Pos).collect();
    Expr::Call(Spanned::new(Call { expr, args }, span))
}

fn operator(kind: BinOpKind) -> Option<&'static str> {
    Some(match kind {
        BinOpKind::Eq => "=eq",
        BinOpKind::Ne => "=ne",
        BinOpKind::Lt => "=lt",
        BinOpKind::Lte => "=le",
        BinOpKind::Gt => "=gt",
        BinOpKind::Gte => "=ge",
        BinOpKind::In => "=in",
        BinOpKind::Add => "=add",
        BinOpKind::Sub => "=sub",
        BinOpKind::Mul => "=mul",
        BinOpKind::Div => "=div",
        BinOpKind::FloorDiv => "=floordiv",
        BinOpKind::Rem => "=mod",
        BinOpKind::Pow => "=pow",
        BinOpKind::Concat => "=concat",
        // These two do not always look at both sides.
        BinOpKind::ScAnd | BinOpKind::ScOr => return None,
    })
}

fn comparison(kind: CompareOpKind) -> &'static str {
    match kind {
        CompareOpKind::Eq => "=eq",
        CompareOpKind::Ne => "=ne",
        CompareOpKind::Lt => "=lt",
        CompareOpKind::Lte => "=le",
        CompareOpKind::Gt => "=gt",
        CompareOpKind::Gte => "=ge",
        CompareOpKind::In => "=in",
        CompareOpKind::NotIn => "=notin",
    }
}

/// `a < b < c` is `a < b and b < c`, and `b` is evaluated only once: `=keep`
/// gives its argument back, and `=kept` gives it a second time. A comparison
/// inside `c` cannot come between the two.
fn chain<'a>(compare: &Compare<'a>, span: Span) -> Expr<'a> {
    let mut all = None;
    for (number, step) in compare.ops.iter().enumerate() {
        let left = match number {
            0 => expression(&compare.expr),
            _ => function("=kept", Vec::new(), span),
        };
        let mut right = expression(&step.expr);
        if number + 1 < compare.ops.len() {
            right = function("=keep", vec![right], span);
        }
        let next = function(comparison(step.op), vec![left, right], span);
        all = Some(match all {
            None => next,
            Some(before) => Expr::BinOp(Spanned::new(
                BinOp {
                    op: BinOpKind::ScAnd,
                    left: before,
                    right: next,
                },
                span,
            )),
        });
    }
    all.unwrap_or_else(|| expression(&compare.expr))
}

fn optional<'a>(expr: Option<&Expr<'a>>) -> Option<Expr<'a>> {
    expr.map(expression)
}

fn expressions<'a>(list: &[Expr<'a>]) -> Vec<Expr<'a>> {
    list.iter().map(expression).collect()
}

fn arguments<'a>(list: &[CallArg<'a>]) -> Vec<CallArg<'a>> {
    let argument = |argument: &CallArg<'a>| match argument {
        CallArg::Pos(value) => CallArg::Pos(expression(value)),
        CallArg::Kwarg(name, value) => CallArg::Kwarg(name, expression(value)),
        CallArg::PosSplat(value) => CallArg::PosSplat(expression(value)),
        CallArg::KwargSplat(value) => CallArg::KwargSplat(expression(value)),
    };
    list.iter().map(argument).collect()
}

fn call<'a>(call: &Spanned<Call<'a>>) -> Spanned<Call<'a>> {
    let span = call.span();
    let Expr::GetAttr(method) = &call.expr else {
        let expr = expression(&call.expr);
        let args = arguments(&call.args);
        return Spanned::new(Call { expr, args }, span);
    };
    let name = Const {
        value: method.name.into(),
    };
    let mut args = vec![
        CallArg::Pos(expression(&method.expr)),
        CallArg::Pos(Expr::Const(Spanned::new(name, span))),
    ];
    args.extend(arguments(&call.args));
    let expr = Expr::Var(Spanned::new(Var { id: "=call" }, span));
    Spanned::new(Call { expr, args }, span)
}

fn expression<'a>(expr: &Expr<'a>) -> Expr<'a> {
    let span = expr.span();
    match expr {
        Expr::Var(var) => Expr::Var(Spanned::new(Var { id: var.id }, span)),
        Expr::Const(constant) => {
            let value = constant.value.clone();
            Expr::Const(Spanned::new(Const { value }, span))
        }
        Expr::Slice(slice) => {
            let nothing = || Expr::Const(Spanned::new(Const { value: ().into() }, span));
            let part = |part: &Option<Expr<'a>>| optional(part.as_ref()).unwrap_or_else(nothing);
            let (start, stop, step) = (part(&slice.start), part(&slice.stop), part(&slice.step));
            let args = vec![expression(&slice.expr), start, stop, step];
            function("=slice", args, span)
        }
        Expr::UnaryOp(unary) => match unary.op {
            UnaryOpKind::Neg => function("=neg", vec![expression(&unary.expr)], span),
            UnaryOpKind::Not => {
                let expr = expression(&unary.expr);
                let op = UnaryOpKind::Not;
                Expr::UnaryOp(Spanned::new(UnaryOp { op, expr }, span))
            }
        },
        Expr::BinOp(binary) => {
            let (left, right) = (expression(&binary.left), expression(&binary.right));
            match operator(binary.op) {
                Some(name) => function(name, vec![left, right], span),
                None => {
                    let op = binary.op;
                    Expr::BinOp(Spanned::new(BinOp { op, left, right }, span))
                }
            }
        }
        Expr::Compare(compare) => chain(compare, span),
        Expr::IfExpr(choice) => {
            let choice = IfExpr {
                test_expr: expression(&choice.test_expr),
                true_expr: expression(&choice.true_expr),
                false_expr: Some(match &choice.false_expr {
                    Some(expr) => expression(expr),
                    None => function("=nothing", Vec::new(), span),
                }),
            };
            Expr::IfExpr(Spanned::new(choice, span))
        }
        Expr::Filter(filter) => {
            let filter = Filter {
                name: filter.name,
                expr: optional(filter.expr.as_ref()),
                args: arguments(&filter.args),
            };
            Expr::Filter(Spanned::new(filter, span))
        }
        Expr::Test(test) => {
            let test = Test {
                name: test.name,
                expr: expression(&test.expr),
                args: arguments(&test.args),
            };
            Expr::Test(Spanned::new(test, span))
        }
        Expr::GetAttr(attribute) => {
            let expr = expression(&attribute.expr);
            let name = attribute.name;
            Expr::GetAttr(Spanned::new(GetAttr { expr, name }, span))
        }
        Expr::GetItem(item) => {
            let args = vec![expression(&item.expr), expression(&item.subscript_expr)];
            function("=item", args, span)
        }
        Expr::Call(inner) => Expr::Call(call(inner)),
        Expr::List(list) => {
            // A template can change a list, and a list of the library never changes.
            function("=list", expressions(&list.items), span)
        }
        Expr::Tuple(tuple) => {
            let items = expressions(&tuple.items);
            Expr::Tuple(Spanned::new(Tuple { items }, span))
        }
        Expr::Map(map) => {
            let pairs = map.keys.iter().zip(&map.values);
            let args = pairs.flat_map(|(key, value)| [expression(key), expression(value)]);
            function("=map", args.collect(), span)
        }
    }
}

/// The left side of an assignment has names and no values.
fn target<'a>(expr: &Expr<'a>) -> Result<Expr<'a>, Error> {
    let span = expr.span();
    Ok(match expr {
        Expr::Var(var) => Expr::Var(Spanned::new(Var { id: var.id }, span)),
        Expr::GetAttr(attribute) => {
            let expr = target(&attribute.expr)?;
            let name = attribute.name;
            Expr::GetAttr(Spanned::new(GetAttr { expr, name }, span))
        }
        Expr::List(list) => {
            let items = list.items.iter().map(target).collect::<Result<_, _>>()?;
            Expr::List(Spanned::new(List { items }, span))
        }
        Expr::Tuple(tuple) => {
            let items = tuple.items.iter().map(target).collect::<Result<_, _>>()?;
            Expr::Tuple(Spanned::new(Tuple { items }, span))
        }
        _ => return Err(refused("this cannot get a value")),
    })
}

fn refused(reason: &'static str) -> Error {
    Error::new(ErrorKind::InvalidOperation, reason)
}

fn statements<'a>(list: &[Stmt<'a>]) -> Result<Vec<Stmt<'a>>, Error> {
    list.iter().map(statement).collect()
}

fn declaration<'a>(inner: &Spanned<Macro<'a>>) -> Result<Spanned<Macro<'a>>, Error> {
    let declaration = Macro {
        name: inner.name,
        args: inner.args.iter().map(target).collect::<Result<_, _>>()?,
        defaults: expressions(&inner.defaults),
        body: statements(&inner.body)?,
    };
    Ok(Spanned::new(declaration, inner.span()))
}

fn statement<'a>(stmt: &Stmt<'a>) -> Result<Stmt<'a>, Error> {
    Ok(match stmt {
        Stmt::Template(inner) => {
            let children = statements(&inner.children)?;
            Stmt::Template(Spanned::new(Template { children }, inner.span()))
        }
        Stmt::EmitExpr(inner) => {
            let expr = expression(&inner.expr);
            Stmt::EmitExpr(Spanned::new(EmitExpr { expr }, inner.span()))
        }
        Stmt::EmitRaw(inner) => {
            Stmt::EmitRaw(Spanned::new(EmitRaw { raw: inner.raw }, inner.span()))
        }
        Stmt::ForLoop(inner) => {
            let iter = inner.iter.span();
            let repeated = ForLoop {
                target: target(&inner.target)?,
                iter: function("=iter", vec![expression(&inner.iter)], iter),
                filter_expr: optional(inner.filter_expr.as_ref()),
                recursive: inner.recursive,
                body: statements(&inner.body)?,
                else_body: statements(&inner.else_body)?,
            };
            Stmt::ForLoop(Spanned::new(repeated, inner.span()))
        }
        Stmt::IfCond(inner) => {
            let condition = IfCond {
                expr: expression(&inner.expr),
                true_body: statements(&inner.true_body)?,
                false_body: statements(&inner.false_body)?,
            };
            Stmt::IfCond(Spanned::new(condition, inner.span()))
        }
        Stmt::WithBlock(inner) => {
            let assignment = |(name, value): &(Expr<'a>, Expr<'a>)| {
                target(name).map(|name| (name, expression(value)))
            };
            let assignments = inner.assignments.iter().map(assignment);
            let block = WithBlock {
                assignments: assignments.collect::<Result<_, _>>()?,
                body: statements(&inner.body)?,
            };
            Stmt::WithBlock(Spanned::new(block, inner.span()))
        }
        Stmt::Set(inner) => {
            let target = target(&inner.target)?;
            let mut expr = expression(&inner.expr);
            if let Expr::GetAttr(_) = target {
                expr = function("=inner", vec![expr], inner.span());
            }
            Stmt::Set(Spanned::new(Set { target, expr }, inner.span()))
        }
        Stmt::SetBlock(inner) => {
            let block = SetBlock {
                target: target(&inner.target)?,
                filter: optional(inner.filter.as_ref()),
                body: statements(&inner.body)?,
            };
            Stmt::SetBlock(Spanned::new(block, inner.span()))
        }
        Stmt::FilterBlock(inner) => {
            let block = FilterBlock {
                filter: expression(&inner.filter),
                filter_span: inner.filter_span,
                body: statements(&inner.body)?,
            };
            Stmt::FilterBlock(Spanned::new(block, inner.span()))
        }
        // Without other templates, a block is only its content.
        Stmt::Block(inner) => {
            let block = WithBlock {
                assignments: Vec::new(),
                body: statements(&inner.body)?,
            };
            Stmt::WithBlock(Spanned::new(block, inner.span()))
        }
        Stmt::Macro(inner) => Stmt::Macro(declaration(inner)?),
        Stmt::CallBlock(inner) => {
            let block = CallBlock {
                call: call(&inner.call),
                call_expr_span: inner.call_expr_span,
                macro_decl: declaration(&inner.macro_decl)?,
            };
            Stmt::CallBlock(Spanned::new(block, inner.span()))
        }
        Stmt::Continue(inner) => Stmt::Continue(Spanned::new(Continue, inner.span())),
        Stmt::Break(inner) => Stmt::Break(Spanned::new(Break, inner.span())),
        Stmt::Do(_) => return Err(refused("the tag `do` is not available")),
        Stmt::AutoEscape(_) => return Err(refused("the tag `autoescape` is not available")),
        Stmt::Import(_) | Stmt::FromImport(_) | Stmt::Extends(_) | Stmt::Include(_) => {
            return Err(refused("a template cannot use another one"));
        }
    })
}
