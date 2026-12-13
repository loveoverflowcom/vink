//! Consumer-side Protobuf wire bindings for the private Notifications Ingest socket
//! (`cargo xtask proto generate`). Strictly scoped to `common` and `ingest`.

#[allow(clippy::all, dead_code)]
pub mod vink {
    pub mod notifications {
        pub mod common {
            pub mod v1 {
                include!("generated/vink.notifications.common.v1.rs");
            }
        }
        pub mod ingest {
            pub mod v1 {
                include!("generated/vink.notifications.ingest.v1.rs");
            }
        }
    }
}

#[allow(dead_code)]
pub mod operations {
    include!("generated/operations.rs");
}

#[allow(unused_imports)]
pub use vink::notifications::common::v1 as common_pb;
pub use vink::notifications::ingest::v1 as ingest_pb;
