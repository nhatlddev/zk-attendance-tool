//! Query-string parsing with percent-decoding.

use crate::error::ApiError;

/// Parse a query string into `(name, value)` pairs, percent-decoding both.
pub fn parse_query(query: &str) -> Result<Vec<(String, String)>, ApiError> {
    let mut params = Vec::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        params.push((percent_decode(name)?, percent_decode(value)?));
    }
    Ok(params)
}

/// First non-empty value of parameter `name`, if present.
pub fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
        .filter(|value| !value.is_empty())
}

fn percent_decode(raw: &str) -> Result<String, ApiError> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                let hex = raw
                    .get(i + 1..i + 3)
                    .ok_or_else(|| ApiError::bad_request("invalid percent-encoding in query"))?;
                let byte = u8::from_str_radix(hex, 16)
                    .map_err(|_| ApiError::bad_request("invalid percent-encoding in query"))?;
                out.push(byte);
                i += 3;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| ApiError::bad_request("query is not valid UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_query_string() {
        let params =
            parse_query("range=192.168.1.0%2F24&from=2026-12-01+08%3A00%3A00&empty=").unwrap();
        assert_eq!(param(&params, "range"), Some("192.168.1.0/24"));
        assert_eq!(param(&params, "from"), Some("2026-12-01 08:00:00"));
        assert_eq!(param(&params, "empty"), None);
        assert_eq!(param(&params, "missing"), None);
        assert!(parse_query("range=%zz").is_err());
        assert!(parse_query("range=%2").is_err());
    }
}
