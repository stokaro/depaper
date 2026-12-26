/// The name of an original or an archive file for which no filename format
/// applies and no name is stored. The extension comes from [`extension`], and
/// for an archive file it is `.pdf`.
pub fn default_name(id: i64, extension: &str) -> String {
    format!("{id:07}{extension}")
}

/// The name of the thumbnail of a document or of a version. It is always
/// calculated, because the database has no name for it.
pub fn thumbnail_name(id: i64) -> String {
    default_name(id, ".webp")
}

/// The name of a new thumbnail that waits until it takes the place of the old
/// one, see [`MediaLock::replace_thumbnail`](crate::MediaLock::replace_thumbnail).
pub fn new_thumbnail_name(id: i64) -> String {
    format!("{id:07}.new.webp")
}

/// The name of a finished bundle of share links.
pub fn bundle_name(slug: &str) -> String {
    format!("{slug}.zip")
}

/// The extension of a stored original with its dot, or an empty text. It
/// depends on the detected type and never on the name of the upload.
///
/// The list is a contract with existing installations. It must not change with
/// the crate that knows the other types.
pub fn extension(mime_type: &str, remote_ocr: bool) -> String {
    let known = match mime_type {
        "application/pdf" => "pdf",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/webp" => "webp",
        "image/heic" => "heic",
        "image/tiff" if remote_ocr => "tiff",
        "image/tiff" => "tif",
        "text/plain" => "txt",
        "text/csv" | "application/csv" => "csv",
        "message/rfc822" => "eml",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.slideshow" => "ppsx",
        "application/vnd.oasis.opendocument.text" => "odt",
        "application/vnd.oasis.opendocument.spreadsheet" => "ods",
        "application/vnd.oasis.opendocument.presentation" => "odp",
        "application/vnd.oasis.opendocument.graphics" => "odg",
        "text/rtf" => "rtf",
        other => match mime2ext::mime2ext(other) {
            Some(usual) => usual,
            None => return String::new(),
        },
    };
    format!(".{known}")
}
