use ring::rand::{SecureRandom, SystemRandom};

use crate::Error;

/// A text that nobody can guess: 40 hexadecimal digits, the form of an API
/// token.
pub(crate) fn random_text() -> Result<String, Error> {
    Ok(hexadecimal(&random_bytes::<20>()?))
}

pub(crate) fn random_bytes<const LENGTH: usize>() -> Result<[u8; LENGTH], Error> {
    let mut bytes = [0; LENGTH];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Error::NoRandomNumbers)?;
    Ok(bytes)
}

/// So many random letters and digits.
pub(crate) fn random_word(length: usize) -> Result<String, Error> {
    const SIGNS: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut word = String::with_capacity(length);
    while word.len() < length {
        let mut bytes = [0; 32];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| Error::NoRandomNumbers)?;
        // Two of 64 numbers have no sign, so each sign is equally frequent.
        let signs = bytes
            .iter()
            .filter_map(|byte| SIGNS.get(usize::from(byte % 64)));
        let missing = length - word.len();
        word.extend(signs.take(missing).copied().map(char::from));
    }
    Ok(word)
}

pub(crate) fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_has_letters_and_digits() {
        let words = [(); 100].map(|()| random_word(16).unwrap());
        for word in &words {
            assert_eq!(word.len(), 16);
            assert!(word.bytes().all(|sign| sign.is_ascii_alphanumeric()));
        }
        assert!(words[1..].iter().all(|word| *word != words[0]));
    }
}
