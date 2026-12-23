//! Pictures reach the focused composer through GPUI on Desktop and the paste event on the web.
use super::{App, Channels, Context, Pane, Window, composer::MAX_FILES, platform::Picked};
use gpui_kit::{ClipboardEntry, ClipboardItem};
use nexus_board_client::MAX_ATTACHMENT_BYTES;
#[cfg(any(feature = "native", target_family = "wasm"))]
use nexus_desktop_ui::message_file;
use nexus_desktop_ui::message_image;

const TOO_BIG: &str = "Files can be up to 4 MB.";
const IMAGE_TYPES: &str = "Paste a PNG, JPEG, GIF or WebP image.";

/// Leave ordinary text to the textarea, including text copied alongside an image.
/// A file manager can offer both a file and its path. Don't put the path into the message.
fn pasted(item: &ClipboardItem) -> (Vec<Picked>, bool) {
    let mut files = Vec::new();
    let mut text = false;
    let mut paths = false;
    for entry in item.entries() {
        if files.len() > MAX_FILES {
            break;
        }
        match entry {
            ClipboardEntry::Image(image) => {
                let (name, mime) = message_image::pasted(image);
                files.push(if !message_image::is_image_type(Some(mime)) {
                    Picked::Problem(IMAGE_TYPES)
                } else if image.bytes.len() as u64 > MAX_ATTACHMENT_BYTES {
                    Picked::Problem(TOO_BIG)
                } else {
                    Picked::File {
                        name,
                        bytes: image.bytes.clone(),
                    }
                });
            }
            ClipboardEntry::String(value) => text |= !value.text().is_empty(),
            ClipboardEntry::ExternalPaths(list) => {
                paths |= !list.paths().is_empty();
                #[cfg(feature = "native")]
                for path in list.paths() {
                    if message_file::image_type(&path.to_string_lossy()).is_some() {
                        files.push(Picked::Path(path.clone()));
                        if files.len() > MAX_FILES {
                            break;
                        }
                    }
                }
            }
        }
    }
    let consume = !files.is_empty() && (paths || !text);
    (files, consume)
}

impl Channels {
    pub(super) fn paste_handler(
        &self,
        pane: Pane,
        cx: &Context<Self>,
    ) -> impl Fn(&ClipboardItem, &mut Window, &mut App) -> bool + 'static {
        let view = cx.weak_entity();
        move |item, window, cx| {
            let (files, consume) = pasted(item);
            if files.is_empty() {
                return false;
            }
            view.update(cx, |this, cx| this.attach_files(pane, files, window, cx))
                .is_ok()
                && consume
        }
    }

    /// A page-level paste event can belong to another field, such as search.
    #[cfg(target_family = "wasm")]
    pub fn paste_images(&mut self, images: Vec<message_file::Offered>, w: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::Focusable as _;
        let Some(pane) = [Pane::Channel, Pane::Thread]
            .into_iter()
            .find(|pane| self.pane(*pane).input.focus_handle(cx).is_focused(w))
        else {
            return;
        };
        let files = images
            .into_iter()
            .filter_map(|mut image| {
                let mime = image.media_type.as_str();
                if !mime.starts_with("image/") && message_file::image_type(&image.name).is_none() {
                    return None;
                }
                if image.size as u64 > MAX_ATTACHMENT_BYTES {
                    return Some(Picked::Problem(TOO_BIG));
                }
                if let Some(extension) = mime.strip_prefix("image/") {
                    if !message_image::is_image_type(Some(mime)) {
                        return Some(Picked::Problem(IMAGE_TYPES));
                    }
                    if message_file::image_type(&image.name) != Some(mime) {
                        image.name = format!("Pasted image.{extension}");
                    }
                }
                Some(Picked::Clipboard(image))
            })
            .take(MAX_FILES + 1)
            .collect();
        self.attach_files(pane, files, w, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_ATTACHMENT_BYTES, Picked, pasted};
    use gpui_kit::{ClipboardEntry, ClipboardItem, Image, ImageFormat};

    #[test]
    fn text_stays_inline_and_images_keep_their_original_bytes() {
        let mut item = ClipboardItem::new_string("a caption".into());
        let (files, take) = pasted(&item);
        assert!(!take && files.is_empty());
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            item.entries
                .push(ClipboardEntry::Image(Image::from_bytes(format, vec![1, 2])));
        }
        let (files, take) = pasted(&item);
        assert!(!take);
        assert_eq!(files.len(), 2);
        assert!(matches!(&files[0], Picked::File { name, bytes } if name == "Pasted image.png" && bytes == &[1, 2]));
        assert!(matches!(&files[1], Picked::File { name, .. } if name == "Pasted image.jpeg"));
    }

    #[test]
    fn oversize_images_give_an_error_before_upload() {
        let item = ClipboardItem::new_image(&Image::from_bytes(
            ImageFormat::Png,
            vec![0; MAX_ATTACHMENT_BYTES as usize + 1],
        ));
        let (files, take) = pasted(&item);
        assert!(take);
        assert!(matches!(&files[..], [Picked::Problem(_)]));
    }
}
