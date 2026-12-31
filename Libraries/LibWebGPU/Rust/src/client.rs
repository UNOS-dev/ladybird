/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! The side of a page's process: one connection for all its pages, to the process that owns their graphics devices.
//! What a page asks for is gathered and sent once for each turn of the event loop, or when the page waits for it.

use core::cell::{Cell, RefCell};
use core::fmt;
use core::mem::ManuallyDrop;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use libcore_rust::anonymous_buffer::AnonymousBuffer;
use libcore_rust::core_event_loop::CoreEventLoop;
use libcore_rust::event_loop_handle::{EventLoopHandle, LoopBoundWeak};
use libipc_rust::transport::Transport;
use libipc_rust::wire::Misbehavior;
use libipc_rust::{Connection, DispatcherSlot};
use wgpu_core::id::{
    AdapterId, BindGroupId, BindGroupLayoutId, BufferId, CommandBufferId, CommandEncoderId, ComputePipelineId,
    DeviceId, PipelineLayoutId, QuerySetId, QueueId, RawId, RenderBundleId, RenderPipelineId, SamplerId,
    ShaderModuleId, TextureId, TextureViewId,
};

use crate::ipc_types::{web_gpuclient, web_gpuserver};
use crate::messages::{Answer, CanvasFormat, ErrorKind, Message, Object, Request};
use crate::wire;

/// What is gathered before it is sent although the page's turn goes on.
const MOST_GATHERED: usize = 4 << 20;

type ServerConnection = Connection<web_gpuclient::Endpoint, web_gpuserver::Endpoint>;
type ServerDispatcherSlot = DispatcherSlot<web_gpuclient::Endpoint, web_gpuserver::Endpoint>;

thread_local! {
    static CLIENT: ManuallyDrop<RefCell<Option<Rc<Client>>>> = const { ManuallyDrop::new(RefCell::new(None)) };
}

/// Where the picture of a canvas goes, and how it is in the texture.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub format: CanvasFormat,
    /// Whether the alpha of the texture means nothing.
    pub opaque: bool,
    pub pixels: AnonymousBuffer,
}

/// What happens to a device without the page asking.
#[derive(Clone, Debug)]
pub enum News {
    Error(ErrorKind, String),
    Lost { destroyed: bool, message: String },
}

/// The ids of one kind of object. An index is used again with the next epoch, so that no id comes twice.
#[derive(Default)]
struct Ids {
    epochs: Vec<u32>,
    free: Vec<u32>,
}

impl Ids {
    fn next(&mut self) -> RawId {
        let index = self.free.pop().unwrap_or_else(|| {
            self.epochs.push(0);
            self.epochs.len() as u32 - 1
        });
        let epoch = &mut self.epochs[index as usize];
        *epoch += 1;
        RawId::zip(index, *epoch)
    }

    fn give_back(&mut self, id: RawId) {
        let (index, epoch) = id.unzip();
        // An index whose epochs have run out is not used any more.
        if epoch < u32::MAX {
            self.free.push(index);
        }
    }
}

/// An id that a page's object has for as long as the page can use it.
pub trait Name: Copy + fmt::Debug + 'static {
    const KIND: usize;

    fn from_raw(id: RawId) -> Self;
    fn into_raw(self) -> RawId;
    /// How a message says that the page is done with it, or none for what the server doesn't keep.
    fn object(self) -> Option<Object>;
}

macro_rules! names {
    ($($kind:literal $id:ident $object:expr;)*) => {
        $(
            impl Name for $id {
                const KIND: usize = $kind;

                fn from_raw(id: RawId) -> Self {
                    // SAFETY: Only the counters of this file make ids of the page's side, and never the same one twice.
                    unsafe { Self::from_raw(id) }
                }

                fn into_raw(self) -> RawId {
                    self.into_raw()
                }

                fn object(self) -> Option<Object> {
                    let object: fn(Self) -> Option<Object> = $object;
                    object(self)
                }
            }
        )*
        const KINDS: usize = [$($kind),*].len();
    };
}

