//! The system voice: the Mac's speech synthesizer (AppKit's `NSSpeechSynthesizer`). Nexus speaks with the Gateway's
//! voice (`gateway_voice.rs`), and with this one when the Gateway has none. It takes the best English voice installed,
//! a premium or enhanced one, unless the person's own default already is one.
//! It runs on the main thread, where AppKit wants it. The pane polls whether it still speaks; it has no word events here,
//! so the pane pulses the level as the web does for a voice that sends none.
//!
//! Voice mode is built for macOS only. Elsewhere the voice says nothing, and the composer shows no voice button.

/// What the pane needs of a voice.
pub trait Speaker {
    /// Start saying `text`; false when it could not start.
    fn speak(&mut self, text: &str) -> bool;
    /// Stop at once.
    fn stop(&mut self);
    /// Whether it still speaks.
    fn speaking(&self) -> bool;
}

/// Whether this build has voice mode.
pub const BUILT: bool = cfg!(target_os = "macos");

/// The system's voice.
pub fn system() -> Box<dyn Speaker> {
    Box::new(SystemVoice::default())
}

// AVSpeechSynthesizer is AVFAudio's, a framework this app does not link yet; NSSpeechSynthesizer is AppKit's and says
// the same system voices. Its deprecation is only that pointer.
#[cfg(target_os = "macos")]
#[derive(Default)]
#[allow(deprecated)]
struct SystemVoice {
    synthesizer: Option<objc2::rc::Retained<objc2_app_kit::NSSpeechSynthesizer>>,
}

#[cfg(target_os = "macos")]
#[allow(deprecated)]
impl Speaker for SystemVoice {
    fn speak(&mut self, text: &str) -> bool {
        let synthesizer = self.synthesizer.get_or_insert_with(|| {
            let synthesizer = objc2_app_kit::NSSpeechSynthesizer::new();
            if let Some(voice) = best_installed_voice() {
                synthesizer.setVoice(Some(&objc2_foundation::NSString::from_str(&voice)));
            }
            synthesizer
        });
        synthesizer.stopSpeaking();
        synthesizer.startSpeakingString(&objc2_foundation::NSString::from_str(text))
    }

    fn stop(&mut self) {
        if let Some(synthesizer) = &self.synthesizer {
            synthesizer.stopSpeaking();
        }
    }

    fn speaking(&self) -> bool {
        self.synthesizer
            .as_ref()
            .is_some_and(|synthesizer| synthesizer.isSpeaking())
    }
}

/// The best installed voice, when it is better than the person's default ([`best_voice`]).
#[cfg(target_os = "macos")]
#[allow(deprecated)]
fn best_installed_voice() -> Option<String> {
    use objc2_app_kit::{NSSpeechSynthesizer, NSVoiceLocaleIdentifier};
    let locale = |voice: &objc2_foundation::NSString| {
        let attributes = NSSpeechSynthesizer::attributesForVoice(voice);
        // SAFETY: the key is AppKit's own constant.
        let key = unsafe { NSVoiceLocaleIdentifier };
        attributes
            .objectForKey(key)
            .and_then(|value| value.downcast::<objc2_foundation::NSString>().ok())
            .map(|value| value.to_string())
            .unwrap_or_default()
    };
    let default = NSSpeechSynthesizer::defaultVoice();
    let voices: Vec<(String, String)> = NSSpeechSynthesizer::availableVoices()
        .iter()
        .map(|voice| (voice.to_string(), locale(&voice)))
        .collect();
    best_voice(&(default.to_string(), locale(&default)), &voices)
}

/// A voice's quality from its identifier: premium 2, enhanced 1, compact and the older ones 0.
fn quality(identifier: &str) -> u8 {
    let identifier = identifier.to_ascii_lowercase();
    if identifier.contains("premium") {
        2
    } else if identifier.contains("enhanced") {
        1
    } else {
        0
    }
}

/// The voice to use instead of `default` (`(identifier, locale)`), or `None` to keep it: the best premium or enhanced
/// English voice, in the default's own English when it has one (`en_US`, else any `en`). A default that is already
/// premium or enhanced is the person's choice, and stays.
pub(crate) fn best_voice(default: &(String, String), voices: &[(String, String)]) -> Option<String> {
    if quality(&default.0) > 0 {
        return None;
    }
    let tag = |locale: &str| locale.to_ascii_lowercase().replace('-', "_");
    let want = match tag(&default.1) {
        locale if locale.starts_with("en") => locale,
        _ => "en_us".to_string(),
    };
    let mut best = None;
    let mut top = 0;
    for (identifier, locale) in voices {
        let locale = tag(locale);
        let fit = if locale == want {
            2
        } else if locale.split('_').next() == Some("en") {
            1
        } else {
            0
        };
        let quality = quality(identifier);
        if fit == 0 || quality == 0 {
            continue;
        }
        let score = fit * 10 + quality;
        if score > top {
            top = score;
            best = Some(identifier.clone());
        }
    }
    best
}

#[cfg(not(target_os = "macos"))]
#[derive(Default)]
struct SystemVoice;

#[cfg(not(target_os = "macos"))]
impl Speaker for SystemVoice {
    fn speak(&mut self, _: &str) -> bool {
        false
    }

    fn stop(&mut self) {}

    fn speaking(&self) -> bool {
        false
    }
}
