//! Capability replies of the Traffic operations defined in `traffic.rs`.
use super::*;

impl Capabilities {
    pub fn supported() -> Self {
        Self {
            capability: CAPABILITY.to_owned(),
        }
    }

    pub fn bun_supported() -> Self {
        Self {
            capability: BUN_CAPABILITY.to_owned(),
        }
    }

    pub fn scripts_supported() -> Self {
        Self {
            capability: BUN_SCRIPTS_CAPABILITY.to_owned(),
        }
    }

    pub fn python_supported() -> Self {
        Self {
            capability: PYTHON_TESTS_CAPABILITY.to_owned(),
        }
    }
}
