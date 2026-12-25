use crate::{Answer, Args, Failure, value};
use journal_review::address::{is_mock, pdf_page_in_locator, source_target, without_access};
use journal_review::clock::Timestamp;
use journal_review::decision::{
    DecisionInput, can_hold_another_source, needs_another_source, needs_record_check, retold_speech_caution,
};
use journal_review::error::Error;
use journal_review::filing::{FilingSource, filing_source_caution};
use journal_review::numbers::{NumberCheck, article_year, unsupported_numbers};
use journal_review::receipt::{SOURCES_CHANGED, SavedReceipt, decide, refused_field};
use journal_review::report::{Row, marked_sources, prepare};
use journal_review::source::{Catalog, Source, SourceInput, same_source_document, validate_pdf_binding};
use journal_review::study::keep_measured_rules;
use journal_review::{digest_value, other_speakers};
use journal_source::digest::sha256_text;
use serde_json::{Value, json};

pub fn call(name: &str, args: Args) -> Answer {
    match name {
        "prepare" | "report" => {
            let none = json!([]);
            let receipts = SavedReceipt::read_all(args.get(2).unwrap_or(&none))?;
            let Some(article) = args.value(0).as_str() else {
                return Err(Error::Refused("기사 본문과 검토 기록의 형식을 확인하세요.".into()).into());
            };
            value(prepare(article, &Catalog::read(args.get(1).unwrap_or(&none))?, &receipts))
        }
        // Rust has no clock in the page, so the time is the last argument.
        "decide" => {
            let catalog = Catalog::read(args.get(2).unwrap_or(&json!([])))?;
            // The original refuses a missing row like one that was made with other sources.
            if args.value(0)["sourceKey"].as_str() != Some(catalog.key()) {
                return Err(Error::Refused(SOURCES_CHANGED.into()).into());
            }
            let decision = DecisionInput::read(args.value(1));
            let now = Timestamp(args.typed(3)?);
            value(decide(&args.typed::<Row>(0)?, &decision, &catalog, now)?)
        }
        "refusedField" => {
            let catalog = Catalog::read(args.value(2))?;
            value(refused_field(&args.typed::<Row>(0)?, &DecisionInput::read(args.value(1)), &catalog))
        }
        "markedSources" => {
            let article: String = args.typed(0)?;
            value(marked_sources(&article, &Catalog::read(args.value(1))?, &args.typed(2)?))
        }
        "reportsSpeech" => value(needs_another_source(&args.typed::<String>(0)?)),
        "citesRecord" => value(can_hold_another_source(&args.typed::<String>(0)?)),
        "retoldSpeechCaution" => value(retold_speech_caution(&args.typed::<String>(0)?)),
        "needsRecordCheck" => value(needs_record_check(&args.typed::<String>(0)?)),
        "filingSourceCaution" if args.value(1).is_null() => Ok(Value::Null),
        "filingSourceCaution" => {
            let source: FilingSource = args.typed(1)?;
            value(filing_source_caution(args.value(0).as_str().unwrap_or_default(), &source))
        }
        "sourceTarget" => value(source_target(SourceInput::read(args.value(0)).location())?),
        "validatePdfBinding" => {
            // An argument left out differs from `null`.
            let hash = if args.get(0).is_some() { args.typed(0)? } else { Default::default() };
            validate_pdf_binding(&hash, &args.typed(1)?)?;
            Ok(json!({"$undefined": true}))
        }
        "withoutAccess" => value(args.value(0).as_str().and_then(without_access)),
        "isMock" => value(is_mock_source(args.value(0))),
        "pdfPageInLocator" => {
            value(pdf_page_in_locator(&args.typed::<String>(0)?, &args.typed::<String>(1)?))
        }
        "sameSourceDocument" => {
            let sources: Vec<Source> = args.typed(0)?;
            value(same_source_document(&sources, &args.typed(1)?, &args.typed(2)?)?)
        }
        "unsupportedNumbers" => value(number_check(&args)?.unsupported),
        "numberCheck" => value(number_check(&args)?),
        "otherSpeakers" => value(other_speakers(&args.typed::<String>(0)?, &args.typed::<Vec<String>>(1)?)),
        "articleYear" => value(args.value(0).as_str().and_then(article_year)),
        "digestValue" => Ok(digest_value(args.value(0)).into()),
        // The answers of `prepare` and `decide` rest on it, for as long as the page is open.
        "keepMeasuredRules" => {
            keep_measured_rules();
            Ok(Value::Null)
        }
        "sha256Text" => Ok(sha256_text(&args.typed::<String>(0)?).into()),
        _ => Err(Failure::Unported),
    }
}

fn number_check(args: &Args) -> Result<NumberCheck, Failure> {
    let date = args.value(2).as_str();
    Ok(unsupported_numbers(&args.typed::<String>(0)?, &args.typed::<Vec<String>>(1)?, date))
}

pub fn is_mock_source(source: &Value) -> bool {
    is_mock(source["url"].as_str(), source["originUrl"].as_str())
}

#[cfg(test)]
mod tests {
    use crate::answer;
    use serde_json::json;

    #[test]
    fn the_number_check_has_two_names() {
        let args = [json!("참여자는 50명이다."), json!(["참여자 40명"])];
        let answer = |name| answer("factcheck-engine", name, &args);
        let found = json!([{"start": 5, "end": 8, "text": "50명", "reason": "missing"}]);
        assert_eq!(answer("numberCheck"), json!({"result": {"unsupported": found, "calculated": []}}));
        assert_eq!(answer("unsupportedNumbers"), json!({"result": found}));
    }
}
