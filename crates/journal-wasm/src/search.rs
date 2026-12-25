use journal_review::study::is_measured;
use journal_source::search;
use serde_json::{Value, json};

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    let text = |i: usize| args.get(i)?.as_str();
    let option = |key| args.get(2).and_then(|options| options.get(key));
    Some(match name {
        "coverageNotice" => json!(search::coverage_notice(text(0)?, text(1)?)),
        "search" => {
            let context = match option("articleContext") {
                Some(context) => context.as_str()?,
                None => "",
            };
            let pdf_sha256 = option("pdfSha256").and_then(Value::as_str);
            let find = if is_measured() { search::search_as_measured } else { search::search };
            json!(find(text(0)?, text(1)?, context, pdf_sha256))
        }
        _ => return None,
    })
}
