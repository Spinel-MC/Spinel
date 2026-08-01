use crate::events::network::packet_error::{PacketErrorEvent, PacketErrorStage};
use crate::network::client::instance::Client;
use crate::network::protocol_threads::{ProtocolThreadPool, ProtocolWork};
use crate::server::MinecraftServer;
use spinel_core::network::serverbound::play::keep_alive::KeepAlivePacket;
use spinel_network::DataType;
use spinel_network::VarIntWrapper;
use spinel_network::packet_names::PacketNameRegistry;
use spinel_network::{ConnectionState, Recipient};
use std::io::{Error, ErrorKind};
use std::net::{Shutdown, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio::task;

const LISTENER_STOP_POLL_INTERVAL: Duration = Duration::from_millis(50);

pub async fn start_tcp_listener(
    server_arc: Arc<Mutex<MinecraftServer>>,
    address: &str,
    port: u16,
) -> Result<(), Error> {
    ServerSocketRuntime::start_listener(server_arc, address, port).await
}

struct ServerSocketRuntime;

impl ServerSocketRuntime {
    async fn start_listener(
        server_arc: Arc<Mutex<MinecraftServer>>,
        address: &str,
        port: u16,
    ) -> Result<(), Error> {
        let listener = TcpListener::bind(format!("{}:{}", address, port)).await?;
        Self::dispatch_server_started(&server_arc, address, port);
        let protocol_threads = Arc::new(ProtocolThreadPool::new(
            Self::network_thread_count(&server_arc),
            Handle::current(),
        ));

        while Self::server_is_running(&server_arc) {
            let accept_result =
                tokio::time::timeout(LISTENER_STOP_POLL_INTERVAL, listener.accept()).await;
            let Ok(accept_result) = accept_result else {
                continue;
            };
            let (stream, addr) = accept_result?;
            if !Self::server_is_running(&server_arc) {
                break;
            }
            tokio::spawn(Self::handle_client_connection(
                server_arc.clone(),
                protocol_threads.clone(),
                stream,
                addr,
            ));
        }

        Ok(())
    }

    fn dispatch_server_started(server_arc: &Arc<Mutex<MinecraftServer>>, address: &str, port: u16) {
        let Ok(mut server) = server_arc.lock() else {
            return;
        };
        server.on_started(address, port);
    }

    fn server_is_running(server_arc: &Arc<Mutex<MinecraftServer>>) -> bool {
        server_arc
            .lock()
            .map(|server| server.is_ticking.load(Ordering::SeqCst))
            .unwrap_or(false)
    }

    async fn handle_client_connection(
        server_arc: Arc<Mutex<MinecraftServer>>,
        protocol_threads: Arc<ProtocolThreadPool>,
        stream: TcpStream,
        addr: SocketAddr,
    ) {
        let Some((client, read_stream)) = Self::initialize_client(stream, addr) else {
            return;
        };

        if Self::connection_cancelled(&server_arc, client.clone()) {
            return;
        }

        let Some(connection_status) = client.lock().ok().map(|client| client.connection_status())
        else {
            return;
        };
        task::spawn_blocking(move || {
            Self::run_client_loop(
                server_arc,
                protocol_threads,
                client,
                read_stream,
                connection_status,
                addr,
            )
        });
    }

    fn connection_cancelled(
        server_arc: &Arc<Mutex<MinecraftServer>>,
        client: Arc<Mutex<Client>>,
    ) -> bool {
        let Ok(mut server) = server_arc.lock() else {
            return true;
        };
        if server.on_connection(client) {
            return true;
        }

        false
    }

    fn dispatch_packet_error_event(
        server: &mut MinecraftServer,
        client: &mut Client,
        stage: PacketErrorStage,
        packet_id: Option<i32>,
        message: String,
    ) {
        let packet_name =
            packet_id.map(|id| PacketNameRegistry::get_serverbound_packet_name(client.state, id));
        let mut packet_error_event = PacketErrorEvent::new(
            Recipient::Server,
            stage,
            client.state,
            packet_id,
            packet_name,
            message,
        );
        packet_error_event.dispatch(server, client);
    }

    fn initialize_client(
        stream: TcpStream,
        addr: SocketAddr,
    ) -> Option<(Arc<Mutex<Client>>, std::net::TcpStream)> {
        let _ = stream.set_nodelay(true);
        let std_stream = Self::into_blocking_std_stream(stream)?;
        let read_stream = std_stream.try_clone().ok()?;
        let client = Arc::new(Mutex::new(Client::new(std_stream, addr)));
        Some((client, read_stream))
    }

    fn into_blocking_std_stream(stream: TcpStream) -> Option<std::net::TcpStream> {
        let std_stream = stream.into_std().ok()?;
        if std_stream.set_nonblocking(false).is_err() {
            return None;
        }

        Some(std_stream)
    }

    fn read_packet_id(
        client: &Arc<Mutex<Client>>,
        server_arc: &Arc<Mutex<MinecraftServer>>,
        packet_bytes: &[u8],
    ) -> Option<(i32, usize)> {
        let mut cursor = std::io::Cursor::new(packet_bytes);
        match VarIntWrapper::decode(&mut cursor) {
            Ok(packet_id) => Some((packet_id.0, cursor.position() as usize)),
            Err(error) => {
                let Ok(mut server) = server_arc.lock() else {
                    return None;
                };
                let Ok(mut client) = client.lock() else {
                    return None;
                };
                Self::dispatch_packet_error_event(
                    &mut server,
                    &mut client,
                    PacketErrorStage::PacketIdDecode,
                    None,
                    error.to_string(),
                );
                None
            }
        }
    }

    fn run_client_loop(
        server_arc: Arc<Mutex<MinecraftServer>>,
        protocol_threads: Arc<ProtocolThreadPool>,
        client: Arc<Mutex<Client>>,
        mut read_stream: std::net::TcpStream,
        connection_status: Arc<AtomicBool>,
        _addr: SocketAddr,
    ) {
        let mut decoder = spinel_network::decoder::PacketDecoder::new();

        loop {
            if Self::client_is_offline(&client) {
                break;
            }
            let Ok(packet_bytes) =
                Self::read_frame(&server_arc, &client, &mut decoder, &mut read_stream)
            else {
                break;
            };
            let Some((packet_id, payload_pos)) =
                Self::read_packet_id(&client, &server_arc, &packet_bytes)
            else {
                break;
            };
            let payload = packet_bytes[payload_pos..].to_vec();
            Self::dispatch_packet(
                &server_arc,
                &protocol_threads,
                &client,
                &mut decoder,
                packet_id,
                payload,
            );
        }

        connection_status.store(false, Ordering::SeqCst);
        let _ = read_stream.shutdown(Shutdown::Both);
    }

    fn network_thread_count(server_arc: &Arc<Mutex<MinecraftServer>>) -> usize {
        server_arc
            .lock()
            .map(|server| server.get_network_thread_count())
            .unwrap_or(1)
    }

    fn read_frame(
        server_arc: &Arc<Mutex<MinecraftServer>>,
        client: &Arc<Mutex<Client>>,
        decoder: &mut spinel_network::decoder::PacketDecoder,
        read_stream: &mut std::net::TcpStream,
    ) -> Result<Vec<u8>, ()> {
        match decoder.read_frame(read_stream) {
            Ok(packet_bytes) => Ok(packet_bytes),
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => Err(()),
            Err(error) => {
                let Ok(mut server) = server_arc.lock() else {
                    return Err(());
                };
                let Ok(mut client) = client.lock() else {
                    return Err(());
                };
                if !client.is_online() {
                    return Err(());
                }
                Self::dispatch_packet_error_event(
                    &mut server,
                    &mut client,
                    PacketErrorStage::FrameRead,
                    None,
                    error.to_string(),
                );
                Err(())
            }
        }
    }

    fn dispatch_packet(
        server_arc: &Arc<Mutex<MinecraftServer>>,
        protocol_threads: &Arc<ProtocolThreadPool>,
        client: &Arc<Mutex<Client>>,
        decoder: &mut spinel_network::decoder::PacketDecoder,
        packet_id: i32,
        payload: Vec<u8>,
    ) {
        if Self::handle_keep_alive_without_server(client, packet_id, &payload) {
            return;
        }
        let (completion, completion_receiver) = mpsc::channel();
        protocol_threads.dispatch(ProtocolWork {
            server_arc: server_arc.clone(),
            client: client.clone(),
            packet_id,
            payload,
            completion,
        });
        let _ = completion_receiver.recv();
        Self::sync_decoder_state(decoder, client);
    }

    fn handle_keep_alive_without_server(
        client: &Arc<Mutex<Client>>,
        packet_id: i32,
        payload: &[u8],
    ) -> bool {
        let Ok(mut client) = client.lock() else {
            return false;
        };
        if client.state != ConnectionState::Play || packet_id != KeepAlivePacket::get_id() {
            return false;
        }
        client.handle_keep_alive_payload(payload).unwrap_or(false)
    }

    fn sync_decoder_state(
        decoder: &mut spinel_network::decoder::PacketDecoder,
        client: &Arc<Mutex<Client>>,
    ) {
        let Ok(mut client) = client.lock() else {
            return;
        };
        if let Some(key) = client.pending_encryption.take() {
            decoder.enable_encryption(&key);
        }

        if let Some(threshold) = client.pending_compression.take() {
            decoder.set_compression(threshold);
        }
    }

    fn client_is_offline(client: &Arc<Mutex<Client>>) -> bool {
        client
            .lock()
            .map(|client| !client.is_online())
            .unwrap_or(true)
    }
}
