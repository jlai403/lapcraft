use lapcraft_community::{CommunityApi, CommunityError};

use crate::secrets::CommunitySession;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountIdentity {
    Resolved(String),
    SignedOut,
    Unavailable(String),
}

impl AccountIdentity {
    pub fn account_id(&self) -> Option<&str> {
        match self {
            Self::Resolved(id) => Some(id),
            _ => None,
        }
    }
}

pub fn resolve_account_id(api: &dyn CommunityApi, session: &CommunitySession) -> AccountIdentity {
    if let Some(id) = session.account_id() {
        return AccountIdentity::Resolved(id);
    }
    if session.token().is_none() {
        return AccountIdentity::SignedOut;
    }
    match api.me() {
        Ok(profile) => {
            session.save_account_id(&profile.id);
            AccountIdentity::Resolved(profile.id)
        }
        Err(CommunityError::Unauthorized) => {
            session.clear();
            AccountIdentity::SignedOut
        }
        Err(error) => AccountIdentity::Unavailable(error.display_message()),
    }
}

pub fn ensure_account_id(api: &dyn CommunityApi, session: &CommunitySession) -> Option<String> {
    match resolve_account_id(api, session) {
        AccountIdentity::Resolved(id) => Some(id),
        AccountIdentity::SignedOut | AccountIdentity::Unavailable(_) => None,
    }
}
