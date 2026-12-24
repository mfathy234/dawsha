//! SQL Server authentication field parsing.

/// Parses SQL Server Windows credentials the same way as Dawsha 1.
pub fn windows_account(account: &str) -> (String, String) {
    if let Some((domain, user)) = account.split_once('\\') {
        return (domain.into(), user.into());
    }
    if let Some((user, domain)) = account.split_once('@') {
        return (domain.into(), user.into());
    }
    (String::new(), account.into())
}
