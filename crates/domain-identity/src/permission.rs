use crate::IdentityError;
use jixia_contracts::RiskLevel;

pub fn parse_risk_level(raw: &str) -> Result<RiskLevel, IdentityError> {
    match raw {
        "low" => Ok(RiskLevel::Low),
        "medium" => Ok(RiskLevel::Medium),
        "high" => Ok(RiskLevel::High),
        "critical" => Ok(RiskLevel::Critical),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown permission risk level",
        }),
    }
}

pub const fn risk_level_as_str(risk_level: RiskLevel) -> &'static str {
    match risk_level {
        RiskLevel::Low => "low",
        RiskLevel::Medium => "medium",
        RiskLevel::High => "high",
        RiskLevel::Critical => "critical",
    }
}

pub fn validate_permission_description(raw: &str) -> Result<(), IdentityError> {
    let length = raw.chars().count();
    if (1..=1000).contains(&length) && !raw.trim().is_empty() {
        Ok(())
    } else {
        Err(IdentityError::ValidationFailed {
            reason: "permission description must be non-blank and between 1 and 1000 characters",
        })
    }
}
