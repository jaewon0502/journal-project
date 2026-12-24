use crate::{Answer, Args, Failure, value};
use journal_review::article_rubric::{
    AssessmentInput, DIMENSIONS, DRAFT_FIELDS, DraftInput, SEVERITY_LABELS, SavedAssessment, VERSION, bind,
    carry, copy_fields, evaluate, matches, restore_draft, save,
};
use journal_review::source::Source;

pub fn call(name: &str, args: Args) -> Answer {
    let sources = || args.typed::<Vec<Source>>(1);
    match name {
        "version" => value(VERSION),
        "severityLabels" => value(SEVERITY_LABELS),
        "dimensions" => value(DIMENSIONS),
        "draftFields" => value(DRAFT_FIELDS),
        "bind" => value(bind(&args.typed(0)?)),
        "matches" => value(matches(args.value(0).as_str().unwrap_or_default(), &args.typed(1)?)),
        "save" => {
            let input = AssessmentInput::read(args.value(2));
            value(save(&args.typed(0)?, &sources()?, input.as_ref())?)
        }
        "evaluate" => {
            value(evaluate(&args.typed(0)?, &sources()?, SavedAssessment::read(args.value(2)).as_ref()))
        }
        "carry" => {
            let (saved, draft) = (SavedAssessment::read(args.value(2)), DraftInput::read(args.value(3)));
            value(carry(&args.typed(0)?, &args.typed(1)?, saved.as_ref(), &draft))
        }
        "copyFields" => value(copy_fields(args.value(0))),
        "restoreDraft" => {
            let (draft, saved) = (DraftInput::read(args.value(2)), SavedAssessment::read(args.value(3)));
            value(restore_draft(&args.typed(0)?, &sources()?, &draft, saved.as_ref()))
        }
        _ => Err(Failure::Unported),
    }
}
