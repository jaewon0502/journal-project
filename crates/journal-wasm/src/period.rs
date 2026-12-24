use journal_source::period::{self, Passage, Period};
use serde_json::{Value, json};

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    let text = |i: usize| args.get(i)?.as_str();
    Some(match name {
        "requestedPeriod" => json!(period::requested_period(text(0)?)),
        "dateCell" => json!(period::date_cell(text(0)?)),
        "matchesTablePeriod" => json!(period::matches_table_period(&asked(args.first()?), text(1)?)),
        "different" => {
            let hit = args.get(1)?;
            let context = hit["context"].as_array().map_or(&[][..], Vec::as_slice);
            let context: Option<Vec<_>> = context.iter().map(passage).collect();
            json!(period::different(text(0)?, passage(hit)?, &context?))
        }
        _ => return None,
    })
}

pub fn passage(value: &Value) -> Option<Passage<'_>> {
    Some(Passage {
        paragraph: value["paragraph"].as_u64().and_then(|n| n.try_into().ok()),
        text: value["text"].as_str()?,
    })
}

fn asked(value: &Value) -> Period {
    // JavaScript treats a zero month or day like a missing one.
    let number = |key| value[key].as_u64().filter(|n| *n > 0).and_then(|n| n.try_into().ok());
    Period {
        year: value["year"].as_str().unwrap_or_default().into(),
        month: number("month"),
        day: number("day"),
        explicit: value["explicit"].as_bool().unwrap_or_default(),
        tail: value["tail"].as_str().unwrap_or_default().into(),
    }
}
