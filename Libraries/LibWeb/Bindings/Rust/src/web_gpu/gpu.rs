/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPU, https://gpuweb.github.io/gpuweb/#gpu-interface

use core::cell::OnceCell;
use core::ffi::c_void;
use std::rc::Rc;

use libipc_rust::transport_handle_ffi::{FfiTransportHandle, request_transport_from_cpp};
use libjs_rust::api::{Gc, Realm, Trace, Vm};
use libwebgpu_rust::client::Client;
use libwebgpu_rust::messages::{Answer, Message};
use libwebgpu_rust::wgpu_core::id::AdapterId;
use libwebgpu_rust::wgpu_types as wgt;

use super::gpu_adapter::GPUAdapter;
use super::gpu_types::{GPUPowerPreference, GPURequestAdapterOptions, GPUTextureFormat};
use super::objects::request_for_promise;
use super::wgsl_language_features::WGSLLanguageFeatures;
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::{BrandedCallContext, StoredPromise};

unsafe extern "C" {
    fn web_gpu_request_transport(
        receiver: *mut c_void,
        receive: unsafe extern "C" fn(receiver: *mut c_void, handle: FfiTransportHandle),
    );
}

// https://gpuweb.github.io/gpuweb/#gpu-interface
#[derive(Trace)]
pub(crate) struct GPU {
    realm: Gc<Realm>,
    wgsl_language_features: OnceCell<Ref<WGSLLanguageFeatures>>,
}

impl Wrappable for GPU {
    fn relevant_realm(&self) -> Option<Gc<Realm>> {
        Some(self.realm)
    }
}

fn client() -> Option<Rc<Client>> {
    Client::acquire(|| {
        request_transport_from_cpp(|receiver, receive| {
            // SAFETY: LibWeb calls `receive` with the receiver before it returns, if at all.
            unsafe { web_gpu_request_transport(receiver, receive) };
        })
        .and_then(Result::ok)
    })
}

impl GPU {
    pub(crate) fn create(vm: &Vm, realm: Gc<Realm>) -> Ref<Self> {
        allocate(vm, |_| Self {
            realm,
            wgsl_language_features: OnceCell::new(),
        })
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpu-wgsllanguagefeatures
    pub(crate) fn wgsl_language_features(
        &self,
        cx: &BrandedCallContext<'_>,
    ) -> WebIdlResult<Ref<WGSLLanguageFeatures>> {
        Ok(*self
            .wgsl_language_features
            .get_or_init(|| WGSLLanguageFeatures::create(cx.vm())))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpu-requestadapter
    pub(crate) fn request_adapter(
        &self,
        cx: &BrandedCallContext<'_>,
        promise: StoredPromise,
        options: GPURequestAdapterOptions,
    ) -> WebIdlResult<()> {
        // NB: An adapter of the core is one of the level "compatibility" too.
        let feature_level = options.feature_level.to_utf16();
        let is_known_level = ["core", "compatibility"]
            .iter()
            .any(|level| level.encode_utf16().eq(feature_level.iter().copied()));
        let client = (is_known_level && !options.xr_compatible).then(client).flatten();
        let Some(client) = client else {
            promise.resolve(cx.vm(), None::<Ref<GPUAdapter>>);
            return Ok(());
        };
        let power_preference = match options.power_preference {
            None => wgt::PowerPreference::None,
            Some(GPUPowerPreference::LowPower) => wgt::PowerPreference::LowPower,
            Some(GPUPowerPreference::HighPerformance) => wgt::PowerPreference::HighPerformance,
        };
        Self::ask_for_adapter(&client, promise, power_preference, options.force_fallback_adapter, true);
        Ok(())
    }

    fn ask_for_adapter(
        client: &Rc<Client>,
        promise: StoredPromise,
        power_preference: wgt::PowerPreference,
        force_fallback: bool,
        may_ask_again: bool,
    ) {
        let handle = client.name::<AdapterId>();
        let adapter = handle.id();
        request_for_promise(
            client,
            promise,
            |request| Message::RequestAdapter {
                request,
                adapter,
                power_preference,
                force_fallback,
            },
            move |vm, realm, promise, answer| {
                if let Some(Answer::Adapter(_, Some(found))) = answer {
                    promise.resolve(vm, Some(GPUAdapter::create(vm, realm, handle, *found)));
                    return;
                }
                handle.was_never_made();
                // NB: The process may have ended over what a page before this one asked of it, so another one gets to
                //     answer.
                if answer.is_none()
                    && may_ask_again
                    && let Some(client) = self::client()
                {
                    Self::ask_for_adapter(&client, promise, power_preference, force_fallback, false);
                    return;
                }
                promise.resolve(vm, None::<Ref<GPUAdapter>>);
            },
        );
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpu-getpreferredcanvasformat
    pub(crate) fn get_preferred_canvas_format(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<GPUTextureFormat> {
        Ok(GPUTextureFormat::Bgra8unorm)
    }
}
