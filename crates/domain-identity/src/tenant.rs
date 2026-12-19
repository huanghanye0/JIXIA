use crate::validation::validate_name;
use crate::IdentityError;

pub fn validate_tenant_update(name: Option<&str>) -> Result<(), IdentityError> {
    if let Some(value) = name {
        validate_name(value)?;
    }
    Ok(())
}
