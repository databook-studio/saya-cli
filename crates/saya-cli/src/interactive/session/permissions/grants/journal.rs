//! The failed-journal wording every journaling site renders.

/// How a failed journal write is said — the one wording every journaling
/// site renders, so the two surfaces cannot drift. The consent always
/// stands; only the audit line is missing.
pub(crate) fn journal_warning(error: &saya_store::StoreError) -> String {
    format!(
        "warning: the session journal could not record this ({error}) — the grant stands, \
         but the audit line is missing"
    )
}
