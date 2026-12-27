//! An IMAP server with folders and mails, without encryption. A test puts mails into
//! it, looks at them, and can let it fail at every command.

use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};

/// A mail as the server has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Letter {
    pub content: Vec<u8>,
    /// For example `\Seen`.
    pub flags: BTreeSet<String>,
    /// The day when it came: year, month and day.
    pub day: (i16, i8, i8),
}

#[derive(Clone, Debug)]
pub struct Drawer {
    pub validity: u32,
    pub next: u32,
    pub letters: BTreeMap<u32, Letter>,
}

/// What the server does instead of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Close,
    Silence,
    Refusal,
    /// The server says that it can do it later.
    Busy,
}

type Trick = Box<dyn FnMut(&str) -> Option<Fault> + Send>;

pub struct Office {
    pub folders: BTreeMap<String, Drawer>,
    /// The commands without their numbers.
    pub heard: Vec<String>,
    pub connections: usize,
    pub login: String,
    pub capabilities: String,
    /// The most bytes in the answer to a question for a piece of a mail.
    pub largest_piece: usize,
    /// So many bytes more than a mail has are in the answer about its size.
    pub surplus: usize,
    trick: Option<Trick>,
}

#[derive(Clone)]
pub struct PostOffice {
    pub port: u16,
    office: Arc<Mutex<Office>>,
}

impl PostOffice {
    /// `login` is the user and the password with a space between them.
    pub async fn start(login: &str) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let office = Arc::new(Mutex::new(Office {
            folders: BTreeMap::new(),
            heard: Vec::new(),
            connections: 0,
            login: login.into(),
            capabilities: "IMAP4rev1 MOVE UIDPLUS".into(),
            largest_piece: usize::MAX,
            surplus: 0,
            trick: None,
        }));
        let own = Self { port, office };
        own.create("INBOX", 1);
        let server = own.clone();
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                server.office().connections += 1;
                let talk = Talk {
                    server: server.clone(),
                    folder: None,
                };
                tokio::spawn(talk.run(stream));
            }
        });
        own
    }

    pub fn office(&self) -> MutexGuard<'_, Office> {
        self.office.lock().unwrap()
    }

    /// Makes a folder. If there is one with this name, it and its mails go.
    pub fn create(&self, folder: &str, validity: u32) {
        let drawer = Drawer {
            validity,
            next: 1,
            letters: BTreeMap::new(),
        };
        self.office().folders.insert(folder.into(), drawer);
    }

    /// Puts a mail that came today into the folder, and gives its number.
    pub fn put(&self, folder: &str, content: &[u8]) -> u32 {
        self.put_letter(
            folder,
            Letter {
                content: content.into(),
                day: (9999, 1, 1),
                ..Letter::default()
            },
        )
    }

    pub fn put_letter(&self, folder: &str, letter: Letter) -> u32 {
        let mut office = self.office();
        let drawer = office.folders.get_mut(folder).unwrap();
        let uid = drawer.next;
        drawer.next += 1;
        drawer.letters.insert(uid, letter);
        uid
    }

    /// The numbers and the flags of the mails in the folder.
    pub fn letters(&self, folder: &str) -> Vec<(u32, Vec<String>)> {
        let office = self.office();
        let letters = office.folders[folder].letters.iter();
        let letters = letters.map(|(uid, letter)| (*uid, letter.flags.iter().cloned().collect()));
        letters.collect()
    }

    pub fn remove(&self, folder: &str, uid: u32) {
        let mut office = self.office();
        office.folders.get_mut(folder).unwrap().letters.remove(&uid);
    }

    /// The commands since the last call that begin like this.
    pub fn heard(&self, start: &str) -> Vec<String> {
        let heard = std::mem::take(&mut self.office().heard);
        let heard = heard
            .into_iter()
            .filter(|command| command.starts_with(start));
        heard.collect()
    }

    /// Asks the function at each command.
    pub fn play(&self, trick: impl FnMut(&str) -> Option<Fault> + Send + 'static) {
        self.office().trick = Some(Box::new(trick));
    }

    pub fn play_nothing(&self) {
        self.office().trick = None;
    }
}

