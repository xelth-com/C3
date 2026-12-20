//! The body of an intake's answer, for the requests whose answer decides what is removed here.

use std::io::Read;

/// No answer is near this size; a longer one counts as one without a body.
pub(crate) const ANSWER_MAX: u64 = 65_536;

/// The body of `resp` when it came whole: as long as its `Content-Length` says, at most [`ANSWER_MAX`].
/// The HTTP client takes the end of the connection inside a chunk for the end of the body, so a body sent
/// in chunks is never known to be whole, whatever length is named beside it (F41-1). `ureq` is built without
/// `gzip` and `brotli`: with either it takes the length off a compressed answer, and none would count as whole.
pub(crate) fn whole_body(resp: ureq::Response) -> Option<Vec<u8>> {
    if resp.has("transfer-encoding") {
        return None;
    }
    let says: u64 = match resp.all("content-length")[..] {
        [one] if one.trim().bytes().all(|b| b.is_ascii_digit()) => one.trim().parse().ok()?,
        _ => return None,
    };
    let mut body = Vec::new();
    let read = resp
        .into_reader()
        .take(ANSWER_MAX + 1)
        .read_to_end(&mut body);
    (read.is_ok() && says <= ANSWER_MAX && body.len() as u64 == says).then_some(body)
}
