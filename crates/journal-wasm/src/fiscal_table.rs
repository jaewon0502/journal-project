use journal_source::fiscal_table::{self as table, RowQuestion, Source};
use journal_source::js::length;
use serde_json::{Value, json};
use std::cell::RefCell;

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    let function = json!({"$function": true});
    let pair = text(args, 0).zip(text(args, 1));
    Some(match name {
        "lookup" => json!(pair.and_then(|(text, query)| table::lookup(text, query))),
        "printedReserveRows" => {
            json!(pair.and_then(|(text, query)| table::printed_reserve_rows(text, query)))
        }
        "printedReserveUses" => {
            let query = text(args, 1)?;
            json!(text(args, 0).and_then(|text| table::printed_reserve_uses(text, query)))
        }
        "rowQuestion" => json!(text(args, 0).and_then(table::row_question).map(|ask| {
            json!({"year": ask.year(), "stage": ask.stage(), "matchingLabel": function, "matches": function})
        })),
        "matchingLabel" => {
            let project_column = args.get(2).is_some_and(|value| value == true);
            json!(pair.and_then(|(query, label)| matching_label(query, label, project_column)))
        }
        "registeredCell" => json!(table::registered_cell(source(args))),
        "registeredRateCell" => json!(table::registered_rate_cell(source(args))),
        "registeredAmountQuestion" => {
            json!(text(args, 0).and_then(table::registered_amount_question).map(|_| function))
        }
        "registeredRateQuestion" => {
            json!(text(args, 0).and_then(table::registered_rate_question).map(|_| function))
        }
        "registeredAmountQuestion()" => {
            let (first, second) = chained(args);
            let ask = text(first, 0).and_then(table::registered_amount_question);
            json!(ask.and_then(|ask| ask.compare(source(second))))
        }
        "registeredRateQuestion()" => {
            let (first, second) = chained(args);
            let ask = text(first, 0).and_then(table::registered_rate_question);
            json!(ask.map(|ask| ask.compare(source(second))))
        }
        _ => return None,
    })
}

/// The match that JavaScript returned from `rowQuestion(query).matchingLabel`.
fn matching_label(query: &str, label: &str, project_column: bool) -> Option<Value> {
    thread_local! {
        // The page asks about every row of a table with the same question.
        static LAST: RefCell<(String, Option<RowQuestion>)> = RefCell::default();
    }
    LAST.with_borrow_mut(|(asked, question)| {
        if asked != query {
            (*asked, *question) = (query.to_owned(), table::row_question(query));
        }
        let question = question.as_ref()?;
        let (text, at) = (question.text(), question.matching_label(label, project_column)?);
        Some(json!({"index": length(&text[..at.start]), "input": text, "text": text[at]}))
    })
}

fn text(args: &[Value], i: usize) -> Option<&str> {
    args.get(i)?.as_str()
}

fn source(args: &[Value]) -> Source<'_> {
    let field = |name| args.first().and_then(|source| source[name].as_str()).unwrap_or_default();
    Source { locator: field("locator"), excerpt: field("excerpt") }
}

fn chained(args: &[Value]) -> (&[Value], &[Value]) {
    let part = |i: usize| args.get(i).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    (part(0), part(1))
}
