use crate::SpaceError;

pub fn next_configuration_version(current: u32, expected: u32) -> Result<u32, SpaceError> {
    if expected != current {
        return Err(SpaceError::PreconditionFailed {
            reason: "space configuration version mismatch",
        });
    }
    if current >= i32::MAX as u32 {
        return Err(SpaceError::PreconditionFailed {
            reason: "space configuration version overflow",
        });
    }
    Ok(current + 1)
}