struct Talk {
    server: PostOffice,
    folder: Option<String>,
}

/// The words of a command. A text can be in quotes or behind the line.
type Words = Vec<String>;

impl Talk {
    /// Ends when the client goes away.
    async fn run(mut self, stream: TcpStream) -> Option<()> {
        let (reader, mut writer) = stream.into_split();
        let mut reader = BufReader::new(reader);
        say(&mut writer, b"* OK post office\r\n").await?;
        loop {
            let (tag, words, line) = read(&mut reader, &mut writer).await?;
            let fault = {
                let mut office = self.server.office();
                office.heard.push(line.clone());
                office.trick.as_mut().and_then(|trick| trick(&line))
            };
            match fault {
                Some(Fault::Close) => return None,
                Some(Fault::Silence) => std::future::pending().await,
                Some(Fault::Refusal) => {
                    say(&mut writer, format!("{tag} NO not now\r\n").as_bytes()).await?;
                    continue;
                }
                Some(Fault::Busy) => {
                    say(
                        &mut writer,
                        format!("{tag} NO [INUSE] the folder is locked\r\n").as_bytes(),
                    )
                    .await?;
                    continue;
                }
                None => {}
            }
            let is_end = words[0] == "LOGOUT";
            let mut data = Vec::new();
            let end = match self.answer(&words, &mut data) {
                Ok(words) => format!("{tag} OK {words}\r\n"),
                Err(words) => format!("{tag} NO {words}\r\n"),
            };
            data.extend(end.as_bytes());
            say(&mut writer, &data).await?;
            if is_end {
                return None;
            }
        }
    }

    fn answer(&mut self, words: &Words, data: &mut Vec<u8>) -> Result<String, String> {
        let mut office = self.server.office();
        let words: Vec<_> = words.iter().map(String::as_str).collect();
        match words[..] {
            ["CAPABILITY"] => {
                data.extend(format!("* CAPABILITY {}\r\n", office.capabilities).as_bytes());
            }
            ["LOGIN", user, password] => {
                if office.login != format!("{user} {password}") {
                    return Err("[AUTHENTICATIONFAILED] wrong".into());
                }
            }
            ["LIST", "", pattern] => {
                for name in office.folders.keys() {
                    if pattern == "*" || pattern == name {
                        let name = name.replace('\\', "\\\\").replace('"', "\\\"");
                        data.extend(format!("* LIST () \"/\" \"{name}\"\r\n").as_bytes());
                    }
                }
            }
            [command @ ("SELECT" | "EXAMINE"), name] => {
                let Some(drawer) = office.folders.get(name) else {
                    self.folder = None;
                    return Err("[NONEXISTENT] no such folder".into());
                };
                self.folder = Some(name.into());
                let (count, validity) = (drawer.letters.len(), drawer.validity);
                let lines = format!("* {count} EXISTS\r\n* OK [UIDVALIDITY {validity}] x\r\n");
                data.extend(lines.as_bytes());
                if command == "EXAMINE" {
                    return Ok("[READ-ONLY] done".into());
                }
            }
            ["UID", "SEARCH", ref criteria @ ..] => {
                let drawer = self.drawer(&mut office)?;
                let found = drawer
                    .letters
                    .iter()
                    .filter(|(_, letter)| fits(letter, criteria));
                let found: Vec<_> = found.map(|(uid, _)| uid.to_string()).collect();
                // The order is not a promise of the standard.
                let found: Vec<_> = found.into_iter().rev().collect();
                data.extend(format!("* SEARCH {}\r\n", found.join(" ")).as_bytes());
            }
            ["UID", "FETCH", uids, "(", ref items @ .., ")"] => {
                let limits = (office.largest_piece, office.surplus);
                let drawer = self.drawer(&mut office)?;
                for uid in uids.split(',') {
                    let uid = uid.parse().unwrap();
                    let Some(letter) = drawer.letters.get(&uid) else {
                        continue;
                    };
                    data.extend(b"* 1 EXISTS\r\n");
                    data.extend(format!("* 1 FETCH (UID {uid}").as_bytes());
                    for item in items {
                        add_item(item, letter, limits, data);
                    }
                    data.extend(b")\r\n");
                }
            }
            [
                "UID",
                "STORE",
                uid,
                "+FLAGS.SILENT" | "+FLAGS",
                "(",
                ref flags @ ..,
                ")",
            ] => {
                let drawer = self.drawer(&mut office)?;
                if let Some(letter) = drawer.letters.get_mut(&uid.parse().unwrap()) {
                    letter.flags.extend(flags.iter().map(ToString::to_string));
                }
            }
            [
                "UID",
                "STORE",
                uid,
                "+X-GM-LABELS.SILENT",
                "(",
                ref labels @ ..,
                ")",
            ] => {
                let drawer = self.drawer(&mut office)?;
                if let Some(letter) = drawer.letters.get_mut(&uid.parse().unwrap()) {
                    let labels = labels.iter().map(|label| format!("label {label}"));
                    letter.flags.extend(labels);
                }
            }
            ["UID", command @ ("MOVE" | "COPY"), uid, target] => {
                if !office.folders.contains_key(target) {
                    return Err("[TRYCREATE] no such folder".into());
                }
                let uid: u32 = uid.parse().unwrap();
                let drawer = self.drawer(&mut office)?;
                let letter = match command {
                    "MOVE" => drawer.letters.remove(&uid),
                    _ => drawer.letters.get(&uid).cloned(),
                };
                if let Some(letter) = letter {
                    let target = office.folders.get_mut(target).unwrap();
                    target.letters.insert(target.next, letter);
                    target.next += 1;
                }
            }
            ["UID", "EXPUNGE", uid] => {
                let uid: u32 = uid.parse().unwrap();
                let drawer = self.drawer(&mut office)?;
                let is_marked = |letter: &Letter| letter.flags.contains("\\Deleted");
                drawer
                    .letters
                    .retain(|known, letter| *known != uid || !is_marked(letter));
            }
            ["EXPUNGE"] => {
                let drawer = self.drawer(&mut office)?;
                let letters = &mut drawer.letters;
                letters.retain(|_, letter| !letter.flags.contains("\\Deleted"));
            }
            ["NOOP" | "LOGOUT"] => {}
            _ => return Err(format!("what is {words:?}")),
        }
        Ok("done".into())
    }

