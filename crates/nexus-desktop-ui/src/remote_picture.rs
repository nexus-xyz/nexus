//! Pictures in Markdown the app did not write: an answer, a file, a page, a message. A picture's address can carry data
//! to its host (`https://host/x.png?d=...`), and drawing the picture sends it, with no press from the person. So no
//! text view loads one ([`source`]). A picture on the web draws as a link that names its host, and a press opens it in
//! the browser. A picture carried in the text itself (`data:`) still draws.
//!
//! [`source`] is the rule: it has no way to a file, a network share or the web. The link is what the person sees in the
//! picture's place. A form of picture the link does not know, or an address that is not on the web, shows its alternative
//! text.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

use data_url::DataUrl;
use gpui_kit::base::text::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
    markdown_ast as mdast,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::external_link;
use crate::i18n::tr;

/// The link's node name.
const LINK: &str = "nexus-remote-picture";
/// The node name of a block of HTML with a picture in it.
const HTML: &str = "nexus-remote-picture-html";
/// The most characters of a host or an alternative text a link shows.
const SHOWN: usize = 48;

/// What a text view draws for a picture's address: the picture a `data:` address holds, and nothing for any other.
pub(crate) fn source(uri: &SharedUri) -> ImageSource {
    match embedded(uri) {
        Some(image) => ImageSource::Image(image),
        // Answered now, so the view shows the alternative text at once.
        None => ImageSource::Custom(Arc::new(|_, _| {
            Some(Err(ImageCacheError::Asset(
                "a picture outside the text is not loaded".into(),
            )))
        })),
    }
}

/// The picture in a `data:` address. Kept for a while: a view asks on every frame, and decoding takes time.
fn embedded(uri: &SharedUri) -> Option<Arc<Image>> {
    type Decoded = VecDeque<(SharedUri, Option<Arc<Image>>)>;
    static DECODED: Mutex<Decoded> = Mutex::new(VecDeque::new());
    const KEPT: usize = 16;

    if !uri.get(..5).is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:")) {
        return None;
    }
    let mut decoded = DECODED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // By the text's place in memory, not its characters: a picture is megabytes of them. An entry keeps its text, so
    // no other text can take that place.
    let same = |kept: &SharedUri| kept.as_ptr() == uri.as_ptr() && kept.len() == uri.len();
    if let Some((_, image)) = decoded.iter().find(|(kept, _)| same(kept)) {
        return image.clone();
    }
    let image = decode(uri);
    decoded.push_back((uri.clone(), image.clone()));
    if decoded.len() > KEPT {
        decoded.pop_front();
    }
    image
}

fn decode(uri: &str) -> Option<Arc<Image>> {
    let data = DataUrl::process(uri).ok()?;
    let mime = data.mime_type();
    let format = ImageFormat::from_mime_type(&format!("{}/{}", mime.type_, mime.subtype))?;
    let (bytes, _) = data.decode_to_vec().ok()?;
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// The Markdown extensions every text view starts from. A view with its own set builds on this one.
pub fn extensions() -> MarkdownExtensions {
    static EXTENSIONS: OnceLock<MarkdownExtensions> = OnceLock::new();
    EXTENSIONS
        .get_or_init(|| {
            MarkdownExtensions::default()
                .plugin(PictureLinks)
                .block_parser(|node, _| match node {
                    mdast::Node::Html(html) => {
                        let linked = with_links(&html.value)?;
                        Some(MarkdownNode::new(HTML, SharedString::from(linked)).text(html.value.clone()))
                    }
                    _ => None,
                })
                .block_renderer(HTML, |node, _, _| {
                    let html = node.data::<SharedString>().cloned().unwrap_or_default();
                    let at = node.source_range().map_or(0, |range| range.start);
                    external_link::html_view(("remote-picture-html", at), html)
                })
        })
        .clone()
}

/// A picture on the web, as the text names it.
#[derive(Debug, Clone, PartialEq)]
struct Picture {
    address: String,
    alt: String,
}

impl Picture {
    /// None when `address` is not on the web: a link would not open it (`external_link::LINK`).
    fn new(address: &str, alt: &str) -> Option<Picture> {
        let url = external_link::checked(address, external_link::POPUP).ok()?;
        Some(Picture {
            address: url.to_string(),
            alt: words(alt),
        })
    }

    /// The link's words. The host is the address's own, never the text's: the text can say anything.
    fn label(&self) -> String {
        let url = url::Url::parse(&self.address).ok();
        let host = end_of(url.as_ref().and_then(|url| url.host_str()).unwrap_or_default());
        if self.alt.is_empty() {
            tr("Picture from {host}").replace("{host}", &host)
        } else {
            // The text's own words go in last, so a `{host}` in them stays as written.
            tr("{alt} (picture from {host})")
                .replace("{host}", &host)
                .replace("{alt}", &start_of(&self.alt))
        }
    }
}

/// `alt` on one line, without the characters that turn the direction of the text after them: they could show the host
/// backwards.
fn words(alt: &str) -> String {
    alt.replace(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'), "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn start_of(text: &str) -> String {
    match text.char_indices().nth(SHOWN) {
        Some((cut, _)) => format!("{}…", text[..cut].trim_end()),
        None => text.to_string(),
    }
}

/// A long host keeps its end: that part says whose it is.
fn end_of(host: &str) -> String {
    match host.char_indices().rev().nth(SHOWN - 1) {
        Some((cut, _)) if cut > 0 => format!("…{}", &host[cut..]),
        _ => host.to_string(),
    }
}

/// Draws a picture on the web as its link: `![alt](address)`, `![alt][name]` and an `<img>` in a line of text.
struct PictureLinks;

impl MarkdownPlugin for PictureLinks {
    fn name(&self) -> &str {
        LINK
    }

    fn parse(&self, node: &mdast::Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let picture = match node {
            mdast::Node::Image(image) => Picture::new(&image.url, &image.alt)?,
            mdast::Node::ImageReference(image) => {
                Picture::new(definition(cx.source(), &image.identifier)?, &image.alt)?
            }
            mdast::Node::Html(html) => {
                let (tag, rest) = image_tag(html.value.trim())?;
                rest.is_empty().then_some(())?;
                tag.picture()?
            }
            _ => return None,
        };
        let label = picture.label();
        let parsed = MarkdownNode::new(LINK, picture).text(label);
        // Copying the text as Markdown keeps the picture as written.
        Some(match cx.node_source(node) {
            Some(source) => parsed.markdown(source),
            None => parsed,
        })
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let picture = node.data::<Picture>()?;
        // A picture inside a link (a badge) already has the link's underline, and a press opens that link.
        if context.text_style().underline.is_some() {
            return None;
        }
        let at = node.source_range().map_or(0, |range| range.start);
        let address = SharedString::from(picture.address.clone());
        Some(InlineElement::new(
            div()
                .id(("remote-picture", at))
                .debug_selector(|| "remote-picture".into())
                .role(Role::Link)
                .aria_label(node.as_text().to_string())
                .whitespace_nowrap()
                .text_color(cx.theme().link)
                .underline()
                .cursor_pointer()
                .child(node.as_text().to_string())
                .on_click(move |event, _, cx| {
                    cx.stop_propagation();
                    external_link::open_clicked(&address, event, cx);
                }),
        ))
    }
}

/// The address `[name]: address` gives a reference in `source`. `name` is as the parser gives it: lowercase, with
/// single spaces.
fn definition<'a>(source: &'a str, name: &str) -> Option<&'a str> {
    source.lines().find_map(|line| {
        let (label, rest) = line.trim_start().strip_prefix('[')?.split_once("]:")?;
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        (label.to_lowercase() == name.to_lowercase()).then_some(())?;
        let rest = rest.trim_start();
        match rest.strip_prefix('<') {
            Some(rest) => rest.split_once('>').map(|(address, _)| address),
            None => rest.split_whitespace().next(),
        }
    })
}

