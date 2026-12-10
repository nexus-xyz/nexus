//! The Mac's system audio through a Core Audio process tap (macOS 14.2 and later). All of this crate's unsafe code is
//! here, behind [`Tap::open`] and `Drop`.
//!
//! Apple's steps, in order: a private mono tap of every process's output but Nexus's own (`CATapDescription`,
//! `AudioHardwareCreateProcessTap`); its UID and format; a private aggregate device whose tap list holds it
//! (`AudioHardwareCreateAggregateDevice`); an IO block on that device (`AudioDeviceCreateIOProcIDWithBlock`); start.
//! macOS asks for "System Audio Recording" the first time such a device starts, by the app's
//! `NSAudioCaptureUsageDescription`. Teardown runs the steps backwards. The tap does not mute what it taps.
//!
//! The block runs on a dispatch queue of its own, and hands each buffer's samples, as mono f32, to the sink.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Mutex;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::AnyThread as _;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_audio::{
    AudioDeviceCreateIOProcIDWithBlock, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID, AudioDeviceStart,
    AudioDeviceStop, AudioHardwareCreateAggregateDevice, AudioHardwareCreateProcessTap,
    AudioHardwareDestroyAggregateDevice, AudioHardwareDestroyProcessTap, AudioObjectGetPropertyData, AudioObjectID,
    AudioObjectPropertyAddress, AudioObjectPropertySelector, CATapDescription, kAudioAggregateDeviceIsPrivateKey,
    kAudioAggregateDeviceNameKey, kAudioAggregateDeviceTapAutoStartKey, kAudioAggregateDeviceTapListKey,
    kAudioAggregateDeviceUIDKey, kAudioHardwarePropertyTranslatePIDToProcessObject, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject, kAudioObjectUnknown, kAudioSubTapUIDKey,
    kAudioTapPropertyFormat, kAudioTapPropertyUID,
};
use objc2_core_audio_types::{AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSUUID};

/// Where the tap's samples go: mono f32, at the tap's rate.
pub type Sink = Box<dyn FnMut(&[f32]) + Send>;

/// Which step failed, with Core Audio's status.
#[derive(Debug, PartialEq, Eq)]
pub enum TapError {
    Create(i32),
    Uid(i32),
    Format(i32),
    Aggregate(i32),
    IoProc(i32),
    Start(i32),
}

type IoBlock = dyn Fn(
    NonNull<AudioTimeStamp>,
    NonNull<AudioBufferList>,
    NonNull<AudioTimeStamp>,
    NonNull<AudioBufferList>,
    NonNull<AudioTimeStamp>,
);

/// A running tap. Open and drop it on the same thread.
pub struct Tap {
    tap: AudioObjectID,
    device: AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    _block: RcBlock<IoBlock>,
    _queue: DispatchRetained<DispatchQueue>,
    /// The tap's sample rate.
    pub rate: f64,
}

fn address(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// Read one fixed-size property of `object` into `out`, with an optional qualifier.
///
/// # Safety
///
/// `T` must be the property's type, and `qualifier` the qualifier the property expects.
unsafe fn property<T>(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
    qualifier: Option<&[u8]>,
    out: &mut T,
) -> i32 {
    let address = address(selector);
    let mut size = size_of::<T>() as u32;
    let (qualifier_size, qualifier) = qualifier.map_or((0, std::ptr::null()), |bytes| {
        (bytes.len() as u32, bytes.as_ptr() as *const c_void)
    });
    unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address),
            qualifier_size,
            qualifier,
            NonNull::from(&mut size),
            NonNull::from(out).cast(),
        )
    }
}

/// This process's audio object, or `kAudioObjectUnknown` before it ever played a sound.
fn own_process() -> AudioObjectID {
    let pid = std::process::id() as i32;
    let mut object: AudioObjectID = kAudioObjectUnknown;
    // SAFETY: the property answers an AudioObjectID for a pid_t qualifier.
    let status = unsafe {
        property(
            kAudioObjectSystemObject as AudioObjectID,
            kAudioHardwarePropertyTranslatePIDToProcessObject,
            Some(&pid.to_ne_bytes()),
            &mut object,
        )
    };
    if status != 0 {
        return kAudioObjectUnknown;
    }
    object
}