    fn drawer<'a>(&self, office: &'a mut Office) -> Result<&'a mut Drawer, String> {
        let name = self.folder.as_ref().ok_or("no folder is open")?;
        office
            .folders
            .get_mut(name)
            .ok_or("the folder is gone".into())
    }
}

/// The items have their brackets, for example `BODY.PEEK[]<0.100>`.
fn add_item(item: &str, letter: &Letter, (largest, surplus): (usize, usize), data: &mut Vec<u8>) {
    let content = &letter.content;
    let (name, part) = if item == "UID" {
        return;
    } else if item == "RFC822.SIZE" {
        data.extend(format!(" RFC822.SIZE {}", content.len() + surplus).as_bytes());
        return;
    } else if let Some(place) = item.strip_prefix("BODY.PEEK[]<") {
        let (start, length) = place.trim_end_matches('>').split_once('.').unwrap();
        let (start, length): (usize, usize) = (start.parse().unwrap(), length.parse().unwrap());
        let start = start.min(content.len());
        let end = (start + length.min(largest)).min(content.len());
        (format!("BODY[]<{start}>"), content[start..end].to_vec())
    } else {
        let names = item.split_once('(').unwrap().1.trim_end_matches(")]");
        let names: Vec<_> = names.split(' ').collect();
        let text = String::from_utf8_lossy(content).into_owned();
        let header = text.split("\r\n\r\n").next().unwrap();
        let mut is_wanted = false;
        let lines = header.split("\r\n").filter(|line| {
            // A line can go on in the next one.
            if !line.starts_with([' ', '\t']) {
                let name = line.split(':').next().unwrap().to_ascii_uppercase();
                is_wanted = names.contains(&&*name);
            }
            is_wanted
        });
        let lines: String = lines.map(|line| format!("{line}\r\n")).collect();
        (item.replace(".PEEK", ""), (lines + "\r\n").into_bytes())
    };
    data.extend(format!(" {name} {{{}}}\r\n", part.len()).as_bytes());
    data.extend(part);
}

