/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! Sharing from a page, https://w3c.github.io/web-share/

use core::ffi::c_void;
use core::ptr::NonNull;

use ak::Utf16String;
use libjs_rust::api::{EmbedderClass, EmbedderValue, MarkedVec, Trace, Vm};
use liburl_rust::url::{ExcludeFragment, Url};

use crate::bindings::conversions::UsvString;
use crate::bindings::interface::{Ref, with_temporary_execution_context_and_callbacks};
use crate::bindings::world::{BrandedCallContext, StoredPromise};
use crate::bindings::{Exception, WebIdlResult};
use crate::file_api::file::File;
use crate::html::navigator::Navigator;
use crate::permissions_policy::permissions_policy::PolicyControlledFeature;

unsafe extern "C" {
    /// Asks the person who to share with, and runs `steps` once with `cell`, which it keeps alive, and whether they shared.
    /// The strings are raw identities, which are lent for the call, or 0 for none.
    fn web_html_navigator_share(
        window: *mut c_void,
        title: usize,
        text: usize,
        url: usize,
        cell: *mut c_void,
        steps: unsafe extern "C" fn(*mut c_void, bool),
    );
}

// https://w3c.github.io/web-share/#sharedata-dictionary
pub(crate) struct ShareData<'vm> {
    pub(crate) files: Option<MarkedVec<'vm, Ref<File>>>,
    pub(crate) title: Option<UsvString>,
    pub(crate) text: Option<UsvString>,
    pub(crate) url: Option<UsvString>,
}

/// The cell that keeps the navigator of a share alive until the person answers.
#[derive(Trace)]
struct PendingShare(Ref<Navigator>);

static PENDING_SHARE_CLASS: EmbedderClass<PendingShare> = EmbedderClass::new("PendingShare");

impl EmbedderValue for PendingShare {
    const CLASS: &'static EmbedderClass<Self> = &PENDING_SHARE_CLASS;
}

unsafe extern "C" fn finish_share(cell: *mut c_void, shared: bool) {
    // SAFETY: LibWeb passes the cell that share() made, which it kept alive.
    let (vm, cell) = unsafe {
        (
            crate::bindings::cpp_cell::vm_of_cell(cell),
            PENDING_SHARE_CLASS
                .downcast(NonNull::new(cell).expect("LibWeb passes the cell"))
                .expect("LibWeb passes a PendingShare"),
        )
    };
    let Some(promise) = cell.0.share_promise.take() else {
        return;
    };
    with_temporary_execution_context_and_callbacks(promise.realm(), || {
        if shared {
            promise.resolve(vm, ());
        } else {
            promise.reject_with_exception(
                vm,
                Exception::Dom("AbortError", Utf16String::from_ascii(b"The share was cancelled")),
            );
        }
    });
}

impl Navigator {
    // https://w3c.github.io/web-share/#dfn-validate-share-data
    // NB: Answers the URL, or none for data that cannot be shared.
    #[expect(clippy::option_option, reason = "data without a URL can be shared")]
    fn validate_share_data(&self, data: &ShareData<'_>) -> Option<Option<Url>> {
        // 1. If none of data's members title, text, url, or files are present, return false.
        // 2. Let titleTextOrUrl be true if any of title, or text, or url is present.
        let title_text_or_url = data.title.is_some() || data.text.is_some() || data.url.is_some();
        // 3. If data's files member is present:
        match &data.files {
            // 1. If titleTextOrUrl is false and data's files member is empty, return false.
            // 2. If the implementation does not support file sharing, return false.
            // FIXME: Share files.
            Some(files) if !title_text_or_url || !files.is_empty() => return None,
            None if !title_text_or_url => return None,
            _ => {}
        }

        // 4. If data's url member is present:
        let Some(url) = &data.url else {
            return Some(None);
        };
        // 1. Let url be the result of running the URL parser on data's url member, with base, and no encoding override.
        // 2. If url is failure, return false.
        let url = self.settings().parse_url(&Utf16String::from(url.clone()))?;
        // 3. Assert: url is a URL.
        // 4. If url's scheme is not a local scheme, "http", or "https", return false.
        // NB: The receiver could not open a URL with a local scheme, so those are not shared either.
        matches!(url.scheme(), "http" | "https").then_some(Some(url))
    }

