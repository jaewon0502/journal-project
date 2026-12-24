use journal_source::trend::find;
use serde_json::Value;

pub fn call(name: &str, args: &[Value]) -> Option<Value> {
    if name != "find" {
        return None;
    }
    let article = args.get(2).and_then(|options| options.get("articleContext")).and_then(Value::as_str);
    serde_json::to_value(find(args.first()?.as_str()?, args.get(1)?.as_str()?, article.unwrap_or_default()))
        .ok()
}
