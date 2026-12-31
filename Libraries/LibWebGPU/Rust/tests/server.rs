/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#![cfg(feature = "server")]

//! These need a graphics driver, which can be one that draws in software.

use std::borrow::Cow;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use libwebgpu_rust::messages::{Adapter, Answer, Bytes, Command, ErrorKind, Message, Object, PassCommand, Pipeline};
use libwebgpu_rust::server::{Presentation, Server};
use libwebgpu_rust::wire;
use wgpu_core::binding_model::{BindGroupDescriptor, BindGroupEntry, BindingResource, BufferBinding};
use wgpu_core::command::{ComputePassDescriptor, RenderPassColorAttachment, RenderPassDescriptor};
use wgpu_core::id::{Id, Marker, RawId};
use wgpu_core::pipeline::{
    ComputePipelineDescriptor, FragmentState, ProgrammableStageDescriptor, RenderPipelineDescriptor, VertexState,
};
use wgpu_core::resource::{BufferDescriptor, TextureDescriptor, TextureViewDescriptor};
use wgpu_types as wgt;

fn id<T: Marker>(number: u32) -> Id<T> {
    // SAFETY: the tests use each number for one object.
    unsafe { Id::from_raw(RawId::zip(number, 1)) }
}

struct Page {
    server: Server,
    answers: Receiver<Answer>,
}

impl Page {
    fn new() -> Self {
        let (sender, answers) = channel();
        let server = Server::start(wgt::Backends::VULKAN | wgt::Backends::GL, move |answer| {
            let _ = sender.send(answer);
        })
        .unwrap();
        Self { server, answers }
    }

    fn send(&self, message: Message) {
        self.server.send(wire::to_bytes(&message));
    }

    fn answer(&self) -> Answer {
        self.answers.recv_timeout(Duration::from_secs(60)).expect("an answer")
    }

    fn adapter(&self) -> Adapter {
        self.send(Message::RequestAdapter {
            request: 1,
            adapter: id(0),
            power_preference: wgt::PowerPreference::None,
            force_fallback: false,
        });
        match self.answer() {
            Answer::Adapter(1, Some(adapter)) => *adapter,
            other => panic!("{other:?}"),
        }
    }

    fn with_device() -> Self {
        let page = Self::new();
        page.adapter();
        page.send(Message::RequestDevice {
            request: 2,
            adapter: id(0),
            device: id(0),
            queue: id(0),
            label: None,
            features: wgt::Features::empty(),
            limits: Box::new(wgt::Limits::default()),
        });
        match page.answer() {
            Answer::Device(2, Ok(limits)) => assert!(limits.max_bind_groups >= 4),
            other => panic!("{other:?}"),
        }
        page
    }

    fn buffer(&self, number: u32, size: u64, usage: wgt::BufferUsages, mapped_at_creation: bool) {
        self.send(Message::CreateBuffer(
            id(0),
            id(number),
            BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation,
            },
        ));
    }

    fn module(&self, number: u32, code: &str) -> Vec<libwebgpu_rust::messages::CompilerMessage> {
        self.send(Message::CreateShaderModule {
            request: 3,
            device: id(0),
            module: id(number),
            label: None,
            code: code.to_string(),
        });
        match self.answer() {
            Answer::CompilerSaid(3, messages) => messages,
            other => panic!("{other:?}"),
        }
    }

    fn compute(&self, number: u32, module: u32) {
        self.send(Message::CreateComputePipeline(
            Some(4),
            id(0),
            id(number),
            ComputePipelineDescriptor {
                label: None,
                layout: None,
                stage: stage(module, None),
                cache: None,
            },
        ));
        match self.answer() {
            Answer::Pipeline(4, Ok(())) => {}
            other => panic!("{other:?}"),
        }
        self.send(Message::GetBindGroupLayout(
            id(0),
            Pipeline::Compute(id(number)),
            0,
            id(number),
        ));
    }

    fn finish_and_submit(&self, number: u32, commands: Vec<Command>) {
        self.send(Message::Finish {
            device: id(0),
            encoder: id(number),
            buffer: id(number),
            label: None,
            commands,
            error: None,
        });
        self.send(Message::Submit(id(0), id(0), vec![id(number)]));
    }

    fn read(&self, number: u32, size: u64) -> Vec<u8> {
        self.send(Message::MapBuffer {
            request: 5,
            device: id(0),
            buffer: id(number),
            write: false,
            offset: 0,
            size,
        });
        match self.answer() {
            Answer::Mapped(5, Ok(Bytes { offset: 0, bytes })) => bytes,
            other => panic!("{other:?}"),
        }
    }

    fn scope(&self) -> Option<(ErrorKind, String)> {
        self.send(Message::PopErrorScope(6, id(0)));
        match self.answer() {
            Answer::ErrorScope(6, caught) => caught.unwrap(),
            other => panic!("{other:?}"),
        }
    }
}

