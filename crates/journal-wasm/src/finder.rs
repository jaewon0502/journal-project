use journal_source::finder::{self, FiscalTarget, Options};
use journal_source::search;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    let text = |i: usize| args.get(i)?.as_str();
    Some(match name {
        "find" => find(text(0)?, text(1)?, args.get(2).unwrap_or(&Value::Null))?,
        "tableAmbiguities" => json!(finder::table_ambiguities(text(0)?, text(1)?)),
        "joinedColumns" => json!(finder::joined_columns(text(0)?)),
        "passageQuery" => json!(finder::passage_query(text(0)?)),
        "qualifyingLines" => {
            let offered = Vec::deserialize(args.get(2)?).ok()?;
            json!(finder::qualifying_lines(text(0)?, text(1)?, &offered))
        }
        "sourceRows" => json!(finder::source_rows(text(0)?)),
        "withSourcePhrase" => {
            let answer = search::Answer::deserialize(args.get(3)?).ok()?;
            let keep = args.get(4).is_some_and(|options| options["keepPublisherTag"] == true);
            json!(search::with_source_phrase(text(0)?, text(1)?, text(2)?, answer, keep))
        }
        _ => return None,
    })
}

fn find(document: &str, query: &str, options: &Value) -> Option<Value> {
    let cell = Option::deserialize(&options["matrixCell"]).ok()?;
    let navigation = Option::deserialize(&options["matrixNavigation"]).ok()?;
    let targets = options["fiscalTargets"]["$map"].as_array();
    let targets: Option<HashMap<_, _>> = match targets {
        Some(targets) => Some(targets.iter().map(fiscal_target).collect::<Option<_>>()?),
        None => None,
    };
    // JSON holds no function. The page sends the texts of the rows that its filter accepts.
    let accepted: Option<HashSet<&str>> =
        options["passageFilter"].as_array().map(|texts| texts.iter().filter_map(Value::as_str).collect());
    let filter: &dyn Fn(&str) -> bool =
        &|text| accepted.as_ref().is_some_and(|accepted| accepted.contains(text));
    let hits = finder::find(
        document,
        query,
        Options {
            include_context: options["includeContext"] == true,
            matrix_cell: cell.as_ref(),
            matrix_navigation: navigation.as_ref(),
            fiscal_targets: targets.as_ref(),
            industry_context: options["industryContext"].as_str().unwrap_or_default(),
            passage_filter: accepted.as_ref().map(|_| filter),
            ..Options::default()
        },
    );
    Some(json!(hits))
}

fn fiscal_target(entry: &Value) -> Option<(usize, FiscalTarget)> {
    let target = &entry[1];
    let target = FiscalTarget {
        rank: usize::deserialize(&target["rank"]).ok()?,
        text: target["text"].as_str()?.into(),
        stage: Option::deserialize(&target["stage"]).ok()?,
    };
    Some((usize::deserialize(&entry[0]).ok()?, target))
}
