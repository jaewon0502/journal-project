use crate::{Answer, Args, Failure, value};
use journal_review::field_citation::{Citation, decode, encode, from_source, registered};
use journal_review::source::SourceInput;

pub fn call(name: &str, args: Args) -> Answer {
    match name {
        "fromSource" => value(from_source(&SourceInput::read(args.value(0)))?),
        "encode" => value(encode(&args.typed::<Citation>(0)?)),
        "decode" => value(decode(args.value(0).as_str().unwrap_or_default())?),
        "registered" => value(registered(args.value(0))?),
        _ => Err(Failure::Unported),
    }
}