fn stage(module: u32, entry_point: Option<&'static str>) -> ProgrammableStageDescriptor<'static> {
    ProgrammableStageDescriptor {
        module: id(module),
        entry_point: entry_point.map(Cow::Borrowed),
        constants: Default::default(),
        zero_initialize_workgroup_memory: true,
    }
}

fn numbers(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|number| u32::from_le_bytes(number.try_into().unwrap()))
        .collect()
}

const DOUBLE: &str = "@group(0) @binding(0) var<storage, read_write> numbers: array<u32>;
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) at: vec3u) { numbers[at.x] *= 2u; }";

fn dispatch(pipeline: u32, group: u32, count: u32) -> Command {
    Command::ComputePass(
        ComputePassDescriptor {
            label: None,
            timestamp_writes: None,
        },
        vec![
            PassCommand::SetComputePipeline(id(pipeline)),
            PassCommand::SetBindGroup(0, Some(id(group)), vec![]),
            PassCommand::Dispatch([count, 1, 1]),
        ],
    )
}

fn bind(page: &Page, group: u32, layout: u32, buffer: u32) {
    page.send(Message::CreateBindGroup(
        id(0),
        id(group),
        BindGroupDescriptor {
            label: None,
            layout: id(layout),
            entries: vec![BindGroupEntry {
                binding: 0,
                resource: BindingResource::Buffer(BufferBinding {
                    buffer: id(buffer),
                    offset: 0,
                    size: None,
                }),
            }]
            .into(),
        },
    ));
}

#[test]
fn computes() {
    let page = Page::with_device();
    assert_eq!(page.module(0, DOUBLE), []);
    page.compute(0, 0);
    page.buffer(0, 1024, wgt::BufferUsages::STORAGE | wgt::BufferUsages::COPY_SRC, true);
    let written: Vec<u8> = (0..256u32).flat_map(u32::to_le_bytes).collect();
    page.send(Message::UnmapBuffer {
        device: id(0),
        buffer: id(0),
        written: vec![Bytes {
            offset: 0,
            bytes: written,
        }],
    });
    page.buffer(
        1,
        1024,
        wgt::BufferUsages::MAP_READ | wgt::BufferUsages::COPY_DST,
        false,
    );
    bind(&page, 0, 0, 0);
    page.finish_and_submit(
        0,
        vec![
            dispatch(0, 0, 4),
            Command::CopyBufferToBuffer {
                source: id(0),
                source_offset: 0,
                destination: id(1),
                destination_offset: 0,
                size: None,
            },
        ],
    );
    page.send(Message::WhenSubmittedWorkIsDone(7, id(0)));
    assert!(matches!(page.answer(), Answer::WorkIsDone(7)));
    assert_eq!(
        numbers(&page.read(1, 1024)),
        (0..256u32).map(|n| n * 2).collect::<Vec<_>>()
    );
    for object in [
        Object::Buffer(id(0)),
        Object::Buffer(id(1)),
        Object::BindGroup(id(0)),
        Object::CommandBuffer(id(0)),
        Object::BindGroupLayout(id(0)),
        Object::ComputePipeline(id(0)),
        Object::ShaderModule(id(0)),
        Object::Queue(id(0)),
        Object::Device(id(0)),
        Object::Adapter(id(0)),
    ] {
        page.send(Message::Drop(object));
    }
    // The server goes on.
    page.adapter();
}

