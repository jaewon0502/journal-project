use journal_source::fiscal::{self, Stage};
use serde_json::{Value, json};

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    let first = args.first().and_then(Value::as_str);
    let text = first.unwrap_or_default();
    Some(match name {
        "otherExecutionMeasure" => json!(fiscal::other_execution_measure(text)),
        "stages" => json!({"$set": fiscal::stages(text)}),
        "request" => json!(fiscal::request(text)),
        "years" => json!({"$set": fiscal::years(first?)}),
        "project" => json!(fiscal::project(text)),
        "clauses" => fiscal::clauses(first?)
            .into_iter()
            .map(|c| json!({"text": c.text, "project": c.project, "years": {"$set": c.years}, "stage": c.stage}))
            .collect(),
        // `Stage` has no value for an unknown name. JavaScript prints `undefined` there.
        "gap" => match stage(text) {
            Some(stage) => json!(fiscal::gap(stage)),
            None => json!(fiscal::gap(Stage::Budget).replacen(fiscal::label(Stage::Budget), "undefined", 1)),
        },
        "label" => stage(text).map_or(json!({"$undefined": true}), |stage| json!(fiscal::label(stage))),
        _ => return None,
    })
}

fn stage(name: &str) -> Option<Stage> {
    use Stage::*;
    [Request, Proposal, Approved, Spent, Budget, Difference, ExecutionRate]
        .into_iter()
        .find(|stage| json!(stage) == name)
}
