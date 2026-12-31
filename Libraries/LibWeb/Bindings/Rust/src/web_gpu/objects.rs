/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! What the objects of a page have in common: each has a name on the server, belongs to a device, and has a label.

use core::cell::{Cell, RefCell};
use std::rc::Rc;

use ak::Utf16String;
use libjs_rust::api::{Gc, Realm, Vm};
use libwebgpu_rust::client::{Client, Handle, Name};
use libwebgpu_rust::messages::{Answer, ErrorKind, Label, Message, Request};
use libwebgpu_rust::wgpu_core::id::{DeviceId, QueueId};
use libwebgpu_rust::wgpu_types as wgt;

use super::gpu_types::{GPUFeatureName, GPUTextureFormat};
use crate::bindings::conversions::UsvString;
use crate::bindings::interface::with_temporary_execution_context_and_callbacks;
use crate::bindings::world::{PromiseRoot, StoredPromise};
use crate::bindings::{Exception, WebIdlResult};

pub(super) fn type_error(message: &str) -> Exception {
    Exception::TypeError(Utf16String::from_utf8(message))
}

pub(super) fn range_error(message: &str) -> Exception {
    Exception::RangeError(Utf16String::from_utf8(message))
}

pub(super) fn dom_exception(name: &'static str, message: &str) -> Exception {
    Exception::Dom(name, Utf16String::from_utf8(message))
}

pub(super) fn text_of(string: &UsvString) -> String {
    String::from_utf16_lossy(&Utf16String::from(string.clone()).to_utf16())
}

pub(super) fn label_of(label: &UsvString) -> Label {
    (label.length_in_code_units() > 0).then(|| text_of(label).into())
}

/// The feature of wgpu that a page asks for by the name, if wgpu has it.
pub(super) fn feature_flag(name: GPUFeatureName) -> Option<wgt::Features> {
    Some(match name {
        // NB: Everything here is of the core.
        GPUFeatureName::CoreFeaturesAndLimits => wgt::Features::empty(),
        GPUFeatureName::DepthClipControl => wgt::Features::DEPTH_CLIP_CONTROL,
        GPUFeatureName::Depth32floatStencil8 => wgt::Features::DEPTH32FLOAT_STENCIL8,
        GPUFeatureName::TextureCompressionBc => wgt::Features::TEXTURE_COMPRESSION_BC,
        GPUFeatureName::TextureCompressionBcSliced3d => wgt::Features::TEXTURE_COMPRESSION_BC_SLICED_3D,
        GPUFeatureName::TextureCompressionEtc2 => wgt::Features::TEXTURE_COMPRESSION_ETC2,
        GPUFeatureName::TextureCompressionAstc => wgt::Features::TEXTURE_COMPRESSION_ASTC,
        GPUFeatureName::TextureCompressionAstcSliced3d => wgt::Features::TEXTURE_COMPRESSION_ASTC_SLICED_3D,
        GPUFeatureName::TimestampQuery => wgt::Features::TIMESTAMP_QUERY,
        GPUFeatureName::IndirectFirstInstance => wgt::Features::INDIRECT_FIRST_INSTANCE,
        GPUFeatureName::ShaderF16 => wgt::Features::SHADER_F16,
        GPUFeatureName::Rg11b10ufloatRenderable => wgt::Features::RG11B10UFLOAT_RENDERABLE,
        GPUFeatureName::Bgra8unormStorage => wgt::Features::BGRA8UNORM_STORAGE,
        GPUFeatureName::Float32Filterable => wgt::Features::FLOAT32_FILTERABLE,
        GPUFeatureName::Float32Blendable => wgt::Features::FLOAT32_BLENDABLE,
        GPUFeatureName::ClipDistances => wgt::Features::CLIP_DISTANCES,
        GPUFeatureName::DualSourceBlending => wgt::Features::DUAL_SOURCE_BLENDING,
        GPUFeatureName::PrimitiveIndex => wgt::Features::PRIMITIVE_INDEX,
        // FIXME: These wait for wgpu to have them as WebGPU does.
        GPUFeatureName::Subgroups
        | GPUFeatureName::TextureFormatsTier1
        | GPUFeatureName::TextureFormatsTier2
        | GPUFeatureName::TextureComponentSwizzle
        | GPUFeatureName::SubgroupSizeControl
        | GPUFeatureName::TextureCompressionUnaligned
        | GPUFeatureName::AtomicVec2uMinMax => return None,
    })
}

/// A device and its queue, which every object that was made with the device keeps.
pub(super) struct Device {
    handle: Handle<DeviceId>,
    queue: Handle<QueueId>,
    features: wgt::Features,
    limits: wgt::Limits,
    is_lost: Cell<bool>,
}

impl Device {
    pub(super) fn new(
        handle: Handle<DeviceId>,
        queue: Handle<QueueId>,
        features: wgt::Features,
        limits: wgt::Limits,
    ) -> Rc<Self> {
        Rc::new(Self {
            handle,
            queue,
            features,
            limits,
            is_lost: Cell::new(false),
        })
    }

    pub(super) fn id(&self) -> DeviceId {
        self.handle.id()
    }

