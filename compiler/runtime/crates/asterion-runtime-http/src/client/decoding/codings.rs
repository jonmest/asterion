//! Which encodings an answer has.

use asterion_runtime_compress::Encoding;
use hyper::Response;
use hyper::body::Incoming;
use hyper::header::{CONTENT_ENCODING, HeaderValue};

use crate::problems::HttpProblem;

/// The most encodings that an answer may have, as `fetch` of Node allows: each one needs memory of
/// its own, and can make a small body very large.
const MOST: usize = 5;

/// The encodings of the body of `response`, in the order that its header names them, or none if
/// the header names one that the client does not decode. An answer with more than `MOST` is refused.
pub(crate) fn encodings_of(response: &Response<Incoming>) -> Result<Vec<Encoding>, HttpProblem> {
    let values = response.headers().get_all(CONTENT_ENCODING).iter();
    let Ok(texts) = values
        .map(HeaderValue::to_str)
        .collect::<Result<Vec<_>, _>>()
    else {
        return Ok(Vec::new());
    };
    encodings_in(&texts)
}

/// The encodings that the values of a header name.
fn encodings_in(texts: &[&str]) -> Result<Vec<Encoding>, HttpProblem> {
    let tokens = texts.iter().flat_map(|text| text.split(','));
    let named: Vec<&str> = tokens
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect();
    if named.len() > MOST {
        return Err(HttpProblem::NoAnswer(format!(
            "no answer came (too many content-encodings in response: {}, maximum allowed is {MOST})",
            named.len()
        )));
    }
    let known: Option<Vec<Encoding>> = named.into_iter().map(coding_of).collect();
    Ok(known.unwrap_or_default())
}

/// The encoding that `token` names, if the client decodes it.
fn coding_of(token: &str) -> Option<Encoding> {
    if token.eq_ignore_ascii_case("gzip") || token.eq_ignore_ascii_case("x-gzip") {
        return Some(Encoding::Gzip);
    }
    if token.eq_ignore_ascii_case("deflate") {
        return Some(Encoding::ZlibOrDeflate);
    }
    #[cfg(feature = "compression")]
    {
        if token.eq_ignore_ascii_case("br") {
            return Some(Encoding::Brotli);
        }
        if token.eq_ignore_ascii_case("zstd") {
            return Some(Encoding::Zstd);
        }
    }
    None
}

#[cfg(all(test, feature = "compression"))]
mod tests {
    use super::encodings_in;

    // [PRG-16]
    #[test]
    fn an_answer_has_at_most_five_encodings() {
        let five = encodings_in(&["gzip, br", "zstd,, X-GZIP, deflate"]).unwrap();
        assert_eq!(five.len(), 5);
        assert!(encodings_in(&["gzip, br", "zstd, gzip, deflate, br"]).is_err());
        assert!(encodings_in(&["a, b, c, d, e, f"]).is_err());
        assert_eq!(encodings_in(&["gzip, other"]).unwrap(), []);
    }
}
