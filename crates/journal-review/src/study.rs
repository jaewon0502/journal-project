//! The rules of the controlled study and of the field study, see `journal_source::study`.

pub use journal_source::study::keep_measured_rules;
pub(crate) use journal_source::study::{is_measured, under_earlier_rules};

/// Run a test with the rules of a study. The flag stays with the thread of the test.
#[cfg(test)]
pub(crate) fn with_measured_rules(test: impl FnOnce() + Send + 'static) {
    let thread = std::thread::spawn(|| {
        keep_measured_rules();
        test();
    });
    assert!(thread.join().is_ok());
}