#[test]
fn draws() {
    let page = Page::with_device();
    let code = "@vertex fn corner(@builtin(vertex_index) at: u32) -> @builtin(position) vec4f {
        return vec4f(f32(at & 1u) * 4. - 1., f32(at >> 1u) * 4. - 1., 0., 1.);
    }
    @fragment fn color(@builtin(position) at: vec4f) -> @location(0) vec4f {
        return select(vec4f(0., 1., 0., 1.), vec4f(1., 0., 0., 1.), at.x < 32.);
    }";
    assert_eq!(page.module(0, code), []);
    page.send(Message::CreateRenderPipeline(
        Some(4),
        id(0),
        id(0),
        Box::new(RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: VertexState {
                stage: stage(0, None),
                buffers: Cow::Borrowed(&[]),
            },
            primitive: wgt::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgt::MultisampleState::default(),
            fragment: Some(FragmentState {
                stage: stage(0, Some("color")),
                targets: vec![Some(wgt::TextureFormat::Rgba8Unorm.into())].into(),
            }),
            multiview_mask: None,
            cache: None,
        }),
    ));
    assert!(matches!(page.answer(), Answer::Pipeline(4, Ok(()))));
    let size = wgt::Extent3d {
        width: 64,
        height: 64,
        depth_or_array_layers: 1,
    };
    page.send(Message::CreateTexture(
        id(0),
        id(0),
        TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgt::TextureDimension::D2,
            format: wgt::TextureFormat::Rgba8Unorm,
            usage: wgt::TextureUsages::RENDER_ATTACHMENT | wgt::TextureUsages::COPY_SRC,
            view_formats: vec![],
        },
    ));
    page.send(Message::CreateTextureView(
        id(0),
        id(0),
        id(0),
        TextureViewDescriptor::default(),
    ));
    page.buffer(
        0,
        256 * 64,
        wgt::BufferUsages::MAP_READ | wgt::BufferUsages::COPY_DST,
        false,
    );
    page.finish_and_submit(
        0,
        vec![
            Command::RenderPass(
                Box::new(RenderPassDescriptor {
                    color_attachments: vec![Some(RenderPassColorAttachment {
                        view: id(0),
                        depth_slice: None,
                        resolve_target: None,
                        load_op: wgt::LoadOp::Clear(wgt::Color::BLUE),
                        store_op: wgt::StoreOp::Store,
                    })]
                    .into(),
                    ..Default::default()
                }),
                vec![
                    PassCommand::SetRenderPipeline(id(0)),
                    PassCommand::SetScissorRect([0, 0, 64, 32]),
                    PassCommand::Draw([3, 1, 0, 0]),
                ],
            ),
            Command::CopyTextureToBuffer(
                wgt::TexelCopyTextureInfo {
                    texture: id(0),
                    mip_level: 0,
                    origin: wgt::Origin3d::ZERO,
                    aspect: wgt::TextureAspect::All,
                },
                wgt::TexelCopyBufferInfo {
                    buffer: id(0),
                    layout: wgt::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(256),
                        rows_per_image: None,
                    },
                },
                size,
            ),
        ],
    );
    let (sender, shown) = channel();
    page.server.present(Presentation {
        device: id(0),
        queue: id(0),
        texture: id(0),
        width: 40,
        height: 33,
        bytes_per_pixel: 4,
        show: Box::new(move |rows| {
            let _ = sender.send(rows.map(|(rows, stride)| (rows.len(), rows[stride * 32..][..4].to_vec())));
        }),
    });
    let shown = shown.recv_timeout(Duration::from_secs(60)).unwrap();
    assert_eq!(shown, Some((256 * 33, vec![0, 0, 255, 255])));
    let pixels = page.read(0, 256 * 64);
    let at = |x: usize, y: usize| &pixels[y * 256 + x * 4..][..4];
    assert_eq!(at(5, 5), [255, 0, 0, 255]);
    assert_eq!(at(40, 31), [0, 255, 0, 255]);
    assert_eq!(at(40, 32), [0, 0, 255, 255]);
}

#[test]
fn tells_what_is_wrong() {
    let page = Page::with_device();
    // The words before the mistake are not ASCII, so bytes and UTF-16 code units differ.
    let said = page.module(0, "/* größer 😀 */ fn f() {\n  /* ü */ let a = missing;\n}");
    let Answer::UncapturedError(_, ErrorKind::Validation, _) = page.answer() else {
        panic!()
    };
    assert_eq!(said.len(), 1);
    assert_eq!(
        (said[0].line, said[0].column, said[0].offset, said[0].length),
        (2, 19, 43, 7),
        "{said:?}"
    );

    page.send(Message::PushErrorScope(id(0), ErrorKind::OutOfMemory));
    page.send(Message::PushErrorScope(id(0), ErrorKind::Validation));
    page.buffer(0, 16, wgt::BufferUsages::MAP_READ | wgt::BufferUsages::STORAGE, false);
    page.buffer(1, 1 << 40, wgt::BufferUsages::STORAGE, false);
    assert_eq!(page.scope().unwrap().0, ErrorKind::Validation);
    assert_eq!(page.scope().unwrap().0, ErrorKind::OutOfMemory);
    page.send(Message::PopErrorScope(6, id(0)));
    assert!(matches!(page.answer(), Answer::ErrorScope(6, Err(_))));

    // What is made of broken things is broken, and the page hears it once it is used.
    page.send(Message::PushErrorScope(id(0), ErrorKind::Validation));
    page.finish_and_submit(0, vec![Command::ClearBuffer(id(0), 0, None)]);
    assert!(page.scope().is_some());

    page.send(Message::MapBuffer {
        request: 5,
        device: id(0),
        buffer: id(0),
        write: false,
        offset: 0,
        size: 16,
    });
    assert!(matches!(page.answer(), Answer::Mapped(5, Err(_))));
    assert!(matches!(page.answer(), Answer::UncapturedError(..)));

    page.send(Message::DestroyDevice(id(0)));
    assert!(matches!(page.answer(), Answer::DeviceLost { destroyed: true, .. }));
    page.buffer(2, 1 << 41, wgt::BufferUsages::STORAGE, false);
    page.send(Message::WhenSubmittedWorkIsDone(7, id(0)));
    assert!(matches!(page.answer(), Answer::WorkIsDone(7)));
}

