//! What the system calls when something changed.
//! <https://learn.microsoft.com/windows/win32/api/mmdeviceapi/nn-mmdeviceapi-immnotificationclient>

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    DEVICE_STATE, EDataFlow, ERole, IMMNotificationClient, IMMNotificationClient_Impl,
    PKEY_AudioEndpoint_FormFactor, eMultimedia, eRender,
};
use windows::core::{PCWSTR, Result, implement};

use super::{Hear, Heard};

#[implement(IMMNotificationClient)]
pub(super) struct Client(pub(super) Hear);

impl IMMNotificationClient_Impl for Client_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        (self.0)(Heard::Other);
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        (self.0)(Heard::Other);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        (self.0)(Heard::Other);
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            (self.0)(Heard::Choice);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        // It has many more, and some change whenever something plays.
        if [PKEY_AudioEndpoint_FormFactor, PKEY_Device_FriendlyName].contains(key) {
            (self.0)(Heard::Other);
        }
        Ok(())
    }
}