    pub(super) fn queue(&self) -> QueueId {
        self.queue.id()
    }

    pub(super) fn client(&self) -> &Rc<Client> {
        self.handle.client()
    }

    pub(super) fn limits(&self) -> &wgt::Limits {
        &self.limits
    }

    pub(super) fn is_lost(&self) -> bool {
        self.is_lost.get()
    }

    /// Whether this is the first time that the device is said to be lost.
    pub(super) fn lose(&self) -> bool {
        !self.is_lost.replace(true)
    }

    /// NB: A device that the server could not make is lost from the start, and nothing can be asked of it.
    pub(super) fn send(&self, message: &Message) {
        if self.handle.is_made() {
            self.client().send(message);
        }
    }

    /// Asks the server, whose answer is none if there is nobody to answer.
    pub(super) fn request(
        &self,
        message: impl FnOnce(Request) -> Message,
        answer: impl FnOnce(Option<Answer>) + 'static,
    ) {
        if self.handle.is_made() {
            self.client().request(message, answer);
        } else {
            self.client().answer_with_none(answer);
        }
    }

    /// Asks the server, and settles the promise with what the steps make of the answer, which is none if there is
    /// nobody to answer.
    pub(super) fn request_for_promise(
        &self,
        promise: StoredPromise,
        message: impl FnOnce(Request) -> Message,
        steps: impl FnOnce(&Vm, Gc<Realm>, StoredPromise, Option<Answer>) + 'static,
    ) {
        self.request(message, settling(promise, steps));
    }

    pub(super) fn validation_error(&self, message: &str) {
        self.send(&Message::Error(self.id(), ErrorKind::Validation, message.to_string()));
    }

    /// https://gpuweb.github.io/gpuweb/#abstract-opdef-validate-texture-format-required-features
    pub(super) fn format(&self, format: GPUTextureFormat) -> WebIdlResult<wgt::TextureFormat> {
        let format = wgt::TextureFormat::from(format);
        if !self.features.contains(format.required_features()) {
            return Err(type_error(
                "The device does not have the feature that the texture format needs",
            ));
        }
        Ok(format)
    }

    pub(super) fn formats(&self, formats: Vec<GPUTextureFormat>) -> WebIdlResult<Vec<wgt::TextureFormat>> {
        formats.into_iter().map(|format| self.format(format)).collect()
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.client().stop_watching(self.id());
    }
}

pub(super) struct DeviceObject<T: Name> {
    device: Rc<Device>,
    handle: Rc<Handle<T>>,
    label: RefCell<UsvString>,
}

impl<T: Name> DeviceObject<T> {
    /// An object that the caller tells the server to make next.
    pub(super) fn new(device: &Rc<Device>, label: UsvString) -> Self {
        let handle = device.client().name();
        if !device.handle.is_made() {
            handle.was_never_made();
        }
        Self {
            device: device.clone(),
            handle: Rc::new(handle),
            label: RefCell::new(label),
        }
    }

    pub(super) fn device(&self) -> &Rc<Device> {
        &self.device
    }

    // FIXME: An object of a process that has ended names nothing in the process after it, or something else.
    pub(super) fn id(&self) -> T {
        self.handle.id()
    }

    /// What keeps the object on the server for as long as what names it has not been sent.
    pub(super) fn handle(&self) -> Rc<Handle<T>> {
        self.handle.clone()
    }

    pub(super) fn label(&self) -> UsvString {
        self.label.borrow().clone()
    }

    pub(super) fn set_label(&self, label: UsvString) {
        self.label.replace(label);
    }
}

/// https://gpuweb.github.io/gpuweb/#gpuobjectbase
macro_rules! labelled {
    ($($interface:ident),*) => {
        $(
            impl $interface {
                pub(crate) fn label(
                    &self,
                    _: &crate::bindings::world::BrandedCallContext<'_>,
                ) -> crate::bindings::WebIdlResult<crate::bindings::conversions::UsvString> {
                    Ok(self.object.label())
                }

                pub(crate) fn set_label(
                    &self,
                    _: &crate::bindings::world::BrandedCallContext<'_>,
                    value: crate::bindings::conversions::UsvString,
                ) -> crate::bindings::WebIdlResult<()> {
                    self.object.set_label(value);
                    Ok(())
                }
            }
        )*
    };
}
pub(super) use labelled;

/// Asks the server, and settles the promise with what the steps make of the answer, which is none if the server is gone.
pub(super) fn request_for_promise(
    client: &Client,
    promise: StoredPromise,
    message: impl FnOnce(Request) -> Message,
    steps: impl FnOnce(&Vm, Gc<Realm>, StoredPromise, Option<Answer>) + 'static,
) {
    client.request(message, settling(promise, steps));
}

fn settling(
    promise: StoredPromise,
    steps: impl FnOnce(&Vm, Gc<Realm>, StoredPromise, Option<Answer>) + 'static,
) -> impl FnOnce(Option<Answer>) + 'static {
    let promise = PromiseRoot::new(promise);
    move |answer| {
        let realm = promise.promise().realm();
        with_temporary_execution_context_and_callbacks(realm, || {
            steps(Vm::of_this_thread(), realm, promise.promise(), answer);
        });
    }
}
