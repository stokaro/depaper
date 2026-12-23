use ring::rand::{SecureRandom, SystemRandom};

use crate::Error;

/// A text that nobody can guess: 40 hexadecimal digits, the form of an API
/// token.
pub(crate) fn random_text() -> Result<String, Error> {
    let mut bytes = [0; 20];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Error::NoRandomNumbers)?;
    Ok(hexadecimal(&bytes))
}

pub(crate) fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