    // https://w3c.github.io/web-share/#share-method
    pub(crate) fn share(
        this: &Ref<Self>,
        cx: &BrandedCallContext<'_>,
        promise: StoredPromise,
        data: ShareData<'_>,
    ) -> WebIdlResult<()> {
        let promise = promise.raw();
        let vm: &Vm = cx.vm();
        let promise = StoredPromise::from(promise);
        let reject = |exception| {
            promise.reject_with_exception(vm, exception);
            Ok(())
        };

        // 1. Let global be this's relevant global object.
        // 2. Let document be global's associated Document.
        let document = this.window.associated_document();

        // 3. If document is not fully active, return a promise rejected with an "InvalidStateError" DOMException.
        if !document.is_fully_active() {
            return reject(Exception::Dom(
                "InvalidStateError",
                Utf16String::from_ascii(b"The document is not fully active"),
            ));
        }

        // 4. If document is not allowed to use "web-share", return a promise rejected with a "NotAllowedError"
        //    DOMException.
        if !document.is_allowed_to_use_feature(PolicyControlledFeature::WebShare) {
            return reject(Exception::Dom(
                "NotAllowedError",
                Utf16String::from_ascii(b"This document is not allowed to share"),
            ));
        }

        // 5. If this.[[sharePromise]] is not null, return a promise rejected with an "InvalidStateError" DOMException.
        if this.share_promise.get().is_some() {
            return reject(Exception::Dom(
                "InvalidStateError",
                Utf16String::from_ascii(b"An earlier share has not finished"),
            ));
        }

        // 6. If global does not have transient activation, return a promise rejected with a "NotAllowedError"
        //    DOMException.
        if !this.window.has_transient_activation() {
            return reject(Exception::Dom(
                "NotAllowedError",
                Utf16String::from_ascii(b"Sharing needs a click or a key press"),
            ));
        }

        // 7. Consume user activation of global.
        this.window.consume_user_activation();

        // 8. Let base be this's relevant settings object's API base URL.
        // 9. If validate share data with data and base returns false, then return a promise rejected with a TypeError.
        // 10. If data's url member is present, set data's url to the serialized URL.
        let Some(url) = this.validate_share_data(&data) else {
            return reject(Exception::TypeError(Utf16String::from_ascii(
                b"The data cannot be shared",
            )));
        };
        let url = url.map(|url| Utf16String::from_utf8(url.serialize(ExcludeFragment::No)));
        let (title, text) = (data.title.map(Utf16String::from), data.text.map(Utf16String::from));

        // 11. Set this.[[sharePromise]] to be a new promise.
        this.share_promise.set(Some(promise));

        // 12. Return this.[[sharePromise]] and run the following steps in parallel:
        //     1. If there are no share targets available, queue a global task on the user interaction task source using
        //        global to reject this.[[sharePromise]] with an "AbortError" DOMException.
        //     2. Present the user with a choice of one or more share targets and the ability abort the operation.
        //     3. Wait for the user's choice.
        //     4. If the user chose to abort the share operation, queue a global task on the user interaction task source
        //        using global to reject with an "AbortError" DOMException.
        //     5. Activate the chosen share target, convert data to a format suitable for ingestion into the target, and
        //        transfer the converted data to the target.
        //     6. Once the data has been successfully transmitted to the share target, queue a global task on the user
        //        interaction task source using global to resolve this.[[sharePromise]] with undefined.
        // NB: The user interface does all of this, and tells how it went.
        let cell = PENDING_SHARE_CLASS.allocate(vm, |_| PendingShare(*this));
        let identity = |string: Option<&Utf16String>| string.map_or(0, Utf16String::raw_identity);
        // SAFETY: The Window and the cell are live, and the strings outlive the call.
        unsafe {
            web_html_navigator_share(
                this.window.as_ptr(),
                identity(title.as_ref()),
                identity(text.as_ref()),
                identity(url.as_ref()),
                cell.as_ptr().cast(),
                finish_share,
            );
        }
        Ok(())
    }

    // https://w3c.github.io/web-share/#canshare-data-method
    pub(crate) fn can_share(&self, _: &BrandedCallContext<'_>, data: ShareData<'_>) -> WebIdlResult<bool> {
        // 1. Let document be the this's relevant global object's associated Document.
        // 2. If document is not fully active, return false.
        // 3. If document is not allowed to use "web-share", return false.
        // 4. Return the result of validate share data with data and this's relevant settings object's API base URL.
        let document = self.window.associated_document();
        Ok(document.is_fully_active()
            && document.is_allowed_to_use_feature(PolicyControlledFeature::WebShare)
            && self.validate_share_data(&data).is_some())
    }
}