fn fits(letter: &Letter, criteria: &[&str]) -> bool {
    let text = String::from_utf8_lossy(&letter.content).to_lowercase();
    let (header, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let line = |name: &str| {
        let mut lines = header.split("\r\n");
        let line = lines.find(|line| line.starts_with(name));
        line.unwrap_or_default().to_owned()
    };
    let mut criteria = criteria.iter();
    while let Some(key) = criteria.next() {
        let mut value = || criteria.next().unwrap().to_lowercase();
        let is_good = match *key {
            "ALL" => true,
            "CHARSET" => {
                value();
                true
            }
            "UNSEEN" => !letter.flags.contains("\\Seen"),
            "DELETED" => letter.flags.contains("\\Deleted"),
            "UNFLAGGED" => !letter.flags.contains("\\Flagged"),
            "UNKEYWORD" => {
                let keyword = value();
                !letter
                    .flags
                    .iter()
                    .any(|flag| flag.to_lowercase() == keyword)
            }
            "NOT" => {
                assert_eq!(value(), "x-gm-labels");
                let label = format!("label {}", value());
                let mut flags = letter.flags.iter();
                !flags.any(|flag| flag.to_lowercase() == label)
            }
            "FROM" => line("from:").contains(&value()),
            "TO" => line("to:").contains(&value()),
            "SUBJECT" => line("subject:").contains(&value()),
            "BODY" => body.contains(&value()),
            "SINCE" => letter.day >= day(&value()),
            other => panic!("nobody has taught this server {other}"),
        };
        if !is_good {
            return false;
        }
    }
    true
}

/// `1-feb-2024`
fn day(text: &str) -> (i16, i8, i8) {
    let parts: Vec<_> = text.split('-').collect();
    let months = "janfebmaraprmayjunjulaugsepoctnovdec";
    let month = months.find(parts[1]).unwrap() / 3 + 1;
    (
        parts[2].parse().unwrap(),
        month.try_into().unwrap(),
        parts[0].parse().unwrap(),
    )
}

async fn say(writer: &mut OwnedWriteHalf, data: &[u8]) -> Option<()> {
    writer.write_all(data).await.ok()
}

/// The number of a command, its words, and the command as one text.
async fn read(
    reader: &mut BufReader<OwnedReadHalf>,
    writer: &mut OwnedWriteHalf,
) -> Option<(String, Words, String)> {
    let mut words = Vec::new();
    let mut whole = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        let line = line.trim_end_matches(['\r', '\n']);
        let size = line
            .strip_suffix('}')
            .and_then(|line| line.rsplit_once('{'));
        let Some((line, size)) = size else {
            whole += line;
            add_words(line, &mut words);
            break;
        };
        whole += line;
        add_words(line, &mut words);
        say(writer, b"+ go on\r\n").await?;
        let mut value = vec![0; size.parse().unwrap()];
        reader.read_exact(&mut value).await.ok()?;
        let value = String::from_utf8(value).unwrap();
        whole += &value;
        words.push(value);
    }
    let tag = words.remove(0);
    let (_, command) = whole.split_once(' ').unwrap();
    Some((tag, words, command.into()))
}

/// Brackets and lists in brackets stay one word.
fn add_words(line: &str, words: &mut Words) {
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            ' ' => {}
            '(' | ')' => words.push(letter.into()),
            '"' => {
                let mut text = String::new();
                while let Some(letter) = letters.next() {
                    match letter {
                        '"' => break,
                        '\\' => text.extend(letters.next()),
                        letter => text.push(letter),
                    }
                }
                words.push(text);
            }
            letter => {
                let mut word = String::from(letter);
                let mut is_inside = false;
                while let Some(next) =
                    letters.next_if(|next| is_inside || !matches!(next, ' ' | '(' | ')'))
                {
                    is_inside = next == '[' || is_inside && next != ']';
                    word.push(next);
                }
                words.push(word);
            }
        }
    }
}
