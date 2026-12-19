use crate::IdentityError;

pub fn normalize_email(raw: &str) -> Result<String, IdentityError> {
    let email = raw.trim().to_lowercase();
    let mut parts = email.split('@');
    let valid = email.len() <= 254
        && !email.chars().any(|c| c.is_control() || c.is_whitespace())
        && matches!(parts.next(), Some(local) if !local.is_empty())
        && matches!(parts.next(), Some(domain) if !domain.is_empty())
        && parts.next().is_none();
    if valid {
        Ok(email)
    } else {
        Err(invalid("invalid email"))
    }
}

pub fn validate_password(raw: &str) -> Result<(), IdentityError> {
    if (1..=1024).contains(&raw.len()) {
        Ok(())
    } else {
        Err(invalid("invalid password length"))
    }
}

pub fn validate_credential_secret(raw: &str) -> Result<(), IdentityError> {
    if (1..=1024).contains(&raw.len()) {
        Ok(())
    } else {
        Err(invalid("invalid credential secret length"))
    }
}

pub fn validate_name(raw: &str) -> Result<(), IdentityError> {
    if (1..=200).contains(&raw.chars().count()) && !raw.trim().is_empty() {
        Ok(())
    } else {
        Err(invalid("invalid name"))
    }
}

pub fn personal_org_name(display_name: &str) -> String {
    format!("{display_name}'s personal organization")
        .chars()
        .take(200)
        .collect()
}

fn invalid(reason: &'static str) -> IdentityError {
    IdentityError::ValidationFailed { reason }
}
