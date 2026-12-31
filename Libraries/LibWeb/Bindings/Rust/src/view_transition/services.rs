/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

use core::ffi::c_void;
use core::ptr::NonNull;

use ak::{Utf16FlyString, Utf16String};

use crate::dom::document::CppDocument;
use crate::dom::element::CppElement;
use crate::html::navigable::CppNavigable;

unsafe extern "C" {
    fn web_dom_document_ensure_dynamic_view_transition_style_sheet(document: *mut c_void);
    fn web_dom_document_set_dynamic_view_transition_style_sheet_rules(document: *mut c_void, rules: usize);
    fn web_dom_document_set_rendering_suppression_for_view_transitions(document: *mut c_void, value: bool);
    fn web_view_transition_document_set_captured_classes(
        document: *mut c_void,
        names: *const usize,
        classes: *const usize,
        count: usize,
    );
    fn web_view_transition_update_layout_for_capture(document: *mut c_void);
    fn web_view_transition_update_layout_for_pseudo_element_styles(document: *mut c_void);
    fn web_view_transition_snapshot_containing_block_size(navigable: *mut c_void, size: *mut Size);
    fn web_view_transition_element_is_rendered(element: *mut c_void) -> bool;
    fn web_view_transition_element_has_more_than_one_box_fragment(element: *mut c_void) -> bool;
    fn web_view_transition_element_border_box_size(element: *mut c_void, size: *mut Size);
    fn web_view_transition_element_document_scoped_view_transition_name(element: *mut c_void, name: *mut usize)
    -> bool;
    fn web_view_transition_element_view_transition_classes(
        element: *mut c_void,
        classes: *mut c_void,
        append: unsafe extern "C" fn(*mut c_void, usize),
    );
    fn web_view_transition_element_skips_its_contents(element: *mut c_void) -> bool;
    fn web_view_transition_element_flat_tree_parent_element(element: *mut c_void) -> *mut c_void;
    fn web_view_transition_element_set_captured_in_a_view_transition(element: *mut c_void, value: bool);
    fn web_view_transition_capture_the_image(
        document: *mut c_void,
        element: *mut c_void,
        left_out: *const *mut c_void,
        left_out_count: usize,
        width: f64,
        height: f64,
    ) -> *mut c_void;
    fn web_view_transition_element_to_viewport(element: *mut c_void, matrix: *mut [[f32; 4]; 4]) -> bool;
    fn web_view_transition_element_group_styles(element: *mut c_void) -> usize;
    fn web_view_transition_element_backdrop_filter(element: *mut c_void) -> usize;
    fn web_view_transition_show_tree(document: *mut c_void, still_page: *mut c_void) -> *mut c_void;
    fn web_view_transition_append_pseudo_element(
        parent: *mut c_void,
        r#type: u8,
        name: usize,
        picture: *mut c_void,
    ) -> *mut c_void;
    fn web_view_transition_hide_tree(document: *mut c_void);
    fn web_view_transition_request_rendering_update(document: *mut c_void);
    fn web_view_transition_tree_has_active_animations(document: *mut c_void) -> bool;
    fn web_view_transition_element_of_pseudo_element(element: *mut c_void, pseudo_element: usize) -> *mut c_void;
    fn web_view_transition_originating_element(element: *mut c_void, pseudo_element: *mut usize) -> *mut c_void;
}

/// The types of the named view transition pseudo-elements, as ViewTransition.cpp counts them.
/// https://drafts.csswg.org/css-view-transitions-1/#named-view-transition-pseudo
#[derive(Clone, Copy)]
#[repr(u8)]
pub(super) enum PseudoElementType {
    Group,
    ImagePair,
    Old,
    New,
}

/// The matrix of a place in the viewport, in CSS pixels, in row order.
pub(super) type Matrix = [[f32; 4]; 4];

pub(super) const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

#[derive(Clone, Copy, Default, PartialEq)]
#[repr(C)]
pub(super) struct Size {
    pub(super) width: f64,
    pub(super) height: f64,
}

/// The element that stands for the view transition pseudo-element of the host's `DOM::Element` `element` with the selector
/// `pseudo_element`, while a transition shows it.
pub(crate) fn element_of_pseudo_element(
    element: NonNull<c_void>,
    pseudo_element: &Utf16String,
) -> Option<NonNull<c_void>> {
    // SAFETY: The element is live, and LibWeb reads the string for the call alone, and returns null or a live element.
    NonNull::new(unsafe {
        web_view_transition_element_of_pseudo_element(element.as_ptr(), pseudo_element.raw_identity())
    })
}

/// The element that the host's `DOM::Element` `element` belongs to as a view transition pseudo-element, with its selector,
/// or none for any other element. Scripts see these in the place of `element`.
pub(crate) fn originating_element(element: NonNull<c_void>) -> Option<(NonNull<c_void>, Utf16String)> {
    let mut pseudo_element = 0;
    // SAFETY: The element is live, and LibWeb hands over the string where it returns a live element.
    unsafe {
        NonNull::new(web_view_transition_originating_element(
            element.as_ptr(),
            &raw mut pseudo_element,
        ))
        .map(|element| (element, Utf16String::from_raw_owned(pseudo_element)))
    }
}

