//! Consumer-side Protobuf wire bindings for the private Notifications Inbox socket
//! (`cargo xtask proto generate`). Strictly scoped to `common` and `inbox`.

#[allow(clippy::all, dead_code)]
pub mod vink {
    pub mod notifications {
        pub mod common {
            pub mod v1 {
                include!("generated/vink.notifications.common.v1.rs");
            }
        }
        pub mod inbox {
            pub mod v1 {
                include!("generated/vink.notifications.inbox.v1.rs");
            }
        }
    }
}

#[allow(dead_code)]
pub mod operations {
    include!("generated/operations.rs");
}

pub use vink::notifications::common::v1 as common_pb;
pub use vink::notifications::inbox::v1 as inbox_pb;
