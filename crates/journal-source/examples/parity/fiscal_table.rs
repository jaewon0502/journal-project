use journal_source::fiscal_table::{self as table, Source};
use serde_json::{Value, json};

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    let function = json!({"$function": true});
    Some(match name {
        "lookup" => {
            json!(text(args, 0).zip(text(args, 1)).and_then(|(text, query)| table::lookup(text, query)))
        }
        "printedReserveRows" => {
            json!(
                text(args, 0)
                    .zip(text(args, 1))
                    .and_then(|(text, query)| table::printed_reserve_rows(text, query))
            )
        }
        "printedReserveUses" => {
            json!(
                text(args, 0)
                    .zip(text(args, 1))
                    .and_then(|(text, query)| table::printed_reserve_uses(text, query))
            )
        }
        "rowQuestion" => json!(text(args, 0).and_then(table::row_question).map(|ask| {
            json!({"year": ask.year(), "stage": ask.stage(), "matchingLabel": function, "matches": function})
        })),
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
