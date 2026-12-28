//! Windows calls an output an endpoint.
//! <https://learn.microsoft.com/windows/win32/coreaudio/core-audio-apis-in-windows-vista>

mod news;
mod stream;

use std::io;
use std::marker::PhantomData;
use std::sync::Arc;

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, Headphones, Headset, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    PKEY_AudioEndpoint_FormFactor, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::core::BSTR;

pub use self::news::News;
pub use self::stream::Stream;
use super::Output;

/// This thread may use COM until this is dropped, which comes after everything it got from there.
struct Com {
    /// It is about this thread.
    _here: PhantomData<*const ()>,
}

impl Com {
    fn enter() -> io::Result<Self> {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: each success is paired with the call in `drop`, on this thread, because this type
        // cannot leave it.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self { _here: PhantomData })
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: paired with the call in `enter`.
        unsafe {
            CoUninitialize();
        }
    }
}

/// What knows the outputs.
fn endpoints(_: &Com) -> io::Result<IMMDeviceEnumerator> {
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the class has this interface, and COM is there.
    let endpoints = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
    Ok(endpoints?)
}

/// The one the system chose for music.
/// <https://learn.microsoft.com/windows/win32/coreaudio/device-roles>
fn chosen(endpoints: &IMMDeviceEnumerator) -> windows::core::Result<IMMDevice> {
    #[expect(unsafe_code, reason = "a call of the system without pointers")]
    // SAFETY: it has no conditions.
    unsafe {
        endpoints.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}

/// Its name among all there ever were.
fn id(endpoint: &IMMDevice) -> windows::core::Result<Arc<str>> {
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: the text ends with a zero, is read once and is then given back as it has to be.
    unsafe {
        let text = endpoint.GetId()?;
        let id = text.to_string();
        CoTaskMemFree(Some(text.as_ptr().cast()));
        Ok(id?.into())
    }
}

/// The outputs there are now.
pub fn outputs() -> io::Result<Vec<Output>> {
    let com = Com::enter()?;
    Ok(all(&endpoints(&com)?)?)
}

fn all(endpoints: &IMMDeviceEnumerator) -> windows::core::Result<Vec<Output>> {
    let chosen = chosen(endpoints).and_then(|one| id(&one)).ok();
    #[expect(unsafe_code, reason = "calls of the system without pointers")]
    // SAFETY: they have no conditions. An index too large is refused.
    let found: Vec<IMMDevice> = unsafe {
        let there = endpoints.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let numbers = 0..there.GetCount()?;
        numbers.filter_map(|one| there.Item(one).ok()).collect()
    };
    // One that goes away in this moment is left out.
    let about = |one: &IMMDevice| about(one, chosen.as_deref()).ok();
    Ok(found.iter().filter_map(about).collect())
}

fn about(endpoint: &IMMDevice, chosen: Option<&str>) -> windows::core::Result<Output> {
    let id = id(endpoint)?;
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: both keys outlive the calls, and what comes back owns its memory.
    let (name, shape) = unsafe {
        let says = endpoint.OpenPropertyStore(STGM_READ)?;
        let name = says.GetValue(&PKEY_Device_FriendlyName)?;
        (name, says.GetValue(&PKEY_AudioEndpoint_FormFactor))
    };
    let shape = shape.and_then(|shape| u32::try_from(&shape)).ok();
    // <https://learn.microsoft.com/windows/win32/api/mmdeviceapi/ne-mmdeviceapi-endpointformfactor>
    let is_ears = [Headphones, Headset].map(|ears| Some(ears.0.cast_unsigned()));
    Ok(Output {
        name: BSTR::try_from(&name)?.to_string().into(),
        is_ears: is_ears.contains(&shape),
        is_chosen: chosen == Some(&*id),
        id,
    })
}
