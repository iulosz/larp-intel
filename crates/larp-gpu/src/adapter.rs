//! Immutable identity of the selected host GPU adapter.
//!
//! Keep vendor policy based on PCI IDs and adapter memory, never the
//! localized/display name returned by DXGI. Capability probes and backend
//! selection are layered on this identity separately.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AdapterVendor {
    Intel,
    Amd,
    Nvidia,
    Other(u32),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AdapterProfile {
    vendor: AdapterVendor,
    vendor_id: u32,
    device_id: u32,
    dedicated_video_memory: u64,
}

impl AdapterProfile {
    pub(crate) const fn from_parts(
        vendor_id: u32,
        device_id: u32,
        dedicated_video_memory: u64,
    ) -> Self {
        let vendor = match vendor_id {
            0x8086 => AdapterVendor::Intel,
            0x1002 => AdapterVendor::Amd,
            0x10de => AdapterVendor::Nvidia,
            0 => AdapterVendor::Unknown,
            other => AdapterVendor::Other(other),
        };
        Self {
            vendor,
            vendor_id,
            device_id,
            dedicated_video_memory,
        }
    }

    #[cfg(test)]
    pub(crate) const fn vendor(self) -> AdapterVendor {
        self.vendor
    }

    pub(crate) const fn vendor_id(self) -> u32 {
        self.vendor_id
    }

    pub(crate) const fn device_id(self) -> u32 {
        self.device_id
    }

    pub(crate) const fn dedicated_video_memory(self) -> u64 {
        self.dedicated_video_memory
    }

    pub(crate) const fn vendor_name(self) -> &'static str {
        match self.vendor {
            AdapterVendor::Intel => "Intel",
            AdapterVendor::Amd => "AMD",
            AdapterVendor::Nvidia => "NVIDIA",
            AdapterVendor::Other(_) => "Other",
            AdapterVendor::Unknown => "Unknown",
        }
    }

    pub(crate) const fn is_intel_discrete(self) -> bool {
        // DXGI can report a small dedicated segment for Intel integrated
        // graphics. One GiB avoids auto-enabling the Arc backend on those.
        matches!(self.vendor, AdapterVendor::Intel)
            && self.dedicated_video_memory >= (1u64 << 30)
    }

    pub(crate) const fn is_amd(self) -> bool {
        matches!(self.vendor, AdapterVendor::Amd)
    }

    pub(crate) const fn is_discrete_nvidia(self) -> bool {
        matches!(self.vendor, AdapterVendor::Nvidia) && self.dedicated_video_memory > 0
    }
}

impl Default for AdapterProfile {
    fn default() -> Self {
        Self::from_parts(0, 0, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::{AdapterProfile, AdapterVendor};

    #[test]
    fn identifies_intel_discrete_adapter_by_pci_vendor_and_memory() {
        let profile = AdapterProfile::from_parts(0x8086, 0xE20B, 12 << 30);

        assert_eq!(profile.vendor(), AdapterVendor::Intel);
        assert_eq!(profile.vendor_name(), "Intel");
        assert_eq!(profile.vendor_id(), 0x8086);
        assert_eq!(profile.device_id(), 0xE20B);
        assert!(profile.is_intel_discrete());
    }

    #[test]
    fn does_not_classify_integrated_sized_intel_adapter_as_discrete() {
        let profile = AdapterProfile::from_parts(0x8086, 0x1234, 128 << 20);

        assert_eq!(profile.vendor(), AdapterVendor::Intel);
        assert!(!profile.is_intel_discrete());
    }

    #[test]
    fn preserves_existing_amd_and_nvidia_vendor_policy() {
        let amd = AdapterProfile::from_parts(0x1002, 0x744C, 16 << 30);
        let nvidia = AdapterProfile::from_parts(0x10DE, 0x2684, 24 << 30);

        assert!(amd.is_amd());
        assert!(!amd.is_discrete_nvidia());
        assert!(!nvidia.is_amd());
        assert!(nvidia.is_discrete_nvidia());
    }

    #[test]
    fn unknown_and_other_vendors_are_not_misclassified() {
        let unknown = AdapterProfile::default();
        let other = AdapterProfile::from_parts(0x1234, 0x5678, 8 << 30);

        assert_eq!(unknown.vendor(), AdapterVendor::Unknown);
        assert_eq!(other.vendor(), AdapterVendor::Other(0x1234));
        assert!(!unknown.is_intel_discrete());
        assert!(!other.is_intel_discrete());
        assert!(!other.is_amd());
        assert!(!other.is_discrete_nvidia());
    }
}
