use crate::KernelError;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hmac::{Hmac, KeyInit, Mac};
use jixia_contracts::TenantId;
use jixia_domain_identity::{SessionToken, SessionTokenDigest};
use rand::{rngs::SysRng, TryRng};
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

pub fn token_from_entropy(
    tenant_id: TenantId,
    entropy: &[u8; 32],
) -> Result<SessionToken, KernelError> {
    Ok(SessionToken::parse(&format!(
        "jxk_{}.{}",
        tenant_id.as_uuid().simple(),
        URL_SAFE_NO_PAD.encode(entropy)
    ))?)
}

pub fn issue_token(tenant_id: TenantId) -> Result<SessionToken, KernelError> {
    let mut entropy = Zeroizing::new([0_u8; 32]);
    SysRng
        .try_fill_bytes(entropy.as_mut())
        .map_err(|_| KernelError::Crypto)?;
    token_from_entropy(tenant_id, &entropy)
}

pub fn token_digest(pepper: &SecretString, raw: &str) -> Result<SessionTokenDigest, KernelError> {
    let mut mac = Hmac::<Sha256>::new_from_slice(pepper.expose_secret().as_bytes())
        .map_err(|_| KernelError::Crypto)?;
    mac.update(raw.as_bytes());
    Ok(SessionTokenDigest::from_bytes(
        mac.finalize().into_bytes().into(),
    ))
}

pub fn system_token_matches(expected: &SecretString, supplied: &str) -> bool {
    let left = Sha256::digest(expected.expose_secret().as_bytes());
    let right = Sha256::digest(supplied.as_bytes());
    bool::from(left.ct_eq(&right)) && !supplied.starts_with("jxk_")
}
