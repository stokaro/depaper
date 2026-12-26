//! A request with a file: a form in several parts. The file goes to the disk
//! while it arrives, so a large one does not need memory.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Poll, ready};
use std::time::Duration;

use axum::body::{Body as Content, Bytes, HttpBody};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode};
use depaper_core::Received;
use futures_util::stream::{self, Stream, StreamExt};
use multer::{Field as Part, Multipart};

use super::Failure;
use super::fields::Fields;
use super::file_name::file_name;
use super::request::{Body, Call, Input};
use super::values::{PARTS, Values};
use crate::texts::Text;

/// The most bytes of all fields that are texts, with their names. They wait in
/// the database until the import. This is also the most that is kept of a
/// content that makes no sense, such as a part whose head has no end.
const LARGEST_TEXTS: usize = 1024 * 1024;

pub const IDEMPOTENCY_KEY: &str = "Idempotency-Key";

/// The column in the database has this size.
const LONGEST_KEY: usize = 255;

/// What an empty field without a name counts. It needs memory too.
const FIELD: usize = 100;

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
    ///
    /// The header `Idempotency-Key` belongs to the file, see `docs/imports.md`.
    pub async fn read_with_file(
        self,
        call: &Call,
        name: &'static str,
    ) -> Result<(I, File), Failure> {
        let key = idempotency_key(&call.request.parts.headers)?;
        // The rights are checked, and a large file may take its time.
        if let Some(connection) = call.request.connection() {
            connection.keep();
        }
        let mut form = Form {
            texts: Vec::new(),
            size: 0,
            file: None,
            unread: Unread::default(),
        };
        // Without any content, the type does not matter.
        if !self.content.is_end_stream() {
            form.read(call, self.content, name, key).await?;
        }
        let mut values = Values::from_form(form.texts);
        if form.file.is_some() {
            values.add_file(name);
        }
        let zone = &call.request.state.settings.time_zone;
        let version = Some(call.request.version);
        let mut fields = Fields::new(&values, self.is_partial, zone, version);
        let input = I::read(&mut fields);
        let input = fields.finish(input)?;
        match form.file {
            Some(file) => Ok((input, file)),
            // The input says that it needs the file.
            None => Err(Failure::invalid(name, Text::FieldRequired)),
        }
    }
}

/// The key that a client gives a file, so that it can send the file again.
fn idempotency_key(headers: &HeaderMap) -> Result<Option<&str>, Failure> {
    let mut values = headers.get_all(IDEMPOTENCY_KEY).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    let is_right = |key: &&str| {
        (1..=LONGEST_KEY).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic())
    };
    match value.to_str().ok().filter(is_right) {
        Some(key) if values.next().is_none() => Ok(Some(key)),
        _ => Err(Failure::bad_request(Text::WrongUploadKey {
            header: IDEMPOTENCY_KEY,
            characters: LONGEST_KEY,
        })),
    }
}

struct Form {
    texts: Vec<(String, String)>,
    /// The bytes of the texts and of all names.
    size: usize,
    file: Option<File>,
    unread: Unread,
}

