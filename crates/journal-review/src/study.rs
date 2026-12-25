//! The rules of the controlled study and of the field study.
//!
//! Both measured editors on the page as it was. Later rules offer more verdicts and explain a
//! refusal in other words, so a page of a study asks for the earlier ones once, when it opens.

use std::cell::Cell;

thread_local! {
    static MEASURED: Cell<bool> = const { Cell::new(false) };
}

/// Keep the rules that the studies were measured with.
pub fn keep_measured_rules() {
    MEASURED.set(true);
}

/// Whether this page keeps the earlier rules.
pub fn is_measured() -> bool {
    MEASURED.get()
}

/// Ask the earlier rules about a record that was made with them.
pub(crate) fn under_earlier_rules<T>(ask: impl FnOnce() -> T) -> T {
    let now = MEASURED.replace(true);
    let answer = ask();
    MEASURED.set(now);
    answer
}

/// Run a test with the rules of a study. The flag stays with the thread of the test.
#[cfg(test)]
pub(crate) fn with_measured_rules(test: impl FnOnce() + Send + 'static) {
    let thread = std::thread::spawn(|| {
        keep_measured_rules();
        test();
    });
    assert!(thread.join().is_ok());
}
