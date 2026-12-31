//! Holding the two languages of a set of messages to each other, for its owner's tests.

use std::collections::{BTreeMap, BTreeSet};

use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
use fluent_syntax::parser::parse;

fn variables_in_inline(e: &InlineExpression<&str>, out: &mut BTreeSet<String>) {
    match e {
        InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_string());
        }
        InlineExpression::Placeable { expression } => variables_in_expression(expression, out),
        InlineExpression::FunctionReference { arguments, .. } | InlineExpression::TermReference { arguments: Some(arguments), .. } => {
            for p in &arguments.positional {
                variables_in_inline(p, out);
            }
            for n in &arguments.named {
                variables_in_inline(&n.value, out);
            }
        }
        _ => {}
    }
}

fn variables_in_expression(e: &Expression<&str>, out: &mut BTreeSet<String>) {
    match e {
        Expression::Inline(i) => variables_in_inline(i, out),
        Expression::Select { selector, variants } => {
            variables_in_inline(selector, out);
            for v in variants {
                variables_in_pattern(&v.value, out);
            }
        }
    }
}

fn variables_in_pattern(p: &Pattern<&str>, out: &mut BTreeSet<String>) {
    for el in &p.elements {
        if let PatternElement::Placeable { expression } = el {
            variables_in_expression(expression, out);
        }
    }
}

fn messages(text: &str, lang: &str, problems: &mut Vec<String>) -> BTreeMap<String, BTreeSet<String>> {
    let resource = match parse(text) {
        Ok(r) => r,
        Err((r, errors)) => {
            problems.push(format!("{lang} does not parse: {errors:?}"));
            r
        }
    };
    let mut map = BTreeMap::new();
    for entry in &resource.body {
        if let Entry::Message(m) = entry {
            let mut vars = BTreeSet::new();
            if let Some(p) = &m.value {
                variables_in_pattern(p, &mut vars);
            }
            map.insert(m.id.name.to_string(), vars);
        }
    }
    map
}

/// What differs between the two languages of one set of messages: ids in one only, variables that differ,
/// and a file that does not parse.
pub fn parity_problems(en: &str, fr: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let (e, f) = (messages(en, "en", &mut problems), messages(fr, "fr", &mut problems));
    for id in e.keys().filter(|k| !f.contains_key(*k)) {
        problems.push(format!("{id}: missing in fr"));
    }
    for id in f.keys().filter(|k| !e.contains_key(*k)) {
        problems.push(format!("{id}: missing in en"));
    }
    for (id, ev) in &e {
        if let Some(fv) = f.get(id).filter(|fv| *fv != ev) {
            let join = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>().join(", ");
            problems.push(format!("{id}: variables differ (en: {}; fr: {})", join(ev), join(fv)));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parity_reports_a_message_in_one_language_only_and_a_variable_that_differs() {
        let en = "a = One\nb = Hi { $name }\nc = { $n ->\n    [one] x\n   *[other] { $n } y\n}\n";
        let fr = "a = Un\nb = Salut { $nom }\nd = Extra\n";
        let p = parity_problems(en, fr);
        assert!(p.contains(&"c: missing in fr".to_string()), "{p:?}");
        assert!(p.contains(&"d: missing in en".to_string()), "{p:?}");
        assert!(p.contains(&"b: variables differ (en: name; fr: nom)".to_string()), "{p:?}");
        assert!(parity_problems("a = x\n", "a = y\n").is_empty());
    }

    #[test]
    fn parity_walks_the_variants_of_a_select() {
        let en = "c = { $k ->\n    [one] x\n   *[other] { $n } y\n}\n";
        let fr = "c = { $k ->\n    [one] x\n   *[other] { $count } y\n}\n";
        assert_eq!(parity_problems(en, fr), vec!["c: variables differ (en: k, n; fr: count, k)".to_string()]);
    }

    #[test]
    fn parity_reports_a_file_that_does_not_parse() {
        assert!(parity_problems("a = { \n", "a = x\n")[0].starts_with("en does not parse"));
    }
}