impl Form {
    async fn read(
        &mut self,
        call: &Call,
        content: Content,
        name: &'static str,
        key: Option<&str>,
    ) -> Result<(), Failure> {
        let content_type = call.request.parts.headers.get(CONTENT_TYPE);
        let content_type = content_type.map_or("", |value| value.to_str().unwrap_or_default());
        let essence = content_type.split(';').next().unwrap_or_default().trim();
        if !essence.eq_ignore_ascii_case(PARTS) {
            let detail = Text::ContentTypeOnly { expected: PARTS };
            return Err(Failure::Refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, detail));
        }
        let boundary = multer::parse_boundary(content_type).map_err(|_| incorrect())?;
        let mut parts = Multipart::new(self.unread.count(content), boundary);
        while let Some(mut part) = self.unread.next(parts.next_field()).await? {
            let field = part.name().unwrap_or_default().to_owned();
            let file = file_name(&part)?;
            self.add_size(FIELD + field.len() + file.as_ref().map_or(0, String::len))?;
            match file {
                None => self.read_text(field, part).await?,
                // A browser sends an empty name if nobody has chosen a file.
                Some(file) if field == name && !file.is_empty() => {
                    if self.file.is_some() {
                        return Err(Failure::invalid(name, Text::OneFileOnly));
                    }
                    let imports = &call.request.state.imports;
                    let content = imports.receive(&call.actor, key).await?;
                    let content = self.receive(part, content).await?;
                    self.file = Some(File {
                        name: file,
                        content,
                    });
                }
                Some(_) => while self.unread.next(part.chunk()).await?.is_some() {},
            }
        }
        Ok(())
    }

    async fn read_text(&mut self, field: String, mut part: Part<'_>) -> Result<(), Failure> {
        let mut text = Vec::new();
        while let Some(chunk) = self.unread.next(part.chunk()).await? {
            self.add_size(chunk.len())?;
            text.extend_from_slice(&chunk);
        }
        let text = String::from_utf8(text).map_err(|_| incorrect())?;
        self.texts.push((field, text));
        Ok(())
    }

    async fn receive(
        &self,
        mut part: Part<'_>,
        mut content: Received,
    ) -> Result<Received, Failure> {
        while let Some(chunk) = self.unread.next(part.chunk()).await? {
            content.write(&chunk).await?;
        }
        Ok(content)
    }

    fn add_size(&mut self, bytes: usize) -> Result<(), Failure> {
        self.size += bytes;
        if self.size > LARGEST_TEXTS {
            return Err(too_much());
        }
        Ok(())
    }
}

/// What `multer` keeps in memory. It has no limit for that itself.
///
/// It asks for more content before it looks at what it has. A fast sender could
/// fill the memory in this way, also with a correct form. So it gets the next
/// piece only when it has looked and found neither a part nor a piece of one.
#[derive(Default)]
struct Unread(Arc<Waiting>);

#[derive(Default)]
struct Waiting {
    /// The bytes since the last part or the last piece of a part.
    size: AtomicUsize,
    /// `multer` has to look first.
    must_look: AtomicBool,
}

impl Waiting {
    fn is_too_much(&self) -> bool {
        self.size.load(Ordering::Relaxed) > LARGEST_TEXTS
    }
}

impl Unread {
    /// The content for `multer`.
    fn count(&self, content: Content) -> impl Stream<Item = Result<Bytes, axum::Error>> + use<> {
        let waiting = Arc::clone(&self.0);
        let mut content = content.into_data_stream();
        stream::poll_fn(move |context| {
            if waiting.must_look.swap(false, Ordering::Relaxed) {
                context.waker().wake_by_ref();
                return Poll::Pending;
            }
            if waiting.is_too_much() {
                let error = io::Error::from(io::ErrorKind::OutOfMemory);
                return Poll::Ready(Some(Err(axum::Error::new(error))));
            }
            let piece = ready!(content.poll_next_unpin(context));
            if let Some(Ok(data)) = &piece {
                waiting.size.fetch_add(data.len(), Ordering::Relaxed);
                waiting.must_look.store(true, Ordering::Relaxed);
            }
            Poll::Ready(piece)
        })
    }

    /// Waits for the next part, or for the next piece of a part.
    async fn next<T>(
        &self,
        next: impl Future<Output = Result<T, multer::Error>>,
    ) -> Result<T, Failure> {
        match tokio::time::timeout(SILENCE, next).await {
            Ok(Ok(next)) => {
                self.0.size.store(0, Ordering::Relaxed);
                self.0.must_look.store(true, Ordering::Relaxed);
                Ok(next)
            }
            Ok(Err(_)) if self.0.is_too_much() => Err(too_much()),
            Ok(Err(_)) => Err(incorrect()),
            Err(_) => {
                let detail = Text::ContentStopped;
                Err(Failure::Refused(StatusCode::REQUEST_TIMEOUT, detail))
            }
        }
    }
}

