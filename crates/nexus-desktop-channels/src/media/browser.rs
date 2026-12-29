//! Bind a local object URL to a media element only. The canvas owns the viewer's toolbar.
use super::*;

struct Clip {
    video: web_sys::Element,
    url: String,
}

impl Drop for Clip {
    fn drop(&mut self) {
        self.video.remove();
        if self.video.remove_attribute("src").is_err() {
            log::debug!("Could not detach the video source");
        }
        if web_sys::Url::revoke_object_url(&self.url).is_err() {
            log::debug!("Could not release the video URL");
        }
    }
}

impl Render for Clip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

pub(super) fn player(format: VideoFormat, bytes: &[u8], cx: &mut App) -> Option<AnyView> {
    let document = web_sys::window()?.document()?;
    let video = document.create_element("video").ok()?;
    for key in ["controls", "playsinline", "autoplay"] {
        video.set_attribute(key, "").ok()?;
    }
    let top = tokens::HEAD;
    let style = format!(
        "position:fixed;z-index:1000;left:0;top:{top}px;width:100%;height:calc(100% - {top}px);object-fit:contain"
    );
    video.set_attribute("style", &style).ok()?;
    let kind = web_sys::BlobPropertyBag::new();
    kind.set_type(format.mime());
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &kind).ok()?;
    let clip = Clip {
        video,
        url: web_sys::Url::create_object_url_with_blob(&blob).ok()?,
    };
    clip.video.set_attribute("src", &clip.url).ok()?;
    document.body()?.append_child(&clip.video).ok()?;
    Some(cx.new(|_| clip).into())
}
