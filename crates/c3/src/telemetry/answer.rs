//! The body of an intake's answer, for the requests whose answer decides what is removed here.

use std::io::Read;

/// No answer is near this size; a longer one counts as one without a body.
pub(crate) const ANSWER_MAX: u64 = 65_536;

/// The body of `resp` when it came whole: as long as its `Content-Length` says, at most [`ANSWER_MAX`].
/// The HTTP client takes the end of the connection inside a chunk for the end of the body, so without a
/// length nothing shows that a body is whole (F41-1).
pub(crate) fn whole_body(resp: ureq::Response) -> Option<Vec<u8>> {
    let says: u64 = resp.header("content-length")?.trim().parse().ok()?;
    let mut body = Vec::new();
    let read = resp
        .into_reader()
        .take(ANSWER_MAX + 1)
        .read_to_end(&mut body);
    (read.is_ok() && says <= ANSWER_MAX && body.len() as u64 == says).then_some(body)
}
