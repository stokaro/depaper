//! A request with a file: a form in several parts. The file goes to the disk
//! while it arrives, so a large one does not need memory.

use std::time::Duration;

use axum::body::{Body as Content, HttpBody};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use depaper_core::{Problems, Received};
use multer::{Field as Part, Multipart};

use super::Failure;
use super::fields::Fields;
use super::request::{Body, Call, Input};
use super::values::{PARTS, Values};

/// The most bytes of all fields that are texts. They wait in the database until
/// the import.
const LARGEST_TEXTS: usize = 1024 * 1024;

/// How long a client can send nothing. Without a limit, its file would stay on
/// the disk.
const SILENCE: Duration = Duration::from_mins(1);

/// A file with the name that the client gave it.
pub struct File {
    pub name: String,
    pub content: Received,
}

impl<I: Input> Body<I> {
    /// Reads the fields, and the file in the field `name`. The fields can follow
    /// after the file. The file is gone if anything is wrong.
    pub async fn read_with_file(
        self,
        call: &Call,
        name: &'static str,
    ) -> Result<(I, File), Failure> {
        let mut form = Form {
            texts: Vec::new(),
            size: 0,
            file: None,
        };
        // Without any content, the type does not matter.
        if !self.content.is_end_stream() {
            form.read(call, self.content, name).await?;
        }
        let mut values = Values::from_form(form.texts);
        if form.file.is_some() {
            values.add_file(name);
        }
        let zone = &call.request.state.settings.time_zone;
        let mut fields = Fields::new(&values, self.is_partial, zone);
        let input = I::read(&mut fields);
        let input = fields.finish(input)?;
        match form.file {
            Some(file) => Ok((input, file)),
            // The input says that it needs the file.
            None => Err(refused(name, "This field is required.")),
        }
    }
}

struct Form {
    texts: Vec<(String, String)>,
    /// The bytes of the texts.
    size: usize,
    file: Option<File>,
}

impl Form {
    async fn read(
        &mut self,
        call: &Call,
        content: Content,
        name: &'static str,
    ) -> Result<(), Failure> {
        let content_type = call.request.parts.headers.get(CONTENT_TYPE);
        let content_type = content_type.map_or("", |value| value.to_str().unwrap_or_default());
        let essence = content_type.split(';').next().unwrap_or_default().trim();
        if !essence.eq_ignore_ascii_case(PARTS) {
            let detail = format!("The content type must be {PARTS}.");
            return Err(Failure::Refused(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                detail.into(),
            ));
        }
        let boundary = multer::parse_boundary(content_type).map_err(|_| incorrect())?;
        let mut parts = Multipart::new(content.into_data_stream(), boundary);
        while let Some(part) = in_time(parts.next_field()).await? {
            let field = part.name().unwrap_or_default().to_owned();
            match part.file_name().map(str::to_owned) {
                None => self.read_text(field, part).await?,
                Some(file) if field == name => {
                    if self.file.is_some() {
                        return Err(refused(name, "Send only one file with a request."));
                    }
                    let imports = &call.request.state.imports;
                    let content = imports.receive(&call.actor).await?;
                    let content = receive(part, content).await?;
                    self.file = Some(File {
                        name: file,
                        content,
                    });
                }
                // `next_field` leaves out what is left of this part.
                Some(_) => {}
            }
        }
        Ok(())
    }

    async fn read_text(&mut self, field: String, mut part: Part<'_>) -> Result<(), Failure> {
        let mut text = Vec::new();
        while let Some(chunk) = in_time(part.chunk()).await? {
            self.size += chunk.len();
            if self.size > LARGEST_TEXTS {
                let detail = format!("The fields have more than {LARGEST_TEXTS} bytes.");
                return Err(Failure::Refused(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    detail.into(),
                ));
            }
            text.extend_from_slice(&chunk);
        }
        let text = String::from_utf8(text).map_err(|_| incorrect())?;
        self.texts.push((field, text));
        Ok(())
    }
}

async fn receive(mut part: Part<'_>, mut content: Received) -> Result<Received, Failure> {
    while let Some(chunk) = in_time(part.chunk()).await? {
        content.write(&chunk).await?;
    }
    Ok(content)
}

/// Waits for more of the content.
async fn in_time<T>(next: impl Future<Output = Result<T, multer::Error>>) -> Result<T, Failure> {
    match tokio::time::timeout(SILENCE, next).await {
        Ok(Ok(next)) => Ok(next),
        Ok(Err(_)) => Err(incorrect()),
        Err(_) => {
            let detail = "The rest of the content did not arrive.";
            Err(Failure::Refused(StatusCode::REQUEST_TIMEOUT, detail.into()))
        }
    }
}

fn incorrect() -> Failure {
    Failure::bad_request("The content is not a complete and correct form in several parts.")
}

fn refused(name: &'static str, problem: &'static str) -> Failure {
    depaper_core::Error::from(Problems::one(name, problem)).into()
}
