use lettre::Message;
use lettre::message::header::{ContentTransferEncoding, ContentType};
use lettre::message::{Body, Mailbox, MultiPart, SinglePart};
use uuid::Uuid;

use crate::Error;

/// A mail in plain text. All recipients get the same one and see each other.
#[derive(Clone, Debug)]
pub struct Mail {
    pub to: Vec<String>,
    /// Line breaks become spaces.
    pub subject: String,
    pub text: String,
    pub attachments: Vec<Attachment>,
}

#[derive(Clone, Debug)]
pub struct Attachment {
    /// The mail changes it when another attachment has the same name.
    pub name: String,
    pub media_type: String,
    pub content: Vec<u8>,
}

/// The media type of a mail. It is the only one that a mail must contain as
/// readable text, see RFC 2046, section 5.2.1.
const MAIL: &str = "message/rfc822";

/// The longest line of a mail without its end, see RFC 5322, section 2.1.1.
const LONGEST_LINE: usize = 998;

impl Mail {
    pub fn new(to: impl Into<String>, subject: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            to: vec![to.into()],
            subject: subject.into(),
            text: text.into(),
            attachments: Vec::new(),
        }
    }

    /// `can_be_8bit` says whether the server takes bytes outside of ASCII.
    pub(crate) fn build(&self, sender: &Mailbox, can_be_8bit: bool) -> Result<Message, Error> {
        let id = format!("<{}@{}>", Uuid::new_v4(), sender.email.domain());
        let mut mail = Message::builder()
            .from(sender.clone())
            .subject(without_control_characters(&self.subject))
            .message_id(Some(id))
            .date_now();
        for address in &self.to {
            let parsed = address.parse();
            let parsed = parsed.map_err(|_| Error::Recipient(address.clone()))?;
            mail = mail.to(Mailbox::new(None, parsed));
        }
        if self.to.is_empty() {
            return Err(Error::NoRecipient);
        }
        let text = SinglePart::plain(self.text.clone());
        if self.attachments.is_empty() {
            return Ok(mail.singlepart(text)?);
        }
        let mut parts = MultiPart::mixed().singlepart(text);
        let mut names = Vec::new();
        for attachment in &self.attachments {
            let name = free_name(&attachment.name, &names);
            parts = parts.singlepart(attachment.part(&name, can_be_8bit));
            names.push(name);
        }
        Ok(mail.multipart(parts)?)
    }
}

impl Attachment {
    fn part(&self, name: &str, can_be_8bit: bool) -> SinglePart {
        let disposition = lettre::message::Attachment::new(name.to_owned());
        if self.media_type.eq_ignore_ascii_case(MAIL)
            && let Some(mail) = self.as_mail(can_be_8bit)
        {
            let media_type = ContentType::parse(MAIL).expect("the type is correct");
            return disposition.body(mail, media_type);
        }
        // The type of a mail is wrong for a part in Base64.
        let media_type = Some(self.media_type.as_str());
        let media_type = media_type.filter(|name| !name.eq_ignore_ascii_case(MAIL));
        let media_type = media_type.and_then(|name| ContentType::parse(name).ok());
        let media_type = media_type.unwrap_or_else(|| {
            ContentType::parse("application/octet-stream").expect("the type is correct")
        });
        // Always Base64. Other encodings change the ends of lines.
        let content = self.content.clone();
        let content = Body::new_with_encoding(content, ContentTransferEncoding::Base64);
        disposition.body(
            content.expect("every content has this encoding"),
            media_type,
        )
    }

    /// The content as a part of a mail without another encoding, or nothing if
    /// the server could not take it.
    fn as_mail(&self, can_be_8bit: bool) -> Option<Body> {
        let mut content = Vec::with_capacity(self.content.len());
        let mut lines = self.content.split(|byte| *byte == b'\n').peekable();
        while let Some(line) = lines.next() {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.len() > LONGEST_LINE || line.iter().any(|byte| matches!(byte, 0 | b'\r')) {
                return None;
            }
            content.extend(line);
            if lines.peek().is_some() {
                content.extend(b"\r\n");
            }
        }
        let encoding = match content.is_ascii() {
            true => ContentTransferEncoding::SevenBit,
            false if can_be_8bit => ContentTransferEncoding::EightBit,
            false => return None,
        };
        Some(Body::dangerous_pre_encoded(content, encoding))
    }
}

/// The name, or the name with a number if one of `taken` is the same. Some
/// systems do not see a difference between large and small letters.
fn free_name(name: &str, taken: &[String]) -> String {
    let name = without_control_characters(name);
    let name = match name.trim() {
        "" => "attachment",
        name => name,
    };
    let is_free = |name: &String| {
        let name = name.to_lowercase();
        taken.iter().all(|taken| taken.to_lowercase() != name)
    };
    let (stem, extension) = match name.rfind('.') {
        Some(place) if place > 0 => name.split_at(place),
        _ => (name, ""),
    };
    let numbered = (2..).map(|number| format!("{stem} ({number}){extension}"));
    let mut names = std::iter::once(name.to_owned()).chain(numbered);
    names.find(is_free).expect("there is always another number")
}

/// A line break in a header could add another header.
fn without_control_characters(text: &str) -> String {
    text.replace(char::is_control, " ")
}