names! {
    0 AdapterId |id| Some(Object::Adapter(id));
    1 DeviceId |id| Some(Object::Device(id));
    2 QueueId |id| Some(Object::Queue(id));
    3 BufferId |id| Some(Object::Buffer(id));
    4 TextureId |id| Some(Object::Texture(id));
    5 TextureViewId |id| Some(Object::TextureView(id));
    6 SamplerId |id| Some(Object::Sampler(id));
    7 BindGroupLayoutId |id| Some(Object::BindGroupLayout(id));
    8 PipelineLayoutId |id| Some(Object::PipelineLayout(id));
    9 BindGroupId |id| Some(Object::BindGroup(id));
    10 ShaderModuleId |id| Some(Object::ShaderModule(id));
    11 ComputePipelineId |id| Some(Object::ComputePipeline(id));
    12 RenderPipelineId |id| Some(Object::RenderPipeline(id));
    13 CommandBufferId |id| Some(Object::CommandBuffer(id));
    14 RenderBundleId |id| Some(Object::RenderBundle(id));
    15 QuerySetId |id| Some(Object::QuerySet(id));
    // An encoder is over on the server once it is finished.
    16 CommandEncoderId |_| None;
}

/// Something that the page has on the server, which is told once the page has let go of it.
pub struct Handle<T: Name> {
    client: Rc<Client>,
    id: T,
    is_on_server: Cell<bool>,
}

impl<T: Name> Handle<T> {
    pub fn id(&self) -> T {
        self.id
    }

    pub fn client(&self) -> &Rc<Client> {
        &self.client
    }

    pub fn is_made(&self) -> bool {
        self.is_on_server.get()
    }

    /// For what the server was asked for and did not make.
    pub fn was_never_made(&self) {
        self.is_on_server.set(false);
    }
}

impl<T: Name> Drop for Handle<T> {
    fn drop(&mut self) {
        if self.is_on_server.get()
            && let Some(object) = self.id.object()
        {
            self.client.send(&Message::Drop(object));
        }
        self.client.ids.borrow_mut()[T::KIND].give_back(self.id.into_raw());
    }
}

/// Gets the answer to a request, or none if none can come any more.
type TakeAnswer = Box<dyn FnOnce(Option<Answer>)>;
type TakeNews = Rc<dyn Fn(News)>;

pub struct Client {
    connection: Arc<ServerConnection>,
    dispatcher: ServerDispatcherSlot,
    event_loop: EventLoopHandle,
    this: Weak<Client>,
    has_ended: Cell<bool>,
    gathered: RefCell<Vec<u8>>,
    will_send: Cell<bool>,
    ids: RefCell<[Ids; KINDS]>,
    next_request: Cell<Request>,
    requests: RefCell<HashMap<Request, TakeAnswer>>,
    pictures: RefCell<HashMap<Request, Box<dyn FnOnce(bool)>>>,
    devices: RefCell<HashMap<DeviceId, TakeNews>>,
}

impl Client {
    /// The client of this thread, or one over the transport if there is none or what it talked to has ended.
    pub fn acquire(connect: impl FnOnce() -> Option<Transport>) -> Option<Rc<Self>> {
        if let Some(client) = CLIENT.with(|client| client.borrow().clone()) {
            return Some(client);
        }
        let client = Self::new(connect()?);
        CLIENT.with(|slot| *slot.borrow_mut() = Some(client.clone()));
        Some(client)
    }

    /// Lets go of the client of this thread, which ends, and of what waits for it. Nothing hears of that.
    pub fn forget_client_of_this_thread() {
        let Some(client) = CLIENT.with(|client| client.borrow_mut().take()) else {
            return;
        };
        client.has_ended.set(true);
        client.gathered.take();
        client.dispatcher.close();
        let requests = client.requests.take();
        let pictures = client.pictures.take();
        let devices = client.devices.take();
        drop((requests, pictures, devices));
    }