#[test]
fn a_shader_cannot_read_past_its_buffer() {
    let page = Page::with_device();
    let code = "@group(0) @binding(0) var<storage, read_write> numbers: array<u32>;
    @compute @workgroup_size(1) fn main() { for (var i = 0u; i < 4u; i++) { numbers[i] = numbers[i + 100000000u] | 1u; } }";
    assert_eq!(page.module(0, code), []);
    page.compute(0, 0);
    page.buffer(0, 16, wgt::BufferUsages::STORAGE | wgt::BufferUsages::COPY_SRC, false);
    page.buffer(1, 16, wgt::BufferUsages::MAP_READ | wgt::BufferUsages::COPY_DST, false);
    bind(&page, 0, 0, 0);
    let copy = Command::CopyBufferToBuffer {
        source: id(0),
        source_offset: 0,
        destination: id(1),
        destination_offset: 0,
        size: None,
    };
    page.finish_and_submit(0, vec![dispatch(0, 0, 1), copy]);
    assert_eq!(numbers(&page.read(1, 16)), [1; 4]);
}

#[test]
fn a_shader_without_end_ends_its_server() {
    let page = Page::with_device();
    let code = "@group(0) @binding(0) var<storage, read_write> numbers: array<u32>;
    @compute @workgroup_size(1) fn main() { while (numbers[0] < 4294967295u) { numbers[1] += 1u; } }";
    assert_eq!(page.module(0, code), []);
    page.compute(0, 0);
    page.buffer(0, 16, wgt::BufferUsages::STORAGE, false);
    bind(&page, 0, 0, 0);
    page.finish_and_submit(0, vec![dispatch(0, 0, 1)]);
    // Another page goes on meanwhile.
    let other = Page::with_device();
    assert_eq!(other.module(0, DOUBLE), []);
    match page.answer() {
        Answer::Ended(_) => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn nonsense_ends_the_server_and_nothing_else() {
    for bytes in [vec![200, 0, 0, 0], vec![0; 7], vec![255; 64]] {
        let page = Page::new();
        page.server.send(bytes);
        assert!(matches!(page.answer(), Answer::Ended(_)));
    }
    // An object that was never made.
    let page = Page::with_device();
    page.send(Message::DestroyBuffer(id(77)));
    assert!(matches!(page.answer(), Answer::Ended(_)));
    // An index that would take a table of gigabytes.
    let page = Page::with_device();
    page.buffer(wire::MOST_OBJECTS, 16, wgt::BufferUsages::STORAGE, false);
    assert!(matches!(page.answer(), Answer::Ended(_)));
}

#[test]
fn messages_come_back_as_they_went() {
    let sent = Message::Finish {
        device: id(3),
        encoder: id(4),
        buffer: id(5),
        label: Some("a — b".into()),
        commands: vec![
            Command::ClearBuffer(id(9), 4, None),
            Command::ComputePass(
                ComputePassDescriptor {
                    label: None,
                    timestamp_writes: None,
                },
                vec![PassCommand::PopDebugGroup],
            ),
        ],
        error: Some(String::new()),
    };
    let bytes = wire::to_bytes(&sent);
    let twice = [bytes.clone(), bytes].concat();
    let read = wire::from_bytes::<Message>(&twice).unwrap();
    assert_eq!(read.len(), 2);
    assert_eq!(format!("{:?}", read[1]), format!("{sent:?}"));
    assert!(wire::from_bytes::<Message>(&twice[..twice.len() - 1]).is_err());
}
