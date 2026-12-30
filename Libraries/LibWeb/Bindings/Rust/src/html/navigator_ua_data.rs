/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! NavigatorUAData, https://wicg.github.io/ua-client-hints/#navigatoruadata
//!
//! All of it is read from the `User-Agent` value, so that a page never hears one thing here and another there.
//! LibFetch sends the same brands, in the same order, in the `Sec-CH-UA` header.

use ak::Utf16String;
use libjs_rust::api::{Array, CellRoot, Gc, IntegrityLevel, MarkedVec, Must, Object, PropertyKey, Trace, Value, Vm};

use crate::bindings::WebIdlResult;
use crate::bindings::conversions::ToJs;
use crate::bindings::environment_settings_object::CppEnvironmentSettingsObject;
use crate::bindings::interface::{
    Ref, Wrappable, allocate, create_dictionary_object, set_dictionary_member,
    with_temporary_execution_context_and_callbacks,
};
use crate::bindings::world::{self, BrandedCallContext, StoredPromise, ToWorldValue, with_call_context};
use crate::html::navigator_mixins;
use crate::media_session::media_metadata::WorldArrays;

// https://wicg.github.io/ua-client-hints/#dictdef-navigatoruabrandversion
#[derive(Clone)]
pub(crate) struct NavigatorUABrandVersion {
    pub(crate) brand: Option<Utf16String>,
    pub(crate) version: Option<Utf16String>,
}

// https://wicg.github.io/ua-client-hints/#dictdef-uadatavalues
#[derive(Clone, Default)]
pub(crate) struct UADataValues {
    pub(crate) architecture: Option<Utf16String>,
    pub(crate) bitness: Option<Utf16String>,
    pub(crate) brands: Option<Vec<NavigatorUABrandVersion>>,
    pub(crate) form_factors: Option<Vec<Utf16String>>,
    pub(crate) full_version_list: Option<Vec<NavigatorUABrandVersion>>,
    pub(crate) model: Option<Utf16String>,
    pub(crate) mobile: Option<bool>,
    pub(crate) platform: Option<Utf16String>,
    pub(crate) platform_version: Option<Utf16String>,
    pub(crate) ua_full_version: Option<Utf16String>,
    pub(crate) wow64: Option<bool>,
}

// https://wicg.github.io/ua-client-hints/#dictdef-ualowentropyjson
#[derive(Clone)]
pub(crate) struct UALowEntropyJSON {
    pub(crate) brands: Option<Vec<NavigatorUABrandVersion>>,
    pub(crate) mobile: Option<bool>,
    pub(crate) platform: Option<Utf16String>,
}

// https://wicg.github.io/ua-client-hints/#navigatoruadata
#[derive(Trace)]
pub(crate) struct NavigatorUAData {
    #[gc(untraced)]
    user_agent: String,
    brands_arrays: WorldArrays,
}

impl Wrappable for NavigatorUAData {}

fn to_utf8(string: &Utf16String) -> String {
    String::from_utf16_lossy(&string.to_utf16())
}

/// The version that follows `product` in the `User-Agent` value, such as "159.0.0.0" after "Chrome/".
fn product_version<'a>(user_agent: &'a str, product: &str) -> Option<&'a str> {
    let version = &user_agent[user_agent.find(product)? + product.len()..];
    let end = version
        .find(|character: char| !character.is_ascii_digit() && character != '.')
        .unwrap_or(version.len());
    let version = version[..end].trim_end_matches('.');
    version
        .starts_with(|character: char| character.is_ascii_digit())
        .then_some(version)
}

/// The brands and their versions, in the order in which a Chromium-based browser of the same major version lists them.
// https://wicg.github.io/ua-client-hints/#create-brands
fn brands_of(user_agent: &str, full_versions: bool) -> Vec<(String, String)> {
    // NB: The value may be one that an app chose. It then has the brands that it names, if any.
    let Some(chromium) = product_version(user_agent, "Chrome/") else {
        return Vec::new();
    };
    let major = |version: &str| version.split('.').next().unwrap_or_default().to_string();
    let Ok(seed) = major(chromium).parse::<usize>() else {
        return Vec::new();
    };
    let shown = |version: &str| {
        if full_versions {
            version.to_string()
        } else {
            major(version)
        }
    };

    // NB: The same as greased_brand_version() in LibFetch's Fetching.cpp.
    const GREASEY_CHARACTERS: [char; 11] = [' ', '(', ':', '-', '.', '/', ')', ';', '=', '?', '_'];
    const GREASED_VERSIONS: [&str; 3] = ["8", "99", "24"];
    let greased = GREASED_VERSIONS[seed % 3];
    let mut brands = vec![
        (
            format!(
                "Not{}A{}Brand",
                GREASEY_CHARACTERS[seed % 11],
                GREASEY_CHARACTERS[(seed + 1) % 11]
            ),
            if full_versions {
                format!("{greased}.0.0.0")
            } else {
                greased.to_string()
            },
        ),
        ("Chromium".to_string(), shown(chromium)),
    ];
    if let Some(version) = product_version(user_agent, "Ladybird/") {
        brands.push(("Ladybird".to_string(), shown(version)));
    }

    // NB: The same as brand_list_order() in LibFetch's Fetching.cpp: brand i goes into slot order[i].
    const ORDERS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let order = if brands.len() == 2 {
        [seed % 2, (seed + 1) % 2, 2]
    } else {
        ORDERS[seed % 6]
    };
    let mut slots = brands.into_iter().zip(order).collect::<Vec<_>>();
    slots.sort_by_key(|(_, slot)| *slot);
    slots.into_iter().map(|(brand, _)| brand).collect()
}

