//! Infrastructure adapters: implementations of the [`crate::ports`]
//! traits against real systems (here: `zk-core` device sessions).

pub mod zk_core_gateway;

pub use zk_core_gateway::ZkCoreGateway;
