//! A letter as Rich Text. It has the constructs that Word writes, and one word
//! for each of them.

use crate::office::{LANGUAGES, picture};

/// A file, and the words that a reader finds in it.
#[derive(Clone, Debug)]
pub struct RichText {
    pub content: String,
    /// The words that the pages show.
    pub shown: Vec<&'static str>,
    /// The words that only the text has.
    pub hidden: Vec<&'static str>,
}

/// Fonts for the letters of different languages, colors and styles, and what the
/// file says about itself.
pub const HEAD: &str = r#"{\rtf1\ansi\ansicpg1252\uc1\deff0
{\fonttbl{\f0\froman\fcharset0 Times New Roman;}{\f1\fswiss\fcharset0 Arial;}
{\f2\froman\fcharset238 Times New Roman CE;}{\f3\froman\fcharset161 Times New Roman Greek;}
{\f4\froman\fcharset204 Times New Roman Cyr;}{\f5\fnil\fcharset128 MS Mincho;}}
{\colortbl;\red0\green0\blue0;\red0\green0\blue255;}
{\stylesheet{\ql\fs24\snext0 Normal;}{\s1\sb240\sa60\keepn\outlinelevel0\b\f1\fs32\sbasedon0\snext0 heading 1;}}
{\info{\title Synthetic letter}{\author Erika Beispiel}{\keywords invented}
{\creatim\yr2013\mo12\dy23\hr10\min15}{\revtim\yr2014\mo1\dy7\hr8\min30}{\nofpages2}}
\paperw11906\paperh16838\margl1134\margr1134\margt1134\margb1134
"#;

/// An invitation that TextEdit of macOS saved, with a list in a list.
pub const TEXTEDIT: &[u8] = include_bytes!("../files/rich-text/textedit.rtf");

/// A picture as Word writes it.
#[must_use]
pub fn drawn(kind: &str, content: &[u8]) -> String {
    let content: String = content.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{{\\pict\\picscalex100\\picscaley100\\picwgoal1134\\pichgoal1134\\{kind} {content}}}")
}

/// A text box beside the text, with its copy for old programs.
#[must_use]
pub fn text_box(words: &str) -> String {
    let text = format!("\\pard\\plain\\fs24 {words}\\par");
    format!(
        "{{\\shp{{\\*\\shpinst\\shpleft5000\\shptop200\\shpright8000\\shpbottom1000\\shpfhdr0\
         \\shpbxcolumn\\shpbypara\\shpwr2\\shpwrk0\\shpfblwtxt0\\shpz0\\shplid1026\
         {{\\sp{{\\sn shapeType}}{{\\sv 202}}}}{{\\shptxt {text}}}}}\
         {{\\shprslt{{\\*\\do\\dobxcolumn\\dobypara\\dodhgt8192\\dptxbx{{\\dptxbxtext {text}}}\
         \\dpx5000\\dpy200\\dpxsize3000\\dpysize800}}}}}}"
    )
}

/// The same words as [`crate::office::docx`]. In addition, it has a text box, a
/// box with a cross and a list for a choice.
#[must_use]
pub fn letter() -> RichText {
    let row = |cells: [&str; 2]| {
        let [first, second] = cells;
        format!(
            "\\trowd\\trgaph108\\cellx3000\\cellx6000\\pard\\plain\\intbl\\fs24 {first}\\cell \
             {second}\\cell\\row\n"
        )
    };
    let body = [
        "{\\header\\pard\\plain Headerword\\par}{\\footer\\pard\\plain Footerword\\par}\n".into(),
        "\\pard\\plain\\s1\\sb240\\sa60\\keepn\\outlinelevel0\\b\\f1\\fs32 Headingword\\par\n"
            .into(),
        // The date of the last print is in the file, and it stays.
        "\\pard\\plain\\fs24 Stored {\\field{\\*\\fldinst{ DATE \\\\@ \"yyyy-MM-dd\" }}\
         {\\fldrslt{2013-12-23}}}\\par\n"
            .into(),
        "{\\b Boldword} middle {\\super\\chftn}{\\footnote\\pard\\plain{\\super\\chftn} \
         Footnoteword}{\\*\\atrfstart 1}discussed{\\*\\atrfend 1}{\\*\\atnid MM}\
         {\\*\\atnauthor Max Muster}\\chatn{\\*\\annotation{\\*\\atnref 1}\\pard\\plain \
         Commentword}\\par\n"
            .into(),
        "{\\field{\\*\\fldinst{HYPERLINK \"https://example.com/\"}}\
         {\\fldrslt{\\ul\\cf2 Linkword}}}\\par\n"
            .into(),
        row(["Cellone", "Celltwo"]),
        row(["Cellthree", "Cellfour"]),
        // Each language in the way in which Word writes it.
        "\\pard\\plain\\fs24 \\'dcberma\\'df {\\f2\\'bf\\'f3\\'b3\\'e6} \
         {\\f3\\'e2\\'e4\\'e5\\'eb\\'f5\\'e3\\'ec\\'df\\'e1} {\\f4\\'e1\\'f3\\'eb\\'ee\\'ea} \
         \\u1489?\\u1497?\\u1501? {\\f5\\'8b\\'e0\\'8a\\'7a}\\par\n"
            .into(),
        format!("{{\\*\\shppict{}}}", drawn("pngblip", &picture())),
        format!("{{\\nonshppict{}}}\\par\n", drawn("wmetafile8", b"")),
        text_box("Boxword"),
        "Signed {\\field{\\*\\fldinst{ FORMCHECKBOX {\\*\\formfield{\\fftype1\\ffres1\\ffhps20\
         {\\*\\ffname Signed}\\ffdefres0}}}}{\\fldrslt}} \
         {\\field{\\*\\fldinst{ FORMDROPDOWN {\\*\\formfield{\\fftype2\\ffres25\\ffhaslistbox\
         {\\*\\ffname Choice}\\ffdefres1{\\*\\ffl Otherword}{\\*\\ffl Choiceword}}}}}\
         {\\fldrslt}}\\par\n"
            .into(),
        "\\page Secondpage\\par\n}".into(),
    ];
    let mut shown = vec![
        "Headingword",
        "2013-12-23",
        "Boldword",
        "discussed",
        "Linkword",
        "Cellone",
        "Celltwo",
        "Cellthree",
        "Cellfour",
        "Boxword",
        "\u{2612}",
        "Choiceword",
        "Secondpage",
        "Headerword",
        "Footerword",
        "Footnoteword",
    ];
    shown.extend(LANGUAGES);
    RichText {
        content: format!("{HEAD}{}", body.concat()),
        shown,
        hidden: vec!["Commentword", "Muster"],
    }
}
