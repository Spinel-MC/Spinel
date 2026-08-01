pub mod client;
pub mod configuration;
pub mod connection_manager;
pub mod handshake;
pub mod login;
pub mod play;
pub(crate) mod protocol_threads;
pub mod socket;
pub mod status;

pub use crate::server::{
    GlobalPacketHandler, PacketHandler, PacketHandlerEntry, ServerPacketHandler,
};
pub use client::instance::Client;
pub use spinel_network::types::{
    Array, Position, Slot, VarInt, VarLong, chunk::ChunkData, light::LightData,
};
pub use spinel_network::wrappers::{JsonTextComponent, NbtTextComponent};
pub use spinel_network::{ConnectionState, PacketSender, Recipient};

#[cfg(test)]
mod tests;