/// Average interleaved frames of `channels` down to mono.
pub fn mono(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    samples
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect()
}

impl Tap {
    /// Open and start the tap. Its samples go to `sink` on the tap's own queue.
    pub fn open(sink: Sink) -> Result<Tap, TapError> {
        let mut built = Built::default();
        match built.open(sink) {
            Ok(tap) => Ok(tap),
            Err(error) => {
                built.tear_down();
                Err(error)
            }
        }
    }
}

/// What [`Tap::open`] has made so far, torn down in reverse when a later step fails.
#[derive(Default)]
struct Built {
    tap: Option<AudioObjectID>,
    device: Option<AudioObjectID>,
    proc_id: AudioDeviceIOProcID,
}

impl Built {
    fn open(&mut self, sink: Sink) -> Result<Tap, TapError> {
        let own = own_process();
        let excluded: Vec<Retained<NSNumber>> = (own != kAudioObjectUnknown)
            .then(|| NSNumber::new_u32(own))
            .into_iter()
            .collect();
        let excluded = NSArray::from_retained_slice(&excluded);
        // SAFETY: a new description from an NSArray of NSNumber process objects, as the initializer takes.
        let description = unsafe {
            let description =
                CATapDescription::initMonoGlobalTapButExcludeProcesses(CATapDescription::alloc(), &excluded);
            description.setPrivate(true);
            description.setName(&NSString::from_str("Nexus meeting capture"));
            description
        };
        let mut tap: AudioObjectID = kAudioObjectUnknown;
        // SAFETY: a valid description and a valid out pointer.
        let status = unsafe { AudioHardwareCreateProcessTap(Some(&description), &mut tap) };
        if status != 0 {
            return Err(TapError::Create(status));
        }
        self.tap = Some(tap);

        let mut uid: *const CFString = std::ptr::null();
        // SAFETY: the tap's UID is a CFStringRef the caller releases.
        let status = unsafe { property(tap, kAudioTapPropertyUID, None, &mut uid) };
        let Some(uid) = NonNull::new(uid as *mut CFString).filter(|_| status == 0) else {
            return Err(TapError::Uid(status));
        };
        // SAFETY: the getter's string is ours to release.
        let uid = unsafe { CFRetained::from_raw(uid) }.to_string();

        // SAFETY: the format is an AudioStreamBasicDescription.
        let mut format: AudioStreamBasicDescription = unsafe { std::mem::zeroed() };
        let status = unsafe { property(tap, kAudioTapPropertyFormat, None, &mut format) };
        if status != 0 || format.mSampleRate <= 0. {
            return Err(TapError::Format(status));
        }
        let channels = format.mChannelsPerFrame.max(1) as usize;

        let device = aggregate_device(&uid)?;
        self.device = Some(device);

        let sink = Mutex::new(sink);
        let block: RcBlock<IoBlock> = RcBlock::new(
            move |_now: NonNull<AudioTimeStamp>,
                  input: NonNull<AudioBufferList>,
                  _input_time: NonNull<AudioTimeStamp>,
                  _output: NonNull<AudioBufferList>,
                  _output_time: NonNull<AudioTimeStamp>| {
                // SAFETY: Core Audio hands a valid list of `mNumberBuffers` f32 buffers for the call's length.
                let samples = unsafe { read_buffers(input) };
                if let Ok(mut sink) = sink.lock() {
                    sink(&mono(&samples, channels));
                }
            },
        );
        let queue = DispatchQueue::new("xyz.nexus.meetings.tap", None);
        let mut proc_id: AudioDeviceIOProcID = None;
        // SAFETY: a live device, queue and block, which `Tap` keeps until the proc is destroyed.
        let status = unsafe {
            AudioDeviceCreateIOProcIDWithBlock(
                NonNull::from(&mut proc_id),
                device,
                Some(&queue),
                RcBlock::as_ptr(&block),
            )
        };
        if status != 0 || proc_id.is_none() {
            return Err(TapError::IoProc(status));
        }
        self.proc_id = proc_id;
        // SAFETY: the device and its proc exist.
        let status = unsafe { AudioDeviceStart(device, proc_id) };
        if status != 0 {
            return Err(TapError::Start(status));
        }
        let tap = Tap {
            tap,
            device,
            proc_id,
            _block: block,
            _queue: queue,
            rate: format.mSampleRate,
        };
        *self = Built::default();
        Ok(tap)
    }

