use crate::{
    model::Entry,
    otp, privacy,
    ui::{english, tr},
};

/// The palette retains only a descriptor, never a copy of a field value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Secret,
    Account,
    Code,
    Note,
    Title,
}
impl Action {
    const ALL: [Self; 5] = [
        Self::Secret,
        Self::Account,
        Self::Code,
        Self::Note,
        Self::Title,
    ];
    fn available(self, e: &Entry) -> bool {
        e.active()
            && match self {
                Self::Secret => !e.secret.is_empty(),
                Self::Account => !e.account.is_empty(),
                Self::Code => otp::Otp::parse(&e.otp).is_ok(),
                Self::Note => !e.notes.is_empty(),
                Self::Title => true,
            }
    }
    fn name(self, e: &Entry) -> String {
        let field = tr(match self {
            Self::Secret => e.kind.secret(),
            Self::Account => e.kind.account(),
            Self::Code => "验证码",
            Self::Note => "备注",
            Self::Title => "条目名称",
        });
        if english() {
            format!("Copy {field}")
        } else {
            format!("复制{field}")
        }
    }
    pub(super) fn list(e: &Entry, query: &str) -> Vec<(Self, String)> {
        let q = query.trim().to_lowercase();
        Self::ALL
            .into_iter()
            .filter(|a| a.available(e))
            .map(|a| (a, a.name(e)))
            .filter(|(_, s)| s.to_lowercase().contains(&q))
            .collect()
    }
    pub(super) fn copy(self, e: &Entry) -> Option<bool> {
        if !self.available(e) {
            return None;
        }
        let code;
        Some(privacy::copy(match self {
            Self::Secret => &e.secret,
            Self::Account => &e.account,
            Self::Note => &e.notes,
            Self::Title => &e.title,
            Self::Code => {
                code = otp::totp(&e.otp, chrono::Utc::now().timestamp() as u64).ok()?;
                &code
            }
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn note_has_no_login_actions_and_archived_has_none() {
        let mut e = Entry::blank(crate::model::Kind::Note);
        e.notes = "private fixture".into();
        assert_eq!(
            Action::ALL
                .into_iter()
                .filter(|a| a.available(&e))
                .collect::<Vec<_>>(),
            [Action::Note, Action::Title]
        );
        e.archived = true;
        assert!(Action::ALL.iter().all(|a| !a.available(&e)));
    }
}
