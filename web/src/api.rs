//! 🔌 Calls to the server.
//!
//! The page lives at `/u/<token>/`, so every call goes to `/u/<token>/api/…`. Answers are
//! `{"ok": …}` or `{"error": {"kind", "message"}}`.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApiError {
    pub kind: String,
    pub message: String,
}

impl ApiError {
    fn new(kind: &str, message: impl Into<String>) -> Self {
        Self { kind: kind.to_string(), message: message.into() }
    }
}

/// `/u/<token>` from the page's path.
pub fn base_path(pathname: &str) -> Result<String, ApiError> {
    let mut parts = pathname.trim_start_matches('/').split('/');
    match (parts.next(), parts.next()) {
        (Some("u"), Some(token)) if !token.is_empty() => Ok(format!("/u/{token}")),
        _ => Err(ApiError::new("not_found", "Open the board from your personal link.")),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
enum Answer {
    #[serde(rename = "ok")]
    Ok(Value),
    #[serde(rename = "error")]
    Error(ApiError),
}

/// The value inside an answer's `ok`, or its error.
pub fn decode<T: DeserializeOwned>(body: &str) -> Result<T, ApiError> {
    let answer: Answer = serde_json::from_str(body)
        .map_err(|error| ApiError::new("bad_answer", format!("The server answered oddly: {error}")))?;
    match answer {
        Answer::Ok(value) => serde_json::from_value(value)
            .map_err(|error| ApiError::new("bad_answer", format!("The server answered oddly: {error}"))),
        Answer::Error(error) => Err(error),
    }
}

fn page_base() -> Result<String, ApiError> {
    let pathname = web_sys::window()
        .and_then(|window| window.location().pathname().ok())
        .ok_or_else(|| ApiError::new("browser", "The page has no address."))?;
    base_path(&pathname)
}

async fn fetch_text(method: &str, url: &str, body: Option<&str>) -> Result<String, ApiError> {
    let offline = |_| ApiError::new("offline", "Can't reach the server.");
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    if let Some(body) = body {
        let headers = web_sys::Headers::new().map_err(offline)?;
        headers.set("Content-Type", "application/json").map_err(offline)?;
        init.set_headers(&headers);
        init.set_body(&wasm_bindgen::JsValue::from_str(body));
    }
    let request = web_sys::Request::new_with_str_and_init(url, &init).map_err(offline)?;
    let window = web_sys::window().ok_or_else(|| ApiError::new("browser", "The page has no window."))?;
    let response: web_sys::Response =
        JsFuture::from(window.fetch_with_request(&request)).await.map_err(offline)?.unchecked_into();
    let text = JsFuture::from(response.text().map_err(offline)?).await.map_err(offline)?;
    Ok(text.as_string().unwrap_or_default())
}

/// Runs a store method.
pub async fn call<T: DeserializeOwned>(method: &str, arguments: Value) -> Result<T, ApiError> {
    let url = format!("{}/api/call/{method}", page_base()?);
    decode(&fetch_text("POST", &url, Some(&arguments.to_string())).await?)
}

/// Who the link belongs to.
pub async fn me() -> Result<crate::model::Me, ApiError> {
    let url = format!("{}/api/me", page_base()?);
    decode(&fetch_text("GET", &url, None).await?)
}

/// Everyone on the team, by name and role.
pub async fn team() -> Result<Vec<crate::model::Teammate>, ApiError> {
    let url = format!("{}/api/team", page_base()?);
    decode(&fetch_text("GET", &url, None).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_find_the_personal_base_in_the_page_path() {
        assert_eq!(base_path("/u/abc123/").unwrap(), "/u/abc123");
        assert_eq!(base_path("/u/abc123").unwrap(), "/u/abc123");
        assert_eq!(base_path("/u/abc123/anything").unwrap(), "/u/abc123");
    }

    #[test]
    fn should_refuse_a_path_without_a_token() {
        let refused = ApiError::new("not_found", "Open the board from your personal link.");

        assert_eq!(base_path("/"), Err(refused.clone()));
        assert_eq!(base_path("/u/"), Err(refused.clone()));
        assert_eq!(base_path("/assets/index.html"), Err(refused));
    }

    #[test]
    fn should_decode_an_ok_answer() {
        assert_eq!(decode::<Vec<i64>>(r#"{"ok":[1,2]}"#), Ok(vec![1, 2]));
    }

    #[test]
    fn should_decode_an_error_answer() {
        assert_eq!(
            decode::<Vec<i64>>(r#"{"error":{"kind":"forbidden","message":"Only an admin can use 'x'."}}"#),
            Err(ApiError::new("forbidden", "Only an admin can use 'x'."))
        );
    }

    #[test]
    fn should_report_an_answer_it_cannot_read() {
        assert_eq!(decode::<Vec<i64>>("<html>").unwrap_err().kind, "bad_answer");
        assert_eq!(decode::<Vec<i64>>(r#"{"ok":"text"}"#).unwrap_err().kind, "bad_answer");
    }
}
