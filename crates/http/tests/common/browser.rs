//! A client that keeps cookies and fills in the form of the sign-in page.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;

use depaper_http::WebFiles;

use super::{Answer, Call, Server};

pub const LOGIN: &str = "/accounts/login/";
pub const CODE: &str = "/accounts/2fa/authenticate/";

pub struct Browser<'a> {
    server: &'a Server,
    cookies: RefCell<BTreeMap<String, String>>,
    host: String,
}

impl<'a> Browser<'a> {
    pub fn new(server: &'a Server) -> Self {
        Self::at(server, "depaper.test")
    }

    /// The user has typed this host name.
    pub fn at(server: &'a Server, host: &str) -> Self {
        Self {
            server,
            cookies: RefCell::default(),
            host: host.into(),
        }
    }

    pub fn request(&self, method: &str, path: &str) -> Call<'a> {
        let cookies = self.cookies.borrow();
        let cookies = cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"));
        let cookies = cookies.collect::<Vec<_>>().join("; ");
        self.server
            .request_to(&self.host, method, path)
            .header("cookie", cookies)
    }

    /// Sends the request and keeps the cookies of the answer.
    pub async fn send(&self, call: Call<'_>) -> Answer {
        let answer = call.send().await;
        let mut cookies = self.cookies.borrow_mut();
        for cookie in answer.cookies() {
            let (name, rest) = cookie.split_once('=').unwrap();
            let value = rest.split(';').next().unwrap();
            if rest.contains("Max-Age=0") {
                cookies.remove(name);
            } else {
                // The cookie of a session is as good as a password.
                if name.ends_with("sessionid") {
                    depaper_test_records::secret(value);
                }
                cookies.insert(name.into(), value.into());
            }
        }
        answer
    }

    pub async fn get(&self, path: &str) -> Answer {
        self.send(self.request("GET", path)).await
    }

    pub fn cookie(&self, name: &str) -> Option<String> {
        self.cookies.borrow().get(name).cloned()
    }

    pub fn set_cookie(&self, name: &str, value: &str) {
        self.cookies.borrow_mut().insert(name.into(), value.into());
    }

    /// Opens the page and sends its form.
    pub async fn sign_in(&self, page: &str, name: &str, password: &str) -> Answer {
        let form = self.get(page).await;
        self.submit(&form, name, password).await
    }

    pub async fn submit(&self, form: &Answer, name: &str, password: &str) -> Answer {
        let call = self.request("POST", LOGIN).form(&[
            ("csrfmiddlewaretoken", &form.field("csrfmiddlewaretoken")),
            ("next", &form.field("next")),
            ("login", name),
            ("password", password),
        ]);
        self.send(call).await
    }

    /// Fills in the form of a page, and sends it to the address that it names.
    pub async fn fill_in(&self, page: &Answer, fields: &[(&str, &str)]) -> Answer {
        let (_, action) = page.text.split_once(r#"action=""#).unwrap();
        let action = action.split('"').next().unwrap();
        let hidden = ["csrfmiddlewaretoken", "next"].map(|name| (name, page.field(name)));
        let hidden = hidden.iter().map(|(name, value)| (*name, &**value));
        let fields: Vec<_> = hidden.chain(fields.iter().copied()).collect();
        self.send(self.request("POST", action).form(&fields)).await
    }

    /// Gives the right password of a user with an authenticator app, and opens
    /// the page for the code.
    pub async fn first_step(&self, page: &str, name: &str, password: &str) -> Answer {
        let answer = self.sign_in(page, name, password).await;
        let target = answer.leads_to().to_owned();
        assert!(target.starts_with(CODE), "{target}");
        let form = self.get(&target).await;
        assert_eq!(form.status.as_u16(), 200, "{}", form.content());
        form
    }

    pub async fn submit_code(&self, form: &Answer, code: &str) -> Answer {
        let call = self.request("POST", CODE).form(&[
            ("csrfmiddlewaretoken", &form.field("csrfmiddlewaretoken")),
            ("next", &form.field("next")),
            ("code", code),
        ]);
        self.send(call).await
    }
}

impl Answer {
    pub fn cookies(&self) -> Vec<&str> {
        let cookies = self.headers.get_all("set-cookie").iter();
        cookies.map(|cookie| cookie.to_str().unwrap()).collect()
    }

    /// The complete header for one cookie.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        let start = format!("{name}=");
        let mut cookies = self.cookies().into_iter();
        cookies.find(|cookie| cookie.starts_with(&start))
    }

    /// The part of a page that a user sees.
    pub fn content(&self) -> &str {
        let content = self.text.split_once("<main>");
        content.map_or(&*self.text, |(_, content)| content)
    }

    /// The value of a hidden field.
    pub fn field(&self, name: &str) -> String {
        let start = format!(r#"name="{name}" value=""#);
        let (_, rest) = self
            .text
            .split_once(&start)
            .unwrap_or_else(|| panic!("no field {name} in {}", self.content()));
        let value = rest.split('"').next().unwrap();
        value.replace("&amp;", "&").replace("&#39;", "'")
    }

    /// The message about a wrong form.
    pub fn alarm(&self) -> &str {
        let alarm = self.text.split_once(r#"id="alarm" role="alert">"#);
        let (_, alarm) = alarm.unwrap_or_else(|| panic!("no alarm in {}", self.content()));
        alarm.split('<').next().unwrap()
    }

    pub fn leads_to(&self) -> &str {
        assert_eq!(self.status.as_u16(), 302, "{}", self.content());
        self.header("location")
    }
}

/// A small interface in a new folder, with the real start page.
pub fn web_folder(folder: &Path) -> WebFiles {
    let index = include_str!("../../../../web/index.html");
    let script = r#"<script type="module" crossorigin src="./assets/index-a1.js"></script>"#;
    let index = index.replace("</head>", &format!("{script}</head>"));
    let write = |name: &str, content: &str| {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    };
    write("index.html", &index);
    write("icon.svg", "<svg/>");
    write("icons/192.png", "png");
    write("assets/index-a1.js", "export {}");
    write("assets/index-a1.js.gz", "the small copy");
    write("assets/pdf/6/openjpeg.wasm", "wasm");
    write("assets/pdf/6/LICENSE", "text");
    write("assets/texts/6/de/start.json", "{}");
    write("licenses/font.txt", "text");
    WebFiles::open(folder).unwrap()
}