fn dictionaries(brands: Vec<(String, String)>) -> Vec<NavigatorUABrandVersion> {
    brands
        .into_iter()
        .map(|(brand, version)| NavigatorUABrandVersion {
            brand: Some(Utf16String::from_utf8(&brand)),
            version: Some(Utf16String::from_utf8(&version)),
        })
        .collect()
}

/// NB: The same as append_user_agent_client_hints_for_request() in LibFetch's Fetching.cpp.
fn platform_of(user_agent: &str) -> &'static str {
    let names = [
        ("Android", "Android"),
        ("iPhone", "iOS"),
        ("iPad", "iOS"),
        ("Macintosh", "macOS"),
        ("Windows", "Windows"),
        ("X11", "Linux"),
        ("Linux", "Linux"),
    ];
    names
        .iter()
        .find(|(part, _)| user_agent.contains(part))
        .map_or("Unknown", |(_, name)| *name)
}

/// The architecture and bitness of the processor. As in Chrome, a phone tells neither.
fn processor_of(platform: &str) -> (&'static str, &'static str) {
    if platform == "Android" {
        return ("", "");
    }
    let architecture = if cfg!(any(target_arch = "aarch64", target_arch = "arm")) {
        "arm"
    } else if cfg!(any(target_arch = "x86_64", target_arch = "x86")) {
        "x86"
    } else {
        ""
    };
    (
        architecture,
        if cfg!(target_pointer_width = "64") { "64" } else { "32" },
    )
}

// NB: The generated conversions of the dictionaries are only built with the bindings, so they are converted here.
fn set_member(cx: &BrandedCallContext<'_>, object: Gc<Object>, name: &str, value: Value) {
    set_dictionary_member(cx, object, &PropertyKey::from_utf8(name), value)
        .expect("defining a member of a new object does not throw");
}

fn string_to_js(cx: &BrandedCallContext<'_>, string: Utf16String) -> Value {
    string.to_js(cx).expect("converting a string does not throw")
}

fn array_of(cx: &BrandedCallContext<'_>, values: &MarkedVec<Value>) -> Value {
    Value::from_object(Array::create_from_list(cx.vm(), cx.realm(), values).upcast::<Object>())
}

fn brand_to_js(cx: &BrandedCallContext<'_>, brand: NavigatorUABrandVersion) -> Value {
    let object = CellRoot::new(create_dictionary_object(cx));
    for (name, value) in [("brand", brand.brand), ("version", brand.version)] {
        if let Some(value) = value {
            set_member(cx, object.cell(), name, string_to_js(cx, value));
        }
    }
    Value::from_object(object.cell())
}

fn brands_to_js(cx: &BrandedCallContext<'_>, brands: Vec<NavigatorUABrandVersion>) -> Value {
    let values = MarkedVec::with_capacity(cx.vm(), brands.len());
    for brand in brands {
        values.push(brand_to_js(cx, brand));
    }
    array_of(cx, &values)
}

fn values_to_js(cx: &BrandedCallContext<'_>, values: UADataValues) -> Value {
    let object = CellRoot::new(create_dictionary_object(cx));
    let strings = [
        ("architecture", values.architecture),
        ("bitness", values.bitness),
        ("model", values.model),
        ("platform", values.platform),
        ("platformVersion", values.platform_version),
        ("uaFullVersion", values.ua_full_version),
    ];
    for (name, value) in strings {
        if let Some(value) = value {
            set_member(cx, object.cell(), name, string_to_js(cx, value));
        }
    }
    for (name, value) in [("brands", values.brands), ("fullVersionList", values.full_version_list)] {
        if let Some(value) = value {
            set_member(cx, object.cell(), name, brands_to_js(cx, value));
        }
    }
    for (name, value) in [("mobile", values.mobile), ("wow64", values.wow64)] {
        if let Some(value) = value {
            set_member(cx, object.cell(), name, Value::from_bool(value));
        }
    }
    if let Some(factors) = values.form_factors {
        let list = MarkedVec::with_capacity(cx.vm(), factors.len());
        for factor in factors {
            list.push(string_to_js(cx, factor));
        }
        set_member(cx, object.cell(), "formFactors", array_of(cx, &list));
    }
    Value::from_object(object.cell())
}

