//! The page's two live regions: one polite and one assertive, which carry every toast, flash
//! and refusal to a screen reader (the classic `announce(text, assertive)`; its `jd-sr`
//! regions with `role="status"` / `role="alert"`). A repeat of the same words still speaks:
//! the classic flips a zero-width mark on the text, and so does this.

use std::collections::HashMap;

const MARK: char = '\u{200b}';

/// What the two regions hold.
#[derive(Debug, Clone, Default)]
pub struct Announcer {
    /// The polite region's words.
    pub msg: String,
    /// The assertive region's words.
    pub err: String,
    /// What each watched place said last (so the same words are spoken once).
    seen: HashMap<&'static str, String>,
    /// The place that wrote each region last.
    msg_by: Option<&'static str>,
    err_by: Option<&'static str>,
}

impl Announcer {
    /// Says `text` in the polite region, or in the assertive one.
    pub fn announce(&mut self, text: &str, assertive: bool) {
        let slot = if assertive { &mut self.err } else { &mut self.msg };
        let prev = slot.clone();
        let t = text.to_string();
        // the same words again: add the mark (and take it off the next time)
        *slot = if prev.trim_end_matches(MARK) == t && !prev.ends_with(MARK) { format!("{t}{MARK}") } else { t };
    }

    /// Speaks what a place on the page says now, once: nothing is said while it says
    /// nothing, and the same words are not said again until it has said something else (or
    /// nothing).
    pub fn watch(&mut self, key: &'static str, now: Option<(String, bool)>) {
        match now {
            None => {
                // a closed message is not left in the accessibility tree
                if self.seen.remove(key).is_some() {
                    if self.msg_by == Some(key) {
                        self.msg.clear();
                        self.msg_by = None;
                    }
                    if self.err_by == Some(key) {
                        self.err.clear();
                        self.err_by = None;
                    }
                }
            }
            Some((text, assertive)) => {
                if self.seen.get(key) != Some(&text) {
                    self.seen.insert(key, text.clone());
                    self.announce(&text, assertive);
                    if assertive {
                        self.err_by = Some(key);
                    } else {
                        self.msg_by = Some(key);
                    }
                }
            }
        }
    }
}
