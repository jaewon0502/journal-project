//! The rules of the controlled study and of the field study.
//!
//! Both measured editors on the page as it was. Later rules offer more verdicts, explain a
//! refusal in other words and read a source more closely, so a page of a study asks for the
//! earlier ones once, when it opens.

use std::cell::Cell;

thread_local! {
    static MEASURED: Cell<bool> = const { Cell::new(false) };
}

/// Keep the rules that the studies were measured with.
pub fn keep_measured_rules() {
    MEASURED.set(true);
}

pub fn is_measured() -> bool {
    MEASURED.get()
}

/// Ask the earlier rules about a record that was made with them.
pub fn under_earlier_rules<T>(ask: impl FnOnce() -> T) -> T {
    let now = MEASURED.replace(true);
    let answer = ask();
    MEASURED.set(now);
    answer
}
