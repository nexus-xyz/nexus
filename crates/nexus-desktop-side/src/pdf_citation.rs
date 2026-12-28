//! Copy with citation in the PDF reader: the passage, then a line saying where it is from, "— Author, Short Title,
//! p. 56". The author and the title come from the PDF's document information (`/Info`), read with the page labels
//! when it opens, off the UI thread; the pages are its printed labels. Without a title the file's name stands in, and
//! without printed labels the file's own pages, "p. 70 of the PDF".

use hayro::hayro_syntax::Pdf;

/// The longest author or title read, in bytes.
const INFO_BYTES: usize = 4096;

/// Who wrote the PDF and what it is called, as its document information gives them. Either may be missing.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Info {
    pub title: Option<String>,
    pub author: Option<String>,
}

impl Info {
    /// Read once, off the UI thread. Metadata that does not read leaves it empty, never stops the PDF opening.
    pub fn read(pdf: &Pdf) -> Self {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let metadata = pdf.metadata();
            Info {
                title: metadata.title.as_deref().and_then(one_line),
                author: metadata.author.as_deref().and_then(one_line),
            }
        }))
        .unwrap_or_default()
    }
}

/// A metadata string on one line, its whitespace collapsed; none when empty or unreadable.
fn one_line(bytes: &[u8]) -> Option<String> {
    let text = super::pdf_labels::text_string(bytes, INFO_BYTES)?;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty() && !line.contains(char::is_control)).then_some(line)
}

/// The names in an author field. They part at semicolons; else at commas between full names ("Ian Goodfellow, Yoshua
/// Bengio", not the comma of "Prince, Simon") and at "and" or "&".
fn names(field: &str) -> Vec<&str> {
    fn tidy<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
        names
            .map(|name| {
                let name = name.trim();
                name.strip_prefix("and ").unwrap_or(name).trim()
            })
            .filter(|name| !name.is_empty())
            .collect()
    }
    fn parts(text: &str) -> Vec<&str> {
        tidy(text.split(" and ").flat_map(|part| part.split('&')))
    }
    if field.contains(';') {
        return tidy(field.split(';'));
    }
    let commas: Vec<&str> = tidy(field.split(','));
    if commas.len() > 1 && commas.iter().all(|piece| piece.contains(' ')) {
        commas.into_iter().flat_map(parts).collect()
    } else {
        parts(field)
    }
}

/// The authors as cited: one by name, two as "A and B", more as the first and "et al.".
fn authors(field: &str) -> Option<String> {
    match names(field).as_slice() {
        [] => None,
        [one] => Some(one.to_string()),
        [first, second] => Some(format!("{first} and {second}")),
        [first, ..] => Some(format!("{first} et al.")),
    }
}

/// A title up to its first colon, so a subtitle stays out.
fn short_title(title: &str) -> &str {
    title.split(':').next().unwrap_or(title).trim()
}

/// Pages `first` to `last` as cited, each its page in the file (from 1) and its printed label if it has one: the
/// labels, "p. 56" or "pp. 56–57"; without a label at either end, the file's pages, "p. 70 of the PDF".
pub(crate) fn pages(first: (usize, Option<&str>), last: (usize, Option<&str>)) -> String {
    match (first.1, last.1) {
        (Some(one), Some(other)) if one == other => format!("p. {one}"),
        (Some(one), Some(other)) => format!("pp. {one}–{other}"),
        _ if first.0 == last.0 => format!("p. {} of the PDF", first.0),
        _ => format!("pp. {}–{} of the PDF", first.0, last.0),
    }
}

/// Pages `first` to `last` as a message to the agent names them: the printed ones and the file's, "p. 56 (file 70)" or
/// "pp. 56–57 (file 70–71)", since the agent reads the file by its own page numbers. Without a label at either end, as
/// `pages` says: the file's pages alone.
pub(crate) fn pages_in_file(first: (usize, Option<&str>), last: (usize, Option<&str>)) -> String {
    let printed = pages(first, last);
    if first.1.is_none() || last.1.is_none() {
        return printed;
    }
    if first.0 == last.0 {
        format!("{printed} (file {})", first.0)
    } else {
        format!("{printed} (file {}–{})", first.0, last.0)
    }
}

