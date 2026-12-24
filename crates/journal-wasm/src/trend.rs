use journal_source::trend::find;
use serde_json::Value;

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    if name != "find" {
        return None;
    }
    let article = match args.get(2).and_then(|options| options.get("articleContext")) {
        Some(article) => article.as_str()?,
        None => "",
    };
    serde_json::to_value(find(args.first()?.as_str()?, args.get(1)?.as_str()?, article)).ok()
}
