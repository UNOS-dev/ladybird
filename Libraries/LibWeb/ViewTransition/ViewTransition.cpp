/*
 * Copyright (c) 2025, Psychpsyo <psychpsyo@gmail.com>
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include <AK/Utf16StringBuilder.h>
#include <LibGfx/Bitmap.h>
#include <LibGfx/DecodedImageFrame.h>
#include <LibWeb/Animations/Animatable.h>
#include <LibWeb/CSS/ComputedValues.h>
#include <LibWeb/CSS/Serialize.h>
#include <LibWeb/CSS/StyleComputer.h>
#include <LibWeb/CSS/StyleSheetState.h>
#include <LibWeb/CSS/StyleValues/StyleValueList.h>
#include <LibWeb/DOM/Document.h>
#include <LibWeb/DOM/Element.h>
#include <LibWeb/DOM/ElementFactory.h>
#include <LibWeb/DOM/ShadowRoot.h>
#include <LibWeb/HTML/AttributeNames.h>
#include <LibWeb/HTML/HTMLCanvasElement.h>
#include <LibWeb/HTML/LocalNavigable.h>
#include <LibWeb/HTML/TagNames.h>
#include <LibWeb/Layout/LayoutRustBridge.h>
#include <LibWeb/Layout/Node.h>
#include <LibWeb/Namespace.h>
#include <LibWeb/Page/Page.h>
#include <LibWeb/Page/RenderingStats.h>
#include <LibWeb/Painting/BoxViews.h>
#include <LibWeb/Painting/PaintingRustBridge.h>
#include <LibWeb/ViewTransition/ViewTransition.h>

namespace Web::ViewTransition {

extern "C" {
// Called by Bindings/Rust/src/view_transition.
struct ViewTransitionSize {
    double width;
    double height;
};

GC::ForeignCell* web_dom_document_view_transitions(DOM::Document*);
void web_dom_document_set_view_transitions(DOM::Document*, GC::ForeignCell*);
void web_dom_document_ensure_dynamic_view_transition_style_sheet(DOM::Document*);
void web_dom_document_set_dynamic_view_transition_style_sheet_rules(DOM::Document*, FlatPtr rules);
void web_dom_document_set_rendering_suppression_for_view_transitions(DOM::Document*, bool);
void web_view_transition_document_set_captured_classes(DOM::Document*, FlatPtr const* names, FlatPtr const* classes, size_t count);
void web_view_transition_update_layout_for_capture(DOM::Document*);
void web_view_transition_update_layout_for_pseudo_element_styles(DOM::Document*);
void web_view_transition_snapshot_containing_block_size(HTML::LocalNavigable*, ViewTransitionSize*);
bool web_view_transition_element_is_rendered(DOM::Element*);
bool web_view_transition_element_has_more_than_one_box_fragment(DOM::Element*);
void web_view_transition_element_border_box_size(DOM::Element*, ViewTransitionSize*);
bool web_view_transition_element_document_scoped_view_transition_name(DOM::Element*, FlatPtr* name);
void web_view_transition_element_view_transition_classes(DOM::Element*, void* classes, void (*append)(void*, FlatPtr));
bool web_view_transition_element_skips_its_contents(DOM::Element*);
DOM::Element* web_view_transition_element_flat_tree_parent_element(DOM::Element*);
void web_view_transition_element_set_captured_in_a_view_transition(DOM::Element*, bool);
DOM::Element* web_view_transition_capture_the_image(DOM::Document*, DOM::Element*, DOM::Element* const* left_out, size_t left_out_count, double width, double height);
bool web_view_transition_element_to_viewport(DOM::Element*, float (*matrix)[4]);
FlatPtr web_view_transition_element_group_styles(DOM::Element*);
FlatPtr web_view_transition_element_backdrop_filter(DOM::Element*);
DOM::Element* web_view_transition_show_tree(DOM::Document*, DOM::Element* still_page);
DOM::Element* web_view_transition_append_pseudo_element(DOM::Element* parent, u8 type, FlatPtr name, DOM::Element* picture);
void web_view_transition_hide_tree(DOM::Document*);
void web_view_transition_request_rendering_update(DOM::Document*);
bool web_view_transition_tree_has_active_animations(DOM::Document*);
DOM::Element* web_view_transition_element_of_pseudo_element(DOM::Element*, FlatPtr serialization);
DOM::Element* web_view_transition_originating_element(DOM::Element*, FlatPtr* serialization);
}

GC::ForeignCell* web_dom_document_view_transitions(DOM::Document* document)
{
    return document->view_transitions().ptr();
}

void web_dom_document_set_view_transitions(DOM::Document* document, GC::ForeignCell* view_transitions)
{
    document->set_view_transitions(*view_transitions);
}

void web_dom_document_ensure_dynamic_view_transition_style_sheet(DOM::Document* document)
{
    document->ensure_dynamic_view_transition_style_sheet();
}

// Takes over the text of the rules.
void web_dom_document_set_dynamic_view_transition_style_sheet_rules(DOM::Document* document, FlatPtr rules)
{
    document->dynamic_view_transition_style_sheet()->replace_rules(Utf16String::adopt_raw(rules));
}

void web_dom_document_set_rendering_suppression_for_view_transitions(DOM::Document* document, bool value)
{
    document->set_rendering_suppression_for_view_transitions(value);
}

// Takes the raw identities of fly strings, which it does not consume: each of `classes` is a class of the captured
// element whose view transition name is at the same index of `names`.
void web_view_transition_document_set_captured_classes(DOM::Document* document, FlatPtr const* names, FlatPtr const* classes, size_t count)
{
    auto& style_engine = document->style_computer().style_engine();
    Vector<CSS::StyleAtomID> name_atoms;
    Vector<CSS::StyleAtomID> class_atoms;
    name_atoms.ensure_capacity(count);
    class_atoms.ensure_capacity(count);
    for (size_t i = 0; i < count; ++i) {
        name_atoms.unchecked_append(style_engine.intern_atom(Utf16FlyString::from_raw(names[i])));
        class_atoms.unchecked_append(style_engine.intern_atom(Utf16FlyString::from_raw(classes[i])));
    }
    auto* document_element = document->document_element();
    style_engine.set_view_transition_classes(document_element ? document_element->style_node_id() : CSS::StyleNodeID {}, name_atoms, class_atoms);
}

void web_view_transition_update_layout_for_capture(DOM::Document* document)
{
    document->update_layout(DOM::UpdateLayoutReason::ViewTransitionCapture);
}

void web_view_transition_update_layout_for_pseudo_element_styles(DOM::Document* document)
{
    document->update_layout(DOM::UpdateLayoutReason::ViewTransitionPseudoElementStyles);
}

void web_view_transition_snapshot_containing_block_size(HTML::LocalNavigable* navigable, ViewTransitionSize* size)
{
    auto snapshot_containing_block_size = navigable->snapshot_containing_block_size();
    *size = { snapshot_containing_block_size.width().to_double(), snapshot_containing_block_size.height().to_double() };
}

bool web_view_transition_element_is_rendered(DOM::Element* element)
{
    Layout::ForcedReadScope read { element->document() };
    return !element->not_rendered(read);
}

bool web_view_transition_element_has_more_than_one_box_fragment(DOM::Element* element)
{
    Layout::ForcedReadScope read { element->document() };
    auto const* layout_node = element->layout_node(read);
    return layout_node && Painting::has_committed_box(*layout_node) && Layout::RustFFI::layout_script_paintable_box_fragment_count(layout_node->document_host(), Layout::Node::slot_id(layout_node)) > 1;
}

void web_view_transition_element_border_box_size(DOM::Element* element, ViewTransitionSize* size)
{
    Layout::ForcedReadScope read { element->document() };
    auto const* layout_node = element->layout_node(read);
    VERIFY(layout_node && Painting::has_committed_box(*layout_node));
    auto border_box = Painting::absolute_border_box_rect(*layout_node);
    *size = { border_box.width().to_double(), border_box.height().to_double() };
}

// Hands over the name, if the element has one.
bool web_view_transition_element_document_scoped_view_transition_name(DOM::Element* element, FlatPtr* name)
{
    auto view_transition_name = element->document_scoped_view_transition_name();
    if (!view_transition_name.has_value())
        return false;
    *name = view_transition_name.release_value().into_raw();
    return true;
}

// Hands over each class of the computed value of view-transition-class for the element to append.
void web_view_transition_element_view_transition_classes(DOM::Element* element, void* classes, void (*append)(void*, FlatPtr))
{
    auto style = element->computed_style();
    if (!style)
        return;
    auto value = style->computed_style_value(CSS::PropertyID::ViewTransitionClass);
    if (!value)
        return;
    auto append_class = [&](NonnullRefPtr<CSS::StyleValue const> const& class_name) {
        if (class_name->is_custom_ident())
            append(classes, CSS::string_from_style_value(class_name).into_raw());
    };
    if (!value->is_value_list()) {
        append_class(value.release_nonnull());
        return;
    }
    for (auto const& class_name : value->as_value_list().values())
        append_class(class_name);
}

bool web_view_transition_element_skips_its_contents(DOM::Element* element)
{
    return element->skips_its_contents();
}

DOM::Element* web_view_transition_element_flat_tree_parent_element(DOM::Element* element)
{
    return element->flat_tree_parent_element();
}

void web_view_transition_element_set_captured_in_a_view_transition(DOM::Element* element, bool value)
{
    element->set_captured_in_a_view_transition(value);
}

// Draws `element` as it is now, without the elements left out, or all that the viewport shows if it is null, and returns a
// canvas of the engine's own that shows the picture, whose natural size is the size given. The canvas is transparent where
// no picture can be made.
// https://drafts.csswg.org/css-view-transitions-1/#capture-the-image
DOM::Element* web_view_transition_capture_the_image(DOM::Document* document, DOM::Element* element, DOM::Element* const* left_out, size_t left_out_count, double width, double height)
{
    CSSPixelSize size { CSSPixels::nearest_value_for(width), CSSPixels::nearest_value_for(height) };
    HTML::HTMLCanvasElement::ViewTransitionPicture picture { .natural_size = size, .shown = { {}, size }, .frame = {} };

    [&] {
        Layout::ForcedReadScope read { *document };
        document->update_layout(DOM::UpdateLayoutReason::ViewTransitionCapture);
        if (!document->has_committed_viewport_box() || !document->page().has_compositor_host())
            return;
        auto committed_box_of = [&](DOM::Element& element) -> Layout::Node const* {
            auto const* layout_node = element.layout_node(read);
            return layout_node && Painting::has_committed_box(*layout_node) ? layout_node : nullptr;
        };
        Layout::Node const* layout_node = nullptr;
        if (element) {
            layout_node = committed_box_of(*element);
            if (!layout_node)
                return;
        }
        Vector<Layout::Node const*> left_out_nodes;
        for (auto* left_out_element : ReadonlySpan<DOM::Element*> { left_out, left_out_count }) {
            if (auto const* left_out_node = committed_box_of(*left_out_element))
                left_out_nodes.append(left_out_node);
        }

        document->update_highlight_states_if_needed(read);
        auto* host = document->layout_node_arena().host();
        DOM::RustFFI::rust_html_publish_image_map_areas_if_needed(document, host, read);
        // Reading the epoch brings the visual context tree up to date, which the recording freezes.
        (void)Layout::RustFFI::render_state_visual_context_tree_structural_epoch(host, read);
        DOM::Node& root = element ? static_cast<DOM::Node&>(*element) : *document;
        root.for_each_shadow_including_inclusive_descendant([](DOM::Node& node) {
            if (auto* canvas = as_if<HTML::HTMLCanvasElement>(node); canvas && canvas->canvas_rendering_context_2d())
                canvas->prepare_for_compositing();
            return TraversalDecision::Continue;
        });
        document->page().compositor_host().flush_canvas_2d_stream();

        CSSPixelRect shown;
        auto bitmap = Painting::picture_element(read, *document, layout_node, left_out_nodes, shown);
        if (!bitmap)
            return;
        if (auto frame = Gfx::DecodedImageFrame::create(*bitmap); !frame.is_error()) {
            picture.shown = shown;
            picture.frame = frame.release_value();
        }
    }();

    auto canvas = MUST(DOM::create_element(*document, HTML::TagNames::canvas, Namespace::HTML));
    // The natural size, whose ratio gives the canvas its height.
    canvas->set_attribute_value(HTML::AttributeNames::width, Utf16String::number(max(0, static_cast<int>(round(width)))));
    canvas->set_attribute_value(HTML::AttributeNames::height, Utf16String::number(max(0, static_cast<int>(round(height)))));
    as<HTML::HTMLCanvasElement>(*canvas).set_view_transition_picture(move(picture));
    return canvas.ptr();
}

bool web_view_transition_element_to_viewport(DOM::Element* element, float (*matrix)[4])
{
    Layout::ForcedReadScope read { element->document() };
    auto const* layout_node = element->layout_node(read);
    if (!layout_node || !Painting::has_committed_box(*layout_node))
        return false;
    auto device_pixels_per_css_pixel = element->document().page().client().device_pixels_per_css_pixel();
    return Layout::RustFFI::render_state_border_box_to_viewport(layout_node->document_host(), read, device_pixels_per_css_pixel, Painting::committed_row_slot(*layout_node), reinterpret_cast<float(*)[4][4]>(matrix));
}

static Utf16String serialized_computed_value(DOM::Element const& element, CSS::PropertyID property)
{
    if (auto style = element.computed_style()) {
        if (auto value = style->computed_style_value(property))
            return value->to_utf16_string(CSS::SerializationMode::Normal);
    }
    return "initial"_utf16;
}

// Hands over the declarations of the group styles rule that take the computed values of `element`.
// https://drafts.csswg.org/css-view-transitions-1/#update-pseudo-element-styles
FlatPtr web_view_transition_element_group_styles(DOM::Element* element)
{
    Utf16StringBuilder builder;
    for (auto property : { CSS::PropertyID::WritingMode, CSS::PropertyID::Direction, CSS::PropertyID::TextOrientation, CSS::PropertyID::MixBlendMode, CSS::PropertyID::BackdropFilter, CSS::PropertyID::ColorScheme }) {
        builder.append(CSS::string_from_property_id(property));
        builder.append_ascii(": "sv);
        builder.append(serialized_computed_value(*element, property));
        builder.append_ascii("; "sv);
    }
    return builder.to_string().into_raw();
}

FlatPtr web_view_transition_element_backdrop_filter(DOM::Element* element)
{
    return serialized_computed_value(*element, CSS::PropertyID::BackdropFilter).into_raw();
}

// NB: The view transition pseudo-elements are elements of a shadow tree of the document element that scripts cannot see.
//     A slot shows the document element's own children as before. The tree of a transition is in a layer after the slot,
//     which is in the top layer of the document, where it covers the page while the transition runs.
static GC::Ptr<DOM::Element> layer_of_tree(DOM::Document& document)
{
    auto* document_element = document.document_element();
    if (!document_element)
        return {};
    auto shadow_root = document_element->shadow_root();
    if (!shadow_root || !shadow_root->is_user_agent_internal())
        return {};
    auto* layer = as_if<DOM::Element>(shadow_root->last_child());
    return layer && layer->local_name() == HTML::TagNames::div ? layer : nullptr;
}

// Returns the ::view-transition pseudo-element of a new tree. `still_page` is a picture of what the page shows below the
// tree, or null where the tree has a picture of the document element itself.
DOM::Element* web_view_transition_show_tree(DOM::Document* document, DOM::Element* still_page)
{
    auto* document_element = document->document_element();
    if (!document_element)
        return nullptr;
    web_view_transition_hide_tree(document);

    auto shadow_root = document_element->shadow_root();
    if (!shadow_root) {
        shadow_root = DOM::ShadowRoot::create(*document, *document_element, DOM::ShadowRootMode::Closed);
        shadow_root->set_user_agent_internal(true);
        document_element->set_shadow_root(shadow_root);
        MUST(shadow_root->append_child(MUST(DOM::create_element(*document, HTML::TagNames::slot, Namespace::HTML))));
    }

    auto layer = MUST(DOM::create_element(*document, HTML::TagNames::div, Namespace::HTML));
    layer->set_attribute_value(HTML::AttributeNames::style, "position: fixed; inset: 0; pointer-events: none; background: Canvas"_utf16);
    MUST(shadow_root->append_child(layer));
    DOM::RustFFI::rust_dom_set_in_top_layer(layer.ptr(), true);
    if (still_page) {
        still_page->set_attribute_value(HTML::AttributeNames::style, "position: absolute; inset: 0; width: 100%; height: 100%"_utf16);
        MUST(layer->append_child(*still_page));
    }

    auto root = MUST(DOM::create_element(*document, HTML::TagNames::div, Namespace::HTML));
    MUST(layer->append_child(root));
    root->set_associated_shadow_host_pseudo_element(CSS::PseudoElement::ViewTransition);
    return root.ptr();
}

// Takes the raw identity of a fly string, which it does not consume. The element is `picture`, if there is one.
DOM::Element* web_view_transition_append_pseudo_element(DOM::Element* parent, u8 type, FlatPtr name, DOM::Element* picture)
{
    static constexpr Array types { CSS::PseudoElement::ViewTransitionGroup, CSS::PseudoElement::ViewTransitionImagePair, CSS::PseudoElement::ViewTransitionOld, CSS::PseudoElement::ViewTransitionNew };
    GC::Ref<DOM::Element> element = picture ? GC::Ref { *picture } : MUST(DOM::create_element(parent->document(), HTML::TagNames::div, Namespace::HTML));
    // NB: The style engine tells the pseudo-elements of a type apart by their id.
    element->set_attribute_value(HTML::AttributeNames::id, Utf16FlyString::from_raw(name).to_utf16_string());
    MUST(parent->append_child(element));
    element->set_associated_shadow_host_pseudo_element(types[type]);
    return element.ptr();
}

void web_view_transition_request_rendering_update(DOM::Document* document)
{
    set_rendering_pending(*document, RenderingPendingReason::NeedsRenderingUpdate, 1);
    document->page().client().request_frame();
}

void web_view_transition_hide_tree(DOM::Document* document)
{
    auto layer = layer_of_tree(*document);
    if (!layer)
        return;
    DOM::RustFFI::rust_dom_set_in_top_layer(layer.ptr(), false);
    layer->remove();
}

bool web_view_transition_tree_has_active_animations(DOM::Document* document)
{
    // NB: Resolving the style of the pseudo-elements starts their animations.
    document->update_layout(DOM::UpdateLayoutReason::ViewTransitionPseudoElementStyles);
    auto layer = layer_of_tree(*document);
    if (!layer)
        return false;
    bool has_active_animations = false;
    layer->for_each_in_subtree_of_type<DOM::Element>([&](DOM::Element& element) {
        for (auto const& animation : element.associated_animations_unordered()) {
            if (first_is_one_of(animation.play_state(), Animations::RustFFI::AnimationPlayState::Running, Animations::RustFFI::AnimationPlayState::Paused)) {
                has_active_animations = true;
                return TraversalDecision::Break;
            }
        }
        return TraversalDecision::Continue;
    });
    return has_active_animations;
}

static bool is_view_transition_pseudo_element(CSS::PseudoElement type)
{
    return first_is_one_of(type, CSS::PseudoElement::ViewTransition, CSS::PseudoElement::ViewTransitionGroup, CSS::PseudoElement::ViewTransitionImagePair, CSS::PseudoElement::ViewTransitionOld, CSS::PseudoElement::ViewTransitionNew);
}

static Utf16String serialize_pseudo_element(DOM::Element const& element, CSS::PseudoElement type)
{
    Utf16StringBuilder builder;
    builder.append_ascii("::"sv);
    builder.append_ascii(CSS::pseudo_element_name(type));
    if (type != CSS::PseudoElement::ViewTransition) {
        builder.append_code_unit('(');
        CSS::serialize_an_identifier(builder, element.id()->view());
        builder.append_code_unit(')');
    }
    return builder.to_string();
}

GC::Ptr<DOM::Element> element_of_pseudo_element(DOM::Element& originating_element, Utf16View serialization)
{
    if (!originating_element.is_document_element())
        return {};
    auto layer = layer_of_tree(originating_element.document());
    if (!layer)
        return {};
    GC::Ptr<DOM::Element> found;
    layer->for_each_in_subtree_of_type<DOM::Element>([&](DOM::Element& element) {
        auto type = element.associated_shadow_host_pseudo_element();
        if (type.has_value() && is_view_transition_pseudo_element(*type) && serialize_pseudo_element(element, *type) == serialization) {
            found = element;
            return TraversalDecision::Break;
        }
        return TraversalDecision::Continue;
    });
    return found;
}

// Takes the raw identity of a string, which it does not consume.
DOM::Element* web_view_transition_element_of_pseudo_element(DOM::Element* originating_element, FlatPtr serialization)
{
    auto string = Utf16String::from_raw(serialization);
    return element_of_pseudo_element(*originating_element, string).ptr();
}

// Returns the element that the view transition pseudo-element `element` belongs to, and hands over the pseudo-element's
// selector, or returns null for any other element.
DOM::Element* web_view_transition_originating_element(DOM::Element* element, FlatPtr* serialization)
{
    auto type = element->associated_shadow_host_pseudo_element();
    if (!type.has_value() || !is_view_transition_pseudo_element(*type))
        return nullptr;
    *serialization = serialize_pseudo_element(*element, *type).into_raw();
    return element->document().document_element();
}

}
