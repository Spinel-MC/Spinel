use super::super::plugin_message::PlayCustomPayloadPacket;
use spinel_network::{ConnectionState, DataType, PacketCodecRegistry, Recipient};
use std::io::{Cursor, Read};

#[test]
fn play_custom_payload_decodes_raw_remaining_payload() {
    let payload = voice_secret_payload();
    let mut reader = Cursor::new(payload);
    let packet = PlayCustomPayloadPacket::decode(&mut reader).unwrap();
    let mut remaining_payload = Vec::new();

    reader.read_to_end(&mut remaining_payload).unwrap();

    assert_eq!(packet.channel, "voicechat:secret");
    assert_eq!(packet.data.0, (0..27).collect::<Vec<u8>>());
    assert!(remaining_payload.is_empty());
}

#[test]
fn play_custom_payload_registered_codec_accepts_raw_remaining_payload() {
    let codec = PacketCodecRegistry::codec(
        Recipient::Client,
        ConnectionState::Play,
        PlayCustomPayloadPacket::get_id(),
    )
    .unwrap();

    (codec.decode)(&voice_secret_payload()).unwrap();
}

fn voice_secret_payload() -> Vec<u8> {
    let mut payload = Vec::new();
    "voicechat:secret".to_owned().encode(&mut payload).unwrap();
    payload.extend(0..27);
    payload
}
