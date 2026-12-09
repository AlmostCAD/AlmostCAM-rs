//! The skip links: buttons hidden until a key brings the keyboard to them, which take the
//! keyboard to a part of the page (the classic's `skipLinks`, by tab).

use crate::ui::Tab;

/// Where a skip link takes the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    Properties,
    Preview,
    JobItems,
    Sheet,
    CutOrder,
    Page,
}

/// The links of a tab, in the classic's order and words: the Takeoff with items has three,
/// the Nest with a job has two, every other page (and an empty job) has the one.
pub fn links(tab: Tab, empty_job: bool) -> Vec<(Skip, &'static str)> {
    match tab {
        Tab::Takeoff if !empty_job => vec![
            (Skip::Properties, "SKIP TO THE PROPERTIES"),
            (Skip::Preview, "SKIP TO THE PREVIEW"),
            (Skip::JobItems, "SKIP TO THE JOB ITEMS"),
        ],
        Tab::Nest if !empty_job => vec![(Skip::Sheet, "SKIP TO THE SHEET"), (Skip::CutOrder, "SKIP TO THE CUT ORDER")],
        _ => vec![(Skip::Page, "SKIP TO THE PAGE")],
    }
}
