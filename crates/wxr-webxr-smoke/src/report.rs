//! The page verdict, and the lines it is made of.
//!
//! Kept out of `lib` for the file-size limit: a line goes to the console, to the server and to the page, and
//! that is a small module of its own rather than a preamble to the loop.

use super::*;

/// One line, on the page, in the console, and at the server that served it.
///
/// The server is the one that matters: a page's console needs a window opened at the right moment to be read,
/// and whatever drives the browser is another moving part between a test and its result. A beacon is
/// fire-and-forget and has no promise to wait for.
pub(super) fn say(line: &str) {
    web_sys::console::log_1(&JsValue::from_str(line));
    if let Some(window) = web_sys::window() {
        // Fire and forget: the promise is not awaited, because a log line is not worth a frame.
        let init = web_sys::RequestInit::new();
        init.set_method("POST");
        init.set_body(&JsValue::from_str(line));
        let _ = window.fetch_with_str_and_init("/log", &init);
        if let Some(log) = window.document().as_ref().and_then(log_element) {
            let before = log.inner_text();
            log.set_inner_text(&format!("{before}{line}\n"));
        }
    }
}

/// Where the lines go on the page, made the first time one is printed.
///
/// An element of its own rather than the body, which is where this used to write: `set_inner_text` on a
/// node replaces *everything in it*, so the button that had just been appended to the body was gone by the
/// time the line saying it was waiting had been printed - and the run that needed it to be pressed found a
/// page with nothing to press.
fn log_element(document: &web_sys::Document) -> Option<web_sys::HtmlElement> {
    let element = match document.get_element_by_id("log") {
        Some(element) => element,
        None => {
            let element = document.create_element("pre").ok()?;
            element.set_id("log");
            document.body()?.append_child(&element).ok()?;
            element
        }
    };
    element.dyn_into().ok()
}

/// A run that did not draw, said once and in the one place a driver looks.
///
/// The smoke page has exactly two verdicts, `done` and `FAILED`, and both are lines on the record rather than
/// a status read out of the page: a driver that had to ask the DOM would be a driver that could be reading a
/// page that had not started yet.
pub(super) fn fail(reason: &str) {
    say(&format!("FAILED: {reason}"));
}
