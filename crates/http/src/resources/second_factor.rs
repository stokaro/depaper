//! The authenticator app of the own account, and the help for a user who has
//! lost it.

use std::fmt::Write;

use axum::Json;
use depaper_core::Error;
use qrcode::{Color, EcLevel, QrCode};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Body, Call, Endpoint, Failure, Fields, Input, Permission};
use crate::texts::Text;

/// The name that an app shows next to the one of the user. Entries that are in
/// an app already keep their name.
const ISSUER: &str = "Depaper";

/// It has no `Debug`, because a secret must not get into a log.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "NewAuthenticatorApp")]
struct NewApp {
    /// The secret as an address that an app understands
    url: String,
    /// The address as a QR code, a complete SVG document
    qr_svg: String,
    /// The secret for an app without a camera, in base 32
    secret: String,
}

struct FirstCode {
    secret: Option<String>,
    code: Option<String>,
}

impl Input for FirstCode {
    fn name() -> String {
        "AuthenticatorApp".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            secret: fields.field("secret").required().text(1000),
            code: fields.field("code").required().text(1000),
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "AuthenticatorAppResult")]
struct TurnedOn {
    /// Whether the code was right
    success: bool,
    /// Each code replaces the app once. No other answer has them.
    recovery_codes: Option<Vec<String>>,
}

struct Nothing;

impl Input for Nothing {
    fn name() -> String {
        "Nothing".into()
    }

    fn read(_: &mut Fields<'_>) -> Self {
        Self
    }
}

pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    let own = Endpoint::new("profile/totp/", Permission::SignedIn)
        .get("retrieve", new)
        .post("create", turn_on)
        .delete("destroy", turn_off);
    // The core lets only a superuser do it.
    let of_user = Endpoint::new("users/{id}/deactivate_totp/", Permission::SignedIn)
        .post("create", turn_off_for_user);
    [own, of_user]
}

async fn new(call: Call) -> Result<Json<NewApp>, Failure> {
    let secret = call.request.state.archive.new_app_secret()?;
    let url = address(call.actor.name().unwrap_or_default(), &secret);
    let Some(qr_svg) = picture(&url) else {
        return Err(Failure::bad_request(Text::NameTooLongForPicture));
    };
    Ok(Json(NewApp {
        url,
        qr_svg,
        secret,
    }))
}

async fn turn_on(call: Call, body: Body<FirstCode>) -> Result<Json<TurnedOn>, Failure> {
    let input = body.read(&call.request).await?;
    let (secret, code) = (
        input.secret.unwrap_or_default(),
        input.code.unwrap_or_default(),
    );
    let archive = &call.request.state.archive;
    let recovery_codes = archive.turn_on_second_factor(&call.actor, &secret, &code);
    let recovery_codes = recovery_codes.await?;
    Ok(Json(TurnedOn {
        success: recovery_codes.is_some(),
        recovery_codes,
    }))
}

async fn turn_off(call: Call) -> Result<Json<bool>, Failure> {
    let archive = &call.request.state.archive;
    answer(archive.turn_off_second_factor(&call.actor).await)
}

async fn turn_off_for_user(call: Call, _: Body<Nothing>) -> Result<Json<bool>, Failure> {
    let archive = &call.request.state.archive;
    // Somebody who may not do this does not learn which users exist.
    let user = call.request.id().unwrap_or_default();
    answer(archive.turn_off_second_factor_of(&call.actor, user).await)
}

fn answer(result: Result<(), Error>) -> Result<Json<bool>, Failure> {
    result?;
    Ok(Json(true))
}

/// The address with the secret, as apps read it from a QR code.
fn address(user: &str, secret: &str) -> String {
    let mut name = String::new();
    for byte in user.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                name.push(byte.into());
            }
            _ => name += &format!("%{byte:02X}"),
        }
    }
    format!("otpauth://totp/{name}?secret={secret}&issuer={ISSUER}")
}

/// A QR code as an SVG document. The result is nothing if the text is too long.
fn picture(text: &str) -> Option<String> {
    /// Readers need so many empty modules around the code.
    const EDGE: usize = 4;

    let code = QrCode::with_error_correction_level(text, EcLevel::M).ok()?;
    let width = code.width();
    let mut dark = String::new();
    for y in 0..width {
        let mut x = 0;
        while x < width {
            let start = x;
            while x < width && code[(x, y)] == Color::Dark {
                x += 1;
            }
            let length = x - start;
            if length > 0 {
                let (left, top) = (start + EDGE, y + EDGE);
                // Writing into a text cannot fail.
                let _ = write!(dark, "M{left} {top}h{length}v1h-{length}z");
            }
            x += 1;
        }
    }
    let size = width + 2 * EDGE;
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\" \
         shape-rendering=\"crispEdges\"><path fill=\"#fff\" d=\"M0 0h{size}v{size}H0z\"/>\
         <path fill=\"#000\" d=\"{dark}\"/></svg>"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the picture as an app does.
    fn text_in(picture: &str) -> String {
        let (_, size) = picture.split_once("viewBox=\"0 0 ").unwrap();
        let size: usize = size.split(' ').next().unwrap().parse().unwrap();
        let (_, dark) = picture.split_once("fill=\"#000\" d=\"M").unwrap();
        let (dark, _) = dark.split_once("z\"").unwrap();
        let mut modules = vec![false; size * size];
        for part in dark.split("zM") {
            let (x, rest) = part.split_once(' ').unwrap();
            let (y, rest) = rest.split_once('h').unwrap();
            let (length, _) = rest.split_once('v').unwrap();
            let [x, y, length]: [usize; 3] = [x, y, length].map(|number| number.parse().unwrap());
            modules[y * size + x..][..length].fill(true);
        }
        // Large modules and the empty edge, as in the picture of a camera.
        const SCALE: usize = 4;
        let is_dark = |x: usize, y: usize| modules[y / SCALE * size + x / SCALE];
        let mut image =
            rqrr::PreparedImage::prepare_from_greyscale(size * SCALE, size * SCALE, |x, y| {
                if is_dark(x, y) { 0 } else { 255 }
            });
        let codes = image.detect_grids();
        assert_eq!(codes.len(), 1);
        codes[0].decode().unwrap().1
    }

    #[test]
    fn a_camera_reads_the_address() {
        for (name, expected) in [
            ("anna", "anna"),
            ("root@localhost", "root%40localhost"),
            ("a b?&#/", "a%20b%3F%26%23%2F"),
            ("Jürgen", "J%C3%BCrgen"),
        ] {
            let address = address(name, "ABCDEFGH234567");
            let end = "?secret=ABCDEFGH234567&issuer=Depaper";
            assert_eq!(address, format!("otpauth://totp/{expected}{end}"));
            assert_eq!(text_in(&picture(&address).unwrap()), address);
        }
        // No name of an account needs more place.
        let longest = address(&"\u{20000}".repeat(150), &"A".repeat(32));
        assert_eq!(text_in(&picture(&longest).unwrap()), longest);
        assert!(picture(&"a".repeat(5000)).is_none());
    }
}