impl CppDocument {
    pub(super) fn ensure_dynamic_view_transition_style_sheet(&self) {
        // SAFETY: The Document is live.
        unsafe { web_dom_document_ensure_dynamic_view_transition_style_sheet(self.as_ptr()) };
    }

    /// Replaces the rules of the dynamic view transition style sheet with those `rules` is the text of.
    /// https://drafts.csswg.org/css-view-transitions-1/#document-dynamic-view-transition-style-sheet
    pub(super) fn set_dynamic_view_transition_style_sheet_rules(&self, rules: Utf16String) {
        // SAFETY: The Document is live and has the style sheet, and the text is handed over.
        unsafe {
            web_dom_document_set_dynamic_view_transition_style_sheet_rules(self.as_ptr(), rules.into_raw());
        }
    }

    /// https://drafts.csswg.org/css-view-transitions-1/#document-rendering-suppression-for-view-transitions
    pub(super) fn set_rendering_suppression_for_view_transitions(&self, value: bool) {
        // SAFETY: The Document is live.
        unsafe { web_dom_document_set_rendering_suppression_for_view_transitions(self.as_ptr(), value) };
    }

    /// Has the selectors of the named view transition pseudo-elements match their classes against `classes`: each is a
    /// view transition name with a class of the element captured under that name.
    pub(super) fn set_view_transition_captured_classes(&self, classes: &[(&Utf16FlyString, &Utf16FlyString)]) {
        let names: Vec<usize> = classes.iter().map(|(name, _)| name.raw_identity()).collect();
        let classes: Vec<usize> = classes.iter().map(|(_, class)| class.raw_identity()).collect();
        // SAFETY: The Document is live, and LibWeb reads the names and the classes for the call alone.
        unsafe {
            web_view_transition_document_set_captured_classes(
                self.as_ptr(),
                names.as_ptr(),
                classes.as_ptr(),
                names.len(),
            );
        }
    }

    /// Draws `element` as it is now, without the elements `left_out`, or all that the viewport shows if it is none, and
    /// returns a canvas of the engine's own that shows the picture and has the natural size `size`.
    /// https://drafts.csswg.org/css-view-transitions-1/#capture-the-image
    pub(super) fn capture_the_image(
        &self,
        element: Option<&CppElement>,
        left_out: &[CppElement],
        size: Size,
    ) -> CppElement {
        let left_out: Vec<*mut c_void> = left_out.iter().map(|element| element.as_ptr()).collect();
        // SAFETY: The Document and the elements are live, and LibWeb returns a live element.
        unsafe {
            CppElement::from_raw(web_view_transition_capture_the_image(
                self.as_ptr(),
                element.map_or(core::ptr::null_mut(), CppElement::as_ptr),
                left_out.as_ptr(),
                left_out.len(),
                size.width,
                size.height,
            ))
        }
    }

    /// Shows a view transition tree over the page, and returns its ::view-transition pseudo-element, or none for a
    /// document without a document element. `still_page` is a picture of the page to show below the tree.
    /// https://drafts.csswg.org/css-view-transitions-1/#view-transition-tree
    pub(super) fn show_view_transition_pseudo_elements(&self, still_page: Option<&CppElement>) -> Option<CppElement> {
        // SAFETY: The Document and the picture are live.
        let root = unsafe {
            web_view_transition_show_tree(
                self.as_ptr(),
                still_page.map_or(core::ptr::null_mut(), CppElement::as_ptr),
            )
        };
        // SAFETY: LibWeb returns null or a live element.
        (!root.is_null()).then(|| unsafe { CppElement::from_raw(root) })
    }

    /// The next rendering update performs the pending transition operations, whether anything else needs one or not.
    pub(super) fn request_rendering_update_for_view_transition(&self) {
        // SAFETY: The Document is live.
        unsafe { web_view_transition_request_rendering_update(self.as_ptr()) };
    }

    pub(super) fn hide_view_transition_pseudo_elements(&self) {
        // SAFETY: The Document is live.
        unsafe { web_view_transition_hide_tree(self.as_ptr()) };
    }

    /// Whether an animation of a pseudo-element of the view transition tree is running or paused.
    pub(super) fn view_transition_pseudo_elements_have_active_animations(&self) -> bool {
        // SAFETY: The Document is live.
        unsafe { web_view_transition_tree_has_active_animations(self.as_ptr()) }
    }

    pub(super) fn update_layout_for_view_transition_capture(&self) {
        // SAFETY: The Document is live.
        unsafe { web_view_transition_update_layout_for_capture(self.as_ptr()) };
    }

    pub(super) fn update_layout_for_view_transition_pseudo_element_styles(&self) {
        // SAFETY: The Document is live.
        unsafe { web_view_transition_update_layout_for_pseudo_element_styles(self.as_ptr()) };
    }
}