impl NavigatorUAData {
    pub(crate) fn create(vm: &Vm, settings: &CppEnvironmentSettingsObject) -> Ref<NavigatorUAData> {
        let user_agent = to_utf8(&navigator_mixins::user_agent(settings));
        allocate(vm, |_| NavigatorUAData {
            user_agent,
            brands_arrays: WorldArrays::default(),
        })
    }

    fn is_mobile(&self) -> bool {
        self.user_agent.contains("Mobile")
    }

    // https://wicg.github.io/ua-client-hints/#dom-navigatoruadata-brands
    pub(crate) fn brands<'w>(&self, cx: &mut BrandedCallContext<'w>) -> WebIdlResult<world::Value<'w>> {
        let array = self.brands_arrays.get_or_create(cx, |cx| {
            let vm = cx.vm();
            let values = MarkedVec::with_capacity(vm, 3);
            for brand in dictionaries(brands_of(&self.user_agent, false)) {
                let brand = brand_to_js(cx, brand);
                brand.as_object().set_integrity_level(vm, IntegrityLevel::Frozen).must();
                values.push(brand);
            }
            let array = CellRoot::new(Array::create_from_list(vm, cx.realm(), &values));
            array.cell().set_integrity_level(vm, IntegrityLevel::Frozen).must();
            array.cell().upcast()
        });
        Ok(Value::from_object(array).to_world_value(cx))
    }

    // https://wicg.github.io/ua-client-hints/#dom-navigatoruadata-mobile
    pub(crate) fn mobile(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<bool> {
        Ok(self.is_mobile())
    }

    // https://wicg.github.io/ua-client-hints/#dom-navigatoruadata-platform
    pub(crate) fn platform(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Utf16String> {
        Ok(Utf16String::from_utf8(platform_of(&self.user_agent)))
    }

    // https://wicg.github.io/ua-client-hints/#dom-navigatoruadata-gethighentropyvalues
    pub(crate) fn get_high_entropy_values<'w>(
        &self,
        cx: &mut BrandedCallContext<'w>,
        hints: Vec<Utf16String>,
    ) -> WebIdlResult<world::Promise<'w>> {
        let vm = cx.vm();
        let promise = StoredPromise::create(vm, cx.realm());
        let platform = platform_of(&self.user_agent);
        let (architecture, bitness) = processor_of(platform);
        let text = |value: &str| Some(Utf16String::from_utf8(value));

        // The low entropy values are always there, and the others where a hint asks for them.
        let mut values = UADataValues {
            brands: Some(dictionaries(brands_of(&self.user_agent, false))),
            mobile: Some(self.is_mobile()),
            platform: text(platform),
            ..UADataValues::default()
        };
        for hint in &hints {
            match to_utf8(hint).as_str() {
                "architecture" => values.architecture = text(architecture),
                "bitness" => values.bitness = text(bitness),
                "formFactors" => {
                    let factor = if self.is_mobile() { "Mobile" } else { "Desktop" };
                    values.form_factors = Some(vec![Utf16String::from_utf8(factor)]);
                }
                "fullVersionList" => {
                    values.full_version_list = Some(dictionaries(brands_of(&self.user_agent, true)));
                }
                // NB: Neither the device's model nor the system's version is known here, which the spec has as "".
                "model" => values.model = text(""),
                "platformVersion" => values.platform_version = text(""),
                "uaFullVersion" => {
                    values.ua_full_version = text(product_version(&self.user_agent, "Chrome/").unwrap_or_default());
                }
                "wow64" => values.wow64 = Some(false),
                _ => {}
            }
        }

        let realm = promise.realm();
        with_temporary_execution_context_and_callbacks(realm, || {
            promise.resolve(vm, with_call_context(vm, realm, |cx| values_to_js(cx, values)));
        });
        Ok(promise.load(cx))
    }

    // https://wicg.github.io/ua-client-hints/#dom-navigatoruadata-tojson
    pub(crate) fn to_json(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<UALowEntropyJSON> {
        Ok(UALowEntropyJSON {
            brands: Some(dictionaries(brands_of(&self.user_agent, false))),
            mobile: Some(self.is_mobile()),
            platform: Some(Utf16String::from_utf8(platform_of(&self.user_agent))),
        })
    }
}