    fn new(transport: Transport) -> Rc<Self> {
        let event_loop = CoreEventLoop::current();
        Rc::new_cyclic(|this: &Weak<Self>| {
            let arrived = LoopBoundWeak::new(event_loop.clone(), this.clone());
            let (connection, dispatcher) =
                ServerDispatcherSlot::connect(transport, move || arrived.post(|client| client.dispatch()));
            Self {
                connection,
                dispatcher,
                event_loop,
                this: this.clone(),
                has_ended: Cell::new(false),
                gathered: RefCell::default(),
                will_send: Cell::new(false),
                ids: RefCell::default(),
                next_request: Cell::new(1),
                requests: RefCell::default(),
                pictures: RefCell::default(),
                devices: RefCell::default(),
            }
        })
    }

    fn dispatch(self: Rc<Self>) {
        let mut handler = FromServer { client: self.clone() };
        self.dispatcher.dispatch_arrived(&mut handler);
    }

    pub fn has_ended(&self) -> bool {
        self.has_ended.get()
    }

    pub fn name<T: Name>(self: &Rc<Self>) -> Handle<T> {
        Handle {
            client: self.clone(),
            id: T::from_raw(self.ids.borrow_mut()[T::KIND].next()),
            is_on_server: Cell::new(true),
        }
    }

    pub fn send(&self, message: &Message) {
        if self.has_ended.get() {
            return;
        }
        let gathered = {
            let mut gathered = self.gathered.borrow_mut();
            gathered.extend_from_slice(&wire::to_bytes(message));
            gathered.len()
        };
        if gathered > MOST_GATHERED {
            self.flush();
        } else if !self.will_send.replace(true) {
            let this = self.this.clone();
            self.event_loop.deferred_invoke_local(move || {
                if let Some(client) = this.upgrade() {
                    client.will_send.set(false);
                    client.flush();
                }
            });
        }
    }

    /// Sends what was gathered.
    pub fn flush(&self) {
        let messages = self.gathered.take();
        if !messages.is_empty() {
            // Once the process at the other end is gone, the connection says so by itself.
            let _ = self.connection.post(web_gpuserver::messages::Messages { messages });
        }
    }

    fn number_of_request(&self) -> Request {
        self.next_request.replace(self.next_request.get() + 1)
    }

    /// For a request that nobody can answer.
    pub fn answer_with_none(&self, answer: impl FnOnce(Option<Answer>) + 'static) {
        self.event_loop.deferred_invoke_local(move || answer(None));
    }

    /// The answer comes in a later turn of the event loop, whatever happens.
    pub fn request(&self, message: impl FnOnce(Request) -> Message, answer: impl FnOnce(Option<Answer>) + 'static) {
        if self.has_ended.get() {
            self.answer_with_none(answer);
            return;
        }
        let request = self.number_of_request();
        self.requests.borrow_mut().insert(request, Box::new(answer));
        self.send(&message(request));
        self.flush();
    }

    /// Has the picture in the texture copied to the memory, as blue, green, red and alpha, and says whether it was.
    /// Returns the request, for wait_for_picture().
    pub fn present(
        &self,
        device: DeviceId,
        queue: QueueId,
        texture: TextureId,
        picture: Picture,
        done: impl FnOnce(bool) + 'static,
    ) -> Option<Request> {
        if self.has_ended.get() {
            return None;
        }
        self.flush();
        let request = self.number_of_request();
        self.pictures.borrow_mut().insert(request, Box::new(done));
        let raw = |id: RawId| {
            let (index, epoch) = id.unzip();
            u64::from(index) | u64::from(epoch) << 32
        };
        let _ = self.connection.post(web_gpuserver::messages::Present {
            request,
            device: raw(device.into_raw()),
            queue: raw(queue.into_raw()),
            texture: raw(texture.into_raw()),
            width: picture.width,
            height: picture.height,
            format: picture.format as u8,
            opaque: picture.opaque,
            pixels: picture.pixels,
        });
        Some(request)
    }

