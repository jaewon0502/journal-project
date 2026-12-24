//! The url crate itself, for comparison with the address parser of the browser.

use serde_json::{Value, json};
use url::form_urlencoded::{Serializer, parse};
use url::{ParseError, Url, quirks};

pub fn answer(name: &str, args: &[Value]) -> Value {
    let Some(address) = args.first() else { return json!({"unported": true}) };
    let result = match name {
        "parse" => split(text(address), args.get(1).and_then(Value::as_str)),
        "setHash" => Url::parse(text(address)).map(|mut url| {
            quirks::set_hash(&mut url, args.get(1).map_or("", text));
            json!(quirks::href(&url))
        }),
        "query" => {
            let query = text(address);
            let query = query.strip_prefix('?').unwrap_or(query);
            Ok(json!(parse(query.as_bytes()).collect::<Vec<_>>()))
        }
        "writeQuery" => {
            let pairs = address.as_array().map_or(&[][..], Vec::as_slice);
            let mut pairs: Vec<_> = pairs.iter().map(|pair| (text(&pair[0]), text(&pair[1]))).collect();
            pairs.sort_by(|(a, _), (b, _)| journal_source::js::compare(a, b));
            Ok(json!(Serializer::new(String::new()).extend_pairs(pairs).finish()))
        }
        _ => return json!({"unported": true}),
    };
    match result {
        Ok(result) => json!({"result": result}),
        Err(_) => json!({"throws": "Invalid URL"}),
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn split(address: &str, base: Option<&str>) -> Result<Value, ParseError> {
    let base = base.map(Url::parse).transpose()?;
    let url = Url::options().base_url(base.as_ref()).parse(address)?;
    Ok(json!({
        "href": quirks::href(&url), "origin": quirks::origin(&url), "protocol": quirks::protocol(&url),
        "username": quirks::username(&url), "password": quirks::password(&url), "host": quirks::host(&url),
        "hostname": quirks::hostname(&url), "port": quirks::port(&url), "pathname": quirks::pathname(&url),
        "search": quirks::search(&url), "hash": quirks::hash(&url),
    }))
}
