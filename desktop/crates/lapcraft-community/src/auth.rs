use std::collections::BTreeMap;

use crate::dto::SignInResponseBody;

pub const OTP_PATH: &str = "/api/auth/email-otp/send-verification-otp";
pub const SIGN_IN_PATH: &str = "/api/auth/sign-in/email-otp";
pub const SIGN_OUT_PATH: &str = "/api/auth/sign-out";

pub fn extract_auth_token(headers: &BTreeMap<String, String>, body: &[u8]) -> Option<String> {
    if let Some(token) = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("set-auth-token"))
        .map(|(_, value)| value.trim())
        .filter(|value| !value.is_empty())
    {
        return Some(token.to_owned());
    }
    serde_json::from_slice::<SignInResponseBody>(body)
        .ok()
        .and_then(|response| response.token)
        .map(|token| token.trim().to_owned())
        .filter(|token| !token.is_empty())
}