/// An `<img>` tag's address and alternative text, as the HTML writes them.
#[derive(Default)]
struct ImageTag<'a> {
    src: &'a str,
    alt: &'a str,
}

impl ImageTag<'_> {
    fn picture(&self) -> Option<Picture> {
        Picture::new(&unescaped(self.src), &unescaped(self.alt))
    }
}

/// `html` split after the `<img>` tag it starts with. It reads what people write, not all of HTML: what it misses
/// draws no link and still loads nothing.
fn image_tag(html: &str) -> Option<(ImageTag<'_>, &str)> {
    let named = html.get(..4).is_some_and(|start| start.eq_ignore_ascii_case("<img"));
    let mut rest = html
        .get(4..)
        .filter(|rest| named && rest.starts_with([' ', '\t', '\r', '\n', '/', '>']))?;
    let mut tag = ImageTag::default();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if let Some(rest) = rest.strip_prefix('>') {
            return Some((tag, rest));
        }
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))?;
        let name = &rest[..end];
        rest = &rest[end..];
        let Some(value) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let (value, after) = match value.chars().next()? {
            quote @ ('"' | '\'') => value[1..].split_once(quote)?,
            _ => value.split_at(value.find(|c: char| c.is_whitespace() || c == '>')?),
        };
        rest = after;
        // As a browser: the first of two attributes with one name counts.
        if name.eq_ignore_ascii_case("src") && tag.src.is_empty() {
            tag.src = value;
        } else if name.eq_ignore_ascii_case("alt") && tag.alt.is_empty() {
            tag.alt = value;
        }
    }
}

/// `html` with a link in place of each picture on the web, or None when it has none. Inside a link, a picture becomes
/// its words, since a link holds no other link.
fn with_links(html: &str) -> Option<String> {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let mut in_link = false;
    let mut found = false;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((tag, after)) = image_tag(rest)
            && let Some(picture) = tag.picture()
        {
            let label = escaped(&picture.label());
            if in_link {
                out.push_str(&label);
            } else {
                out.push_str(&format!("<a href=\"{}\">{label}</a>", escaped(&picture.address)));
            }
            rest = after;
            found = true;
            continue;
        }
        let tag = rest.as_bytes();
        if tag.len() > 2 && tag[1].eq_ignore_ascii_case(&b'a') && (tag[2] == b'>' || tag[2].is_ascii_whitespace()) {
            in_link = true;
        } else if tag.len() > 3 && tag[..3].eq_ignore_ascii_case(b"</a") && !tag[3].is_ascii_alphanumeric() {
            in_link = false;
        }
        out.push('<');
        rest = &rest[1..];
    }
    out.push_str(rest);
    found.then_some(out)
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn unescaped(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests;