    fn tear_down(&mut self) {
        // SAFETY: each id was made by this `Built` and not destroyed yet.
        unsafe {
            if let Some(device) = self.device {
                if self.proc_id.is_some() {
                    AudioDeviceDestroyIOProcID(device, self.proc_id);
                }
                AudioHardwareDestroyAggregateDevice(device);
            }
            if let Some(tap) = self.tap {
                AudioHardwareDestroyProcessTap(tap);
            }
        }
    }
}

/// A private aggregate device that holds only the tap `uid`, and starts it with the device.
fn aggregate_device(uid: &str) -> Result<AudioObjectID, TapError> {
    let key = |name: &std::ffi::CStr| NSString::from_str(&name.to_string_lossy());
    let sub_tap = NSDictionary::<NSString, AnyObject>::from_slices(
        &[&*key(kAudioSubTapUIDKey)],
        &[&*NSString::from_str(uid) as &AnyObject],
    );
    let taps = NSArray::from_retained_slice(&[sub_tap]);
    let device_uid = NSUUID::UUID().UUIDString();
    let keys = [
        key(kAudioAggregateDeviceUIDKey),
        key(kAudioAggregateDeviceNameKey),
        key(kAudioAggregateDeviceIsPrivateKey),
        key(kAudioAggregateDeviceTapAutoStartKey),
        key(kAudioAggregateDeviceTapListKey),
    ];
    let name = NSString::from_str("Nexus meeting capture");
    let yes = NSNumber::new_bool(true);
    let values: [&AnyObject; 5] = [&device_uid, &name, &yes, &yes, &taps];
    let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let description = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &values);
    let mut device: AudioObjectID = kAudioObjectUnknown;
    // SAFETY: NSDictionary is toll-free bridged to CFDictionary, and the out pointer is valid.
    let status = unsafe {
        let description = &*(Retained::as_ptr(&description) as *const CFDictionary);
        AudioHardwareCreateAggregateDevice(description, NonNull::from(&mut device))
    };
    if status != 0 {
        return Err(TapError::Aggregate(status));
    }
    Ok(device)
}

/// Every f32 sample of every buffer in `list`, in order.
///
/// # Safety
///
/// `list` must point to a valid `AudioBufferList` of f32 buffers.
unsafe fn read_buffers(list: NonNull<AudioBufferList>) -> Vec<f32> {
    let list = unsafe { list.as_ref() };
    let buffers = unsafe { std::slice::from_raw_parts(list.mBuffers.as_ptr(), list.mNumberBuffers as usize) };
    let mut samples = Vec::new();
    for buffer in buffers {
        if buffer.mData.is_null() {
            continue;
        }
        let count = buffer.mDataByteSize as usize / size_of::<f32>();
        samples.extend_from_slice(unsafe { std::slice::from_raw_parts(buffer.mData as *const f32, count) });
    }
    samples
}

impl Drop for Tap {
    fn drop(&mut self) {
        // SAFETY: Apple's teardown order on ids this tap made: stop, the proc, the device, the tap.
        unsafe {
            AudioDeviceStop(self.device, self.proc_id);
            AudioDeviceDestroyIOProcID(self.device, self.proc_id);
            AudioHardwareDestroyAggregateDevice(self.device);
            AudioHardwareDestroyProcessTap(self.tap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interleaved_frames_average_to_mono() {
        assert_eq!(mono(&[0.5, -0.5, 1.0, 0.0], 2), [0.0, 0.5]);
        assert_eq!(mono(&[0.25, 0.75], 1), [0.25, 0.75]);
    }

    #[test]
    fn this_process_reads_as_an_audio_object_or_unknown() {
        // A test binary that never played a sound may have no audio object: either answer is fine, none panics.
        own_process();
    }
}
