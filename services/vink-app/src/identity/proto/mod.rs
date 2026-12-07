//! Consumer-side Protobuf wire bindings for the private Identity RPC contract
//! (`cargo xtask proto generate`).

#[allow(clippy::all, dead_code)]
pub mod vink {
    pub mod identity {
        pub mod rpc {
            pub mod v1 {
                include!("generated/vink.identity.rpc.v1.rs");
            }
        }
    }
}

#[allow(dead_code)]
pub mod operations {
    include!("generated/operations.rs");
}

pub use vink::identity::rpc::v1 as rpc_pb;