    /// Blocks until the picture is there or can't come, and the pictures before it.
    pub fn wait_for_picture(&self, request: Request) {
        while self.pictures.borrow().contains_key(&request) {
            // NB: The dispatcher hears of a connection that is over, which ends what waits for a picture.
            let Ok(message) = self
                .connection
                .wait_for_message::<web_gpuclient::messages::Presented>(None)
            else {
                return;
            };
            self.presented(&message);
        }
    }

    fn presented(&self, message: &web_gpuclient::messages::Presented) {
        let done = self.pictures.borrow_mut().remove(&message.request);
        if let Some(done) = done {
            done(message.success);
        }
    }

    pub fn watch(&self, device: DeviceId, news: impl Fn(News) + 'static) {
        self.devices.borrow_mut().insert(device, Rc::new(news));
    }

    pub fn stop_watching(&self, device: DeviceId) {
        // What the closure holds must not go while the list is borrowed.
        let news = self.devices.borrow_mut().remove(&device);
        drop(news);
    }

    fn tell(&self, device: DeviceId, news: News) {
        let take_news = self.devices.borrow().get(&device).cloned();
        if let Some(take_news) = take_news {
            take_news(news);
        }
    }

    fn take(&self, answer: Answer) {
        let request = match answer {
            Answer::UncapturedError(device, kind, message) => return self.tell(device, News::Error(kind, message)),
            Answer::DeviceLost {
                device,
                destroyed,
                message,
            } => return self.tell(device, News::Lost { destroyed, message }),
            Answer::Ended(message) => return self.end(&message),
            Answer::Adapter(request, _)
            | Answer::Device(request, _)
            | Answer::ErrorScope(request, _)
            | Answer::Mapped(request, _)
            | Answer::CompilerSaid(request, _)
            | Answer::Pipeline(request, _)
            | Answer::WorkIsDone(request) => request,
        };
        let take_answer = self.requests.borrow_mut().remove(&request);
        if let Some(take_answer) = take_answer {
            take_answer(Some(answer));
        }
    }

    /// All that the page had is gone, and what it asks for next is asked of a new process.
    fn end(&self, message: &str) {
        if self.has_ended.replace(true) {
            return;
        }
        let forgotten = CLIENT.with(|client| {
            let mut client = client.borrow_mut();
            if client
                .as_ref()
                .is_some_and(|client| core::ptr::eq(&raw const **client, self))
            {
                client.take()
            } else {
                None
            }
        });
        self.gathered.take();
        self.dispatcher.close();
        let devices: Vec<_> = self.devices.borrow().values().cloned().collect();
        for take_news in devices {
            take_news(News::Lost {
                destroyed: false,
                message: message.to_string(),
            });
        }
        let requests = self.requests.take();
        for take_answer in requests.into_values() {
            take_answer(None);
        }
        let pictures = self.pictures.take();
        for done in pictures.into_values() {
            done(false);
        }
        drop(forgotten);
    }
}

struct FromServer {
    client: Rc<Client>,
}

impl web_gpuclient::Handler for FromServer {
    fn answers(&mut self, message: web_gpuclient::messages::Answers) -> Result<(), Misbehavior> {
        let Ok(answers) = wire::from_bytes::<Answer>(&message.answers) else {
            self.client.end("The graphics process can't be understood");
            return Ok(());
        };
        for answer in answers {
            self.client.take(answer);
        }
        Ok(())
    }

    fn presented(&mut self, message: web_gpuclient::messages::Presented) -> Result<(), Misbehavior> {
        self.client.presented(&message);
        Ok(())
    }

    fn peer_disconnected(&mut self) {
        self.client.end("The graphics process has ended");
    }
}
