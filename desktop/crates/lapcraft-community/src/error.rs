use std::fmt;

use crate::dto::{FieldIssue, ProblemBody};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommunityError {
    Unauthorized,
    AccountSuspended,
    NotFound,
    Validation {
        fields: Vec<FieldIssue>,
        reason: Option<String>,
    },
    Refused {
        code: String,
        reason: Option<String>,
    },
    Unavailable(String),
    Failed(String),
}

impl CommunityError {
    pub fn from_problem(problem: &ProblemBody, status: u16) -> Self {
        let code = if problem.code.trim().is_empty() {
            if status == 401 {
                "unauthorized"
            } else {
                "internal"
            }
        } else {
            problem.code.as_str()
        };
        match code {
            "unauthorized" => Self::Unauthorized,
            "account_suspended" => Self::AccountSuspended,
            "not_found" => Self::NotFound,
            "invalid_request" => Self::Validation {
                fields: problem.fields.clone(),
                reason: problem.reason.clone(),
            },
            other => Self::Refused {
                code: other.to_owned(),
                reason: problem.reason.clone(),
            },
        }
    }

    pub fn from_response(status: u16, body: &[u8]) -> Self {
        if let Ok(problem) = serde_json::from_slice::<ProblemBody>(body) {
            return Self::from_problem(&problem, status);
        }
        if status == 401 {
            return Self::Unauthorized;
        }
        Self::Refused {
            code: "internal".to_owned(),
            reason: None,
        }
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        let message = message.into();
        if message.trim().is_empty() {
            Self::Unavailable("Could not reach the community. Check the server address.".to_owned())
        } else {
            Self::Unavailable(message)
        }
    }

    pub fn code(&self) -> Option<&str> {
        match self {
            Self::Unauthorized => Some("unauthorized"),
            Self::AccountSuspended => Some("account_suspended"),
            Self::NotFound => Some("not_found"),
            Self::Validation { .. } => Some("invalid_request"),
            Self::Refused { code, .. } => Some(code.as_str()),
            Self::Unavailable(_) | Self::Failed(_) => None,
        }
    }

    pub fn display_message(&self) -> String {
        match self {
            Self::Unauthorized => "Sign in to the community again.".to_owned(),
            Self::AccountSuspended => "This account is suspended.".to_owned(),
            Self::NotFound => "That lap is not available.".to_owned(),
            Self::Validation { .. } => "The lap data was rejected.".to_owned(),
            Self::Refused { code, .. } => match code.as_str() {
                "unauthorized" => "Sign in to the community again.".to_owned(),
                "account_suspended" => "This account is suspended.".to_owned(),
                "not_found" => "That lap is not available.".to_owned(),
                "track_required_for_listing" => {
                    "Add a track to list this lap. It was published unlisted.".to_owned()
                }
                "driver_required_for_listing" => {
                    "Add a driver to list this lap. It was published unlisted.".to_owned()
                }
                "bad_telemetry" => {
                    "The telemetry did not pass the check, so the lap is unlisted.".to_owned()
                }
                "bad_clip" => {
                    "The replay was rejected. The lap is published without it.".to_owned()
                }
                "quota_exceeded" => {
                    "This account has no room for another replay. Unpublish a lap first.".to_owned()
                }
                "not_checked" => "Upload the telemetry before publishing.".to_owned(),
                "conflict" => "The lap changed on the server. Try again.".to_owned(),
                "rate_limited" => "Too many requests. Wait a minute.".to_owned(),
                "invalid_request" => "The lap data was rejected.".to_owned(),
                "forbidden" | "not_entitled" => "This account may not do that.".to_owned(),
                other => format!("The community refused the request ({other})."),
            },
            Self::Unavailable(message) | Self::Failed(message) => message.clone(),
        }
    }
}

impl fmt::Display for CommunityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.display_message())
    }
}

impl std::error::Error for CommunityError {}
