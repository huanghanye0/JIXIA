use crate::KernelError;
use argon2::{Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version};
use rand::{rngs::SysRng, TryRng};
use secrecy::{ExposeSecret, SecretString};
use zeroize::Zeroizing;

#[derive(Clone)]
pub struct PasswordHasherService {
    params: Params,
    dummy_hash: String,
}

impl PasswordHasherService {
    pub fn new() -> Result<Self, KernelError> {
        Self::with_params(Params::new(19456, 2, 1, None).map_err(|_| KernelError::Crypto)?)
    }

    pub fn with_params(params: Params) -> Result<Self, KernelError> {
        let mut dummy = Zeroizing::new([0_u8; 32]);
        SysRng
            .try_fill_bytes(dummy.as_mut())
            .map_err(|_| KernelError::Crypto)?;
        let dummy_hash = Argon2::new(Algorithm::Argon2id, Version::V0x13, params.clone())
            .hash_password(dummy.as_ref())
            .map_err(|_| KernelError::Crypto)?
            .to_string();
        Ok(Self { params, dummy_hash })
    }

    fn argon2(&self) -> Argon2<'_> {
        Argon2::new(Algorithm::Argon2id, Version::V0x13, self.params.clone())
    }

    pub fn hash(&self, password: &SecretString) -> Result<String, KernelError> {
        let bytes = Zeroizing::new(password.expose_secret().as_bytes().to_vec());
        self.argon2()
            .hash_password(&bytes)
            .map(|hash| hash.to_string())
            .map_err(|_| KernelError::Crypto)
    }

    pub fn verify_or_dummy(&self, password: &SecretString, stored_hash: Option<&str>) -> bool {
        let bytes = Zeroizing::new(password.expose_secret().as_bytes().to_vec());
        let parsed = stored_hash.and_then(|hash| argon2::PasswordHash::new(hash).ok());
        let selected = parsed.as_ref().map_or(self.dummy_hash.as_str(), |_| {
            stored_hash.unwrap_or_default()
        });
        let verified = self.argon2().verify_password(&bytes, selected).is_ok();
        verified && parsed.is_some()
    }
}