impl CppNavigable {
    /// https://drafts.csswg.org/css-view-transitions-1/#snapshot-containing-block-size
    pub(super) fn snapshot_containing_block_size(&self) -> Size {
        let mut size = Size::default();
        // SAFETY: The navigable is live, and LibWeb writes the size.
        unsafe { web_view_transition_snapshot_containing_block_size(self.as_ptr(), &raw mut size) };
        size
    }
}

impl CppElement {
    /// https://drafts.csswg.org/css-images-4/#element-not-rendered
    pub(super) fn is_rendered(&self) -> bool {
        // SAFETY: The element is live.
        unsafe { web_view_transition_element_is_rendered(self.as_ptr()) }
    }

    pub(super) fn has_more_than_one_box_fragment(&self) -> bool {
        // SAFETY: The element is live.
        unsafe { web_view_transition_element_has_more_than_one_box_fragment(self.as_ptr()) }
    }

    pub(super) fn border_box_size(&self) -> Size {
        let mut size = Size::default();
        // SAFETY: The element is live, and LibWeb writes the size.
        unsafe { web_view_transition_element_border_box_size(self.as_ptr(), &raw mut size) };
        size
    }

    /// The matrix that maps the border box, with its top left as the origin, to where the viewport shows it.
    pub(super) fn border_box_to_viewport(&self) -> Matrix {
        let mut matrix = IDENTITY;
        // SAFETY: The element is live, and LibWeb writes the matrix if the element has a box.
        unsafe { web_view_transition_element_to_viewport(self.as_ptr(), &raw mut matrix) };
        matrix
    }

    /// The declarations of the group styles rule that take computed values of the element.
    pub(super) fn view_transition_group_styles(&self) -> Utf16String {
        // SAFETY: The element is live, and LibWeb hands over the string.
        unsafe { Utf16String::from_raw_owned(web_view_transition_element_group_styles(self.as_ptr())) }
    }

    /// The serialization of the computed value of backdrop-filter for the element.
    pub(super) fn computed_backdrop_filter(&self) -> Utf16String {
        // SAFETY: The element is live, and LibWeb hands over the string.
        unsafe { Utf16String::from_raw_owned(web_view_transition_element_backdrop_filter(self.as_ptr())) }
    }

    /// Appends a named view transition pseudo-element, which shows `picture` if it is some, to this one.
    pub(super) fn append_view_transition_pseudo_element(
        &self,
        r#type: PseudoElementType,
        name: &Utf16FlyString,
        picture: Option<&CppElement>,
    ) -> CppElement {
        // SAFETY: The elements are live, LibWeb reads the name for the call alone, and returns a live element.
        unsafe {
            CppElement::from_raw(web_view_transition_append_pseudo_element(
                self.as_ptr(),
                r#type as u8,
                name.raw_identity(),
                picture.map_or(core::ptr::null_mut(), CppElement::as_ptr),
            ))
        }
    }

    /// https://drafts.csswg.org/css-view-transitions-1/#document-scoped-view-transition-name
    pub(super) fn document_scoped_view_transition_name(&self) -> Option<Utf16FlyString> {
        let mut name = 0;
        // SAFETY: The element is live, and LibWeb hands over the name if it has one.
        unsafe {
            web_view_transition_element_document_scoped_view_transition_name(self.as_ptr(), &raw mut name)
                .then(|| Utf16FlyString::from_raw_owned(name))
        }
    }

    /// The identifier strings of the computed value of view-transition-class for the element.
    pub(super) fn view_transition_classes(&self) -> Vec<Utf16FlyString> {
        unsafe extern "C" fn append(classes: *mut c_void, class: usize) {
            // SAFETY: The context is the list below, and LibWeb hands over the class.
            unsafe { (*classes.cast::<Vec<Utf16FlyString>>()).push(Utf16FlyString::from_raw_owned(class)) };
        }
        let mut classes = Vec::new();
        // SAFETY: The element is live, and LibWeb calls back with the list for the call alone.
        unsafe {
            web_view_transition_element_view_transition_classes(self.as_ptr(), (&raw mut classes).cast(), append);
        }
        classes
    }

    /// https://drafts.csswg.org/css-contain-2/#skips-its-contents
    pub(super) fn skips_its_contents(&self) -> bool {
        // SAFETY: The element is live.
        unsafe { web_view_transition_element_skips_its_contents(self.as_ptr()) }
    }

    /// https://drafts.csswg.org/css-scoping-1/#flat-tree
    pub(super) fn flat_tree_parent_element(&self) -> Option<CppElement> {
        // SAFETY: The element is live, and LibWeb returns null or a live element.
        let parent = unsafe { web_view_transition_element_flat_tree_parent_element(self.as_ptr()) };
        // SAFETY: The parent is live.
        (!parent.is_null()).then(|| unsafe { CppElement::from_raw(parent) })
    }

    /// https://drafts.csswg.org/css-view-transitions-1/#captured-in-a-view-transition
    pub(super) fn set_captured_in_a_view_transition(&self, value: bool) {
        // SAFETY: The element is live.
        unsafe { web_view_transition_element_set_captured_in_a_view_transition(self.as_ptr(), value) };
    }
}
