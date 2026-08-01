use crate::network::client::instance::Client;
use crate::server::MinecraftServer;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use tokio::runtime::Handle;

pub(crate) const DEFAULT_NETWORK_THREAD_COUNT: usize = 4;

pub(crate) struct ProtocolThreadPool {
    workers: Vec<Sender<ProtocolWork>>,
    next_worker_index: Mutex<usize>,
}

pub(crate) struct ProtocolWork {
    pub(crate) server_arc: Arc<Mutex<MinecraftServer>>,
    pub(crate) client: Arc<Mutex<Client>>,
    pub(crate) packet_id: i32,
    pub(crate) payload: Vec<u8>,
    pub(crate) completion: Sender<()>,
}

impl ProtocolThreadPool {
    pub(crate) fn new(thread_count: usize, runtime_handle: Handle) -> Self {
        let worker_count = thread_count.max(1);
        let workers = (0..worker_count)
            .map(|worker_index| {
                let (sender, receiver) = mpsc::channel();
                ProtocolWorker::spawn(worker_index, receiver, runtime_handle.clone());
                sender
            })
            .collect();

        Self {
            workers,
            next_worker_index: Mutex::new(0),
        }
    }

    pub(crate) fn dispatch(&self, work: ProtocolWork) {
        let worker_index = self.next_worker_index();
        if let Err(error) = self.workers[worker_index].send(work) {
            let _ = error.0.completion.send(());
        }
    }

    fn next_worker_index(&self) -> usize {
        let Ok(mut next_worker_index) = self.next_worker_index.lock() else {
            return 0;
        };
        let worker_index = *next_worker_index;
        *next_worker_index = (*next_worker_index + 1) % self.workers.len();
        worker_index
    }
}

struct ProtocolWorker;

impl ProtocolWorker {
    fn spawn(worker_index: usize, receiver: Receiver<ProtocolWork>, runtime_handle: Handle) {
        let thread_name = format!("spinel-protocol-{worker_index}");
        let _ = thread::Builder::new().name(thread_name).spawn(move || {
            while let Ok(work) = receiver.recv() {
                let _runtime_guard = runtime_handle.enter();
                let Ok(mut server) = work.server_arc.lock() else {
                    let _ = work.completion.send(());
                    continue;
                };
                let Ok(mut client) = work.client.lock() else {
                    let _ = work.completion.send(());
                    continue;
                };
                let packet_has_codec = server.has_codec_for(work.packet_id, client.state);
                if packet_has_codec
                    && MinecraftServer::packet_should_be_queued(&client, work.packet_id)
                {
                    if server.decode_packet(work.packet_id, &mut client, &work.payload) {
                        server.queue_player_packet(work.packet_id, &mut client, work.payload);
                    }
                } else {
                    server.dispatch_packet(work.packet_id, &mut client, work.payload);
                }
                let _ = work.completion.send(());
            }
        });
    }
}