fn too_much() -> Failure {
    let detail = Text::FieldsTooLarge {
        bytes: LARGEST_TEXTS,
    };
    Failure::Refused(StatusCode::PAYLOAD_TOO_LARGE, detail)
}

fn incorrect() -> Failure {
    Failure::bad_request(Text::ContentNoUpload)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIECE: usize = 64 * 1024;

    /// These pieces are all there at once, as from a very fast sender. The
    /// number says how many of them were read.
    fn form(pieces: impl Iterator<Item = Vec<u8>> + Send + 'static) -> (Content, Arc<AtomicUsize>) {
        let count = Arc::new(AtomicUsize::new(0));
        let of_stream = Arc::clone(&count);
        let pieces = pieces.map(move |piece| {
            of_stream.fetch_add(1, Ordering::Relaxed);
            Ok::<_, io::Error>(piece)
        });
        (Content::from_stream(stream::iter(pieces)), count)
    }

    #[tokio::test]
    async fn a_content_that_never_makes_sense_is_not_kept() {
        for start in [
            "",
            "--x\r\n",
            "--x\r\nContent-Disposition: form-data; name=\"a",
        ] {
            let endless = std::iter::repeat_with(|| vec![b'a'; PIECE]);
            let (content, pieces) = form([start.into()].into_iter().chain(endless));
            let unread = Unread::default();
            let mut parts = Multipart::new(unread.count(content), "x");
            let end = unread.next(parts.next_field()).await;
            let Err(Failure::Refused(status, _)) = end else {
                panic!("{start:?} was accepted");
            };
            // A border that is none is wrong at once.
            let is_wrong = start == "--x\r\n" && status == StatusCode::BAD_REQUEST;
            assert!(
                is_wrong || status == StatusCode::PAYLOAD_TOO_LARGE,
                "{start:?}"
            );
            let pieces = pieces.load(Ordering::Relaxed);
            assert!(pieces <= LARGEST_TEXTS / PIECE + 3, "{start:?}: {pieces}");
        }
    }

    /// Each part is progress, but it must not bring another piece.
    #[tokio::test]
    async fn many_small_parts_do_not_pile_up() {
        let part = "--x\r\nContent-Disposition: form-data; name=\"\"\r\n\r\n\r\n";
        let parts_of_piece = PIECE / part.len();
        let piece = part.repeat(parts_of_piece).into_bytes();
        let (content, pieces) = form(std::iter::repeat_with(move || piece.clone()));
        let unread = Unread::default();
        let mut parts = Multipart::new(unread.count(content), "x");
        for number in 1..=3 * parts_of_piece {
            let Ok(Some(_)) = unread.next(parts.next_field()).await else {
                panic!("no part {number}");
            };
            let pieces = pieces.load(Ordering::Relaxed);
            assert!(pieces <= number / parts_of_piece + 2, "{number}: {pieces}");
        }
    }

    #[tokio::test]
    async fn a_large_file_arrives_in_small_pieces() {
        let head = "--x\r\nContent-Disposition: form-data; name=\"a\"; filename=\"b\"\r\n\r\n";
        let file = std::iter::repeat_with(|| vec![b'a'; PIECE]).take(100);
        let end = b"\r\n--x--\r\n".to_vec();
        let (content, _) = form([head.into()].into_iter().chain(file).chain([end]));
        let unread = Unread::default();
        let mut parts = Multipart::new(unread.count(content), "x");
        let Ok(Some(mut part)) = unread.next(parts.next_field()).await else {
            panic!("no part");
        };
        let mut size = 0;
        while let Ok(Some(piece)) = unread.next(part.chunk()).await {
            assert!(piece.len() <= 2 * PIECE, "{}", piece.len());
            size += piece.len();
        }
        assert_eq!(size, 100 * PIECE);
    }
}