/// What the PDF is called as a citation names it: its short title, or else the file's name at `path` without its
/// extension.
pub(crate) fn title(info: &Info, path: &str) -> String {
    let file = std::path::Path::new(path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(path);
    info.title
        .as_deref()
        .map(short_title)
        .filter(|title| !title.is_empty())
        .unwrap_or(file)
        .to_owned()
}

/// Where a passage from pages `first` to `last` of the PDF at `path` is from (`pages`): its authors, its short title
/// or else the file's name, and the pages.
pub(crate) fn citation(info: &Info, path: &str, first: (usize, Option<&str>), last: (usize, Option<&str>)) -> String {
    let title = title(info, path);
    info.author
        .as_deref()
        .and_then(authors)
        .into_iter()
        .chain([title, pages(first, last)])
        .collect::<Vec<_>>()
        .join(", ")
}

/// The passage `text` with its citation on the line after it.
pub(crate) fn cited(text: &str, citation: &str) -> String {
    format!("{text}\n— {citation}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(author: Option<&str>, title: Option<&str>) -> Info {
        Info {
            author: author.map(str::to_owned),
            title: title.map(str::to_owned),
        }
    }

    const BOOK: &str = "reading/UnderstandingDeepLearning.pdf";

    #[test]
    fn one_author_cites_by_name_with_the_short_title_and_the_printed_page() {
        let book = info(Some("Simon J. D. Prince"), Some("Understanding Deep Learning"));
        assert_eq!(
            citation(&book, BOOK, (70, Some("56")), (70, Some("56"))),
            "Simon J. D. Prince, Understanding Deep Learning, p. 56"
        );
        // A comma inside one name ("family, given") parts nothing.
        let inverted = info(Some("Prince, Simon J. D."), Some("Understanding Deep Learning"));
        assert_eq!(
            citation(&inverted, BOOK, (70, Some("56")), (70, Some("56"))),
            "Prince, Simon J. D., Understanding Deep Learning, p. 56"
        );
    }

    #[test]
    fn two_authors_are_both_named_and_more_than_two_cite_the_first_et_al() {
        let pair = info(
            Some("Richard S. Sutton and Andrew G. Barto"),
            Some("Reinforcement Learning"),
        );
        assert_eq!(
            citation(&pair, BOOK, (3, Some("1")), (3, Some("1"))),
            "Richard S. Sutton and Andrew G. Barto, Reinforcement Learning, p. 1"
        );
        let many = info(
            Some("Ian Goodfellow, Yoshua Bengio, and Aaron Courville"),
            Some("Deep Learning"),
        );
        assert_eq!(
            citation(&many, BOOK, (20, Some("12")), (20, Some("12"))),
            "Ian Goodfellow et al., Deep Learning, p. 12"
        );
        assert_eq!(
            authors("A. Vaswani; N. Shazeer; N. Parmar").as_deref(),
            Some("A. Vaswani et al.")
        );
        assert_eq!(authors("Kingma & Ba").as_deref(), Some("Kingma and Ba"));
    }

    #[test]
    fn a_title_with_a_subtitle_cites_up_to_its_colon() {
        let paper = info(
            Some("Ada Lovelace"),
            Some("Notes on the Analytical Engine: With a Translation"),
        );
        assert_eq!(
            citation(&paper, BOOK, (5, Some("5")), (5, Some("5"))),
            "Ada Lovelace, Notes on the Analytical Engine, p. 5"
        );
    }

    #[test]
    fn without_metadata_the_file_name_stands_in_and_without_labels_the_file_page_says_so() {
        let none = Info::default();
        assert_eq!(
            citation(&none, BOOK, (76, Some("62")), (77, Some("63"))),
            "UnderstandingDeepLearning, pp. 62–63"
        );
        assert_eq!(
            citation(&none, "notes/scan.pdf", (70, None), (70, None)),
            "scan, p. 70 of the PDF"
        );
        // An author with no title still names the file; an empty title is no title.
        let author_only = info(Some("Ada Lovelace"), Some(" : "));
        assert_eq!(
            citation(&author_only, "notes/scan.pdf", (2, None), (2, None)),
            "Ada Lovelace, scan, p. 2 of the PDF"
        );
    }

    #[test]
    fn a_passage_over_pages_cites_their_range_by_labels_or_else_by_the_files_pages() {
        let book = info(None, Some("Understanding Deep Learning"));
        assert_eq!(
            citation(&book, BOOK, (76, Some("62")), (77, Some("63"))),
            "Understanding Deep Learning, pp. 62–63"
        );
        assert_eq!(
            citation(&book, BOOK, (14, Some("xiv")), (15, Some("1"))),
            "Understanding Deep Learning, pp. xiv–1"
        );
        // One end without a label: the file's pages, both of them.
        assert_eq!(
            citation(&book, BOOK, (1, None), (2, Some("ii"))),
            "Understanding Deep Learning, pp. 1–2 of the PDF"
        );
    }

    #[test]
    fn a_message_to_the_agent_names_the_printed_page_and_the_file_page() {
        assert_eq!(pages_in_file((70, Some("56")), (70, Some("56"))), "p. 56 (file 70)");
        assert_eq!(
            pages_in_file((70, Some("56")), (71, Some("57"))),
            "pp. 56–57 (file 70–71)"
        );
        // Without labels the file's own pages are all there is.
        assert_eq!(pages_in_file((70, None), (70, None)), "p. 70 of the PDF");
        assert_eq!(pages_in_file((1, None), (2, Some("ii"))), "pp. 1–2 of the PDF");
    }

    #[test]
    fn the_citation_follows_the_passage_on_its_own_line() {
        assert_eq!(
            cited("Deep networks generalize.", "Understanding Deep Learning, p. 56"),
            "Deep networks generalize.\n— Understanding Deep Learning, p. 56"
        );
    }

    #[test]
    fn the_document_information_reads_from_the_pdf() {
        let bytes = super::super::pdf::tests::pdf_described(
            &[""],
            "",
            "/Info << /Title (Understanding Deep Learning) /Author (Simon J. D. Prince) >>",
        );
        let pdf = Pdf::new(std::sync::Arc::new(bytes)).expect("the PDF reads");
        assert_eq!(
            Info::read(&pdf),
            info(Some("Simon J. D. Prince"), Some("Understanding Deep Learning"))
        );
        let bare = Pdf::new(std::sync::Arc::new(super::super::pdf::tests::pdf(1))).expect("the PDF reads");
        assert_eq!(Info::read(&bare), Info::default());
    }
}
