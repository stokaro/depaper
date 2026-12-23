//! The codes of an authenticator app (RFC 6238), for users with a second factor.

use anyhow::{Context, Result};
use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;

/// How long one code is valid, in seconds.
pub const PERIOD: i64 = 30;

/// The code with six digits for a period. The first period began in 1970.
pub fn code(secret: &str, period: i64) -> Result<String> {
    let key = BASE32_NOPAD
        .decode(secret.trim_end_matches('=').as_bytes())
        .context("the secret of an authenticator app is not base 32")?;
    let mut mac = Hmac::<Sha1>::new_from_slice(&key).context("the secret has a wrong length")?;
    mac.update(&period.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let start = usize::from(digest[19] & 0x0f);
    let number = digest[start..start + 4]
        .iter()
        .fold(0_u32, |number, byte| (number << 8) | u32::from(*byte));
    Ok(format!("{:06}", (number & 0x7fff_ffff) % 1_000_000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_codes_are_the_ones_of_the_standard() {
        // The key and the last six digits come from appendix B of RFC 6238.
        let secret = BASE32_NOPAD.encode(b"12345678901234567890");
        for (time, expected) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(code(&secret, time / PERIOD).unwrap(), expected);
        }
        assert!(code("not base 32", 1).is_err());
    }
}
