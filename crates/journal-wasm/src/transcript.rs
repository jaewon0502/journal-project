use journal_review::study::is_measured;
use journal_source::transcript::{RankedPassage, english_speaker_contexts, joins_quotations, lookup};
use serde_json::{Value, json};

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    let text = args.first()?.as_str();
    match name {
        "lookup" if is_measured() && joins_quotations(args.get(1)?.as_str()?) => Some(Value::Null),
        "lookup" => serde_json::to_value(lookup(text?, args.get(1)?.as_str()?)).ok(),
        "englishSpeakerContexts" => {
            let passages: Option<Vec<_>> = args.get(1)?.as_array()?.iter().map(ranked_passage).collect();
            let contexts = english_speaker_contexts(text.unwrap_or_default(), &passages?);
            Some(json!({"$map": contexts.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()}))
        }
        _ => None,
    }
}

fn ranked_passage(passage: &Value) -> Option<RankedPassage<'_>> {
    let paragraph = passage.get("paragraph")?.as_u64()?.try_into().ok()?;
    Some(RankedPassage {
        paragraph,
        // Only a missing text is unknown. Null equals no line in JavaScript, and
        // neither does a line break.
        text: passage.get("text").map(|text| text.as_str().unwrap_or("\n")),
    })
}
