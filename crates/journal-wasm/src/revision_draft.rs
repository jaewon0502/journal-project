use crate::{Answer, Args, Failure, value};
use journal_review::error::Error;
use journal_review::report::Report;
use journal_review::revision_draft::{apply, proposals};

pub fn call(name: &str, args: Args) -> Answer {
    match name {
        "proposals" => value(proposals(&report(&args)?)?),
        "apply" => {
            // The original refuses an empty selection before it reads the report.
            let is_empty = args.value(1).as_array().is_none_or(Vec::is_empty);
            let report = if is_empty { Report::default() } else { report(&args)? };
            value(apply(&report, args.value(1))?)
        }
        _ => Err(Failure::Unported),
    }
}

fn report(args: &Args) -> Result<Report, Failure> {
    let report = args.value(0);
    if !report["article"].is_string() || !report["rows"].is_array() {
        return Err(Error::Refused("현재 기사에서 검토 결과를 다시 여세요.".into()).into());
    }
    args.typed(0)
}
