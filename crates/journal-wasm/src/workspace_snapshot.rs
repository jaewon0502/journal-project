use crate::factcheck_engine::is_mock_source;
use crate::{Answer, Args, Failure, value};
use journal_review::receipt::{Receipt, SavedReceipt};
use journal_review::source::{Catalog, Source, SourceInput};
use journal_review::workspace_snapshot::{
    DecisionDraft, SCHEMA, SOURCE_FIELDS, WorkFile, active_report, blind_tag, draft_changes_saved,
    has_source_draft, independent_input, read, review, source_defaults, source_identities, source_identity,
};
use serde::Deserialize;
use serde_json::json;

pub fn call(name: &str, args: Args) -> Answer {
    match name {
        "schema" => value(SCHEMA),
        "sourceFields" => value(SOURCE_FIELDS),
        "sourceDefaults" => value(source_defaults(&SourceInput::read(args.value(0)))?),
        "sourceIdentity" => value(source_identity(&args.typed(0)?)?),
        "sourceIdentities" => value(source_identities(&args.typed::<Vec<_>>(0)?)?),
        "sourceInput" => value(args.typed::<Source>(0)?),
        "isMock" => value(is_mock_source(args.value(0))),
        "validateWork" => {
            WorkFile::read(args.value(0))?;
            Ok(json!({"$undefined": true}))
        }
        "hasSourceDraft" => {
            let work = WorkFile::read(args.value(0)).map_err(|error| Failure::Untyped(error.to_string()))?;
            value(has_source_draft(&work)?)
        }
        "activeReport" => {
            let receipts = SavedReceipt::read_all(args.value(2))?;
            let article: String = args.typed(0)?;
            let entries = args.value(3)["$map"].as_array().ok_or(Failure::Untyped("argument 3".into()))?;
            let draft = |entry: &serde_json::Value| {
                Some((entry[0].as_str()?.to_owned(), DecisionDraft::deserialize(&entry[1]).ok()?))
            };
            let drafts = entries.iter().filter_map(draft).collect();
            value(active_report(&article, &Catalog::read(args.value(1))?, &receipts, &drafts))
        }
        "draftChangesRecord" => {
            let Some(draft) = args.get(0).filter(|draft| !draft.is_null()) else { return value(false) };
            // The page also passes receipts that a report did not accept.
            let previous: DecisionDraft = args.get(1).map(|_| args.typed(1)).transpose()?.unwrap_or_default();
            let draft = DecisionDraft::deserialize(draft).map_err(|e| Failure::Untyped(e.to_string()))?;
            value(draft_changes_saved(&draft, &previous))
        }
        "sameRecord" => value(args.typed::<Receipt>(0)?.same_record(&args.typed(1)?)),
        "review" => {
            let sources: Vec<Source> = args.typed(1)?;
            value(review(&args.typed(0)?, &sources, args.value(2), args.value(3)))
        }
        "read" => value(read(args.value(0))?),
        "independentInput" => value(independent_input(args.value(0))?),
        "blindTag" => value(blind_tag(args.value(0))),
        _ => Err(Failure::Unported),
    }
}
