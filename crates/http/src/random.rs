use ring::rand::{SecureRandom, SystemRandom};

/// A text that nobody can guess: 40 hexadecimal digits. Without random numbers
/// from the operating system there is none, and the request must fail.
pub(crate) fn random_text() -> Option<String> {
    let mut bytes = [0; 20];
    if SystemRandom::new().fill(&mut bytes).is_err() {
        tracing::error!("the operating system has no random numbers");
        return None;
    }
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
