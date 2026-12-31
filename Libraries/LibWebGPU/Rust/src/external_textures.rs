/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! wgpu has no external textures on Vulkan. As the page copies what it imports into a texture of one plane, a shader
//! that takes `texture_external` works as one that takes `texture_2d<f32>`, which this makes of it.
//! https://gpuweb.github.io/gpuweb/#gpuexternaltexture

use std::borrow::Cow;
use std::ops::Range;

use wgpu_core::naga::{Expression, Function, ImageClass, Module, TypeInner, front};

const EXTERNAL: &str = "texture_external";
const PLAIN: &str = "texture_2d<f32>";

/// The shader without external textures. What does not parse is left as it is, for wgpu to say why.
pub fn replace_external_textures(code: &str) -> Cow<'_, str> {
    if !code.contains(EXTERNAL) {
        return Cow::Borrowed(code);
    }
    let Ok(module) = front::wgsl::parse_str(code) else {
        return Cow::Borrowed(code);
    };
    let has_external = module.types.iter().any(|(_, ty)| {
        matches!(
            ty.inner,
            TypeInner::Image {
                class: ImageClass::External,
                ..
            }
        )
    });
    if !has_external {
        return Cow::Borrowed(code);
    }

    let blank = without_comments(code);
    let mut changes: Vec<(Range<usize>, &str)> = names(&blank, EXTERNAL)
        .map(|start| (start..start + EXTERNAL.len(), PLAIN))
        .collect();
    let functions = module
        .functions
        .iter()
        .map(|(_, function)| function)
        .chain(module.entry_points.iter().map(|entry| &entry.function));
    for function in functions {
        for (handle, expression) in function.expressions.iter() {
            let Expression::ImageLoad { image, .. } = *expression else {
                continue;
            };
            if !is_external(&module, function, &function.expressions[image]) {
                continue;
            }
            // textureLoad() of a texture that is not external also takes the level.
            if let Some(range) = function.expressions.get_span(handle).to_range()
                && let Some((end, has_comma)) = end_of_call(&blank, range.start)
            {
                changes.push((end..end, if has_comma { " 0" } else { ", 0" }));
            }
        }
    }
    changes.sort_by_key(|(range, _)| range.start);
    changes.dedup();

    let mut result = String::with_capacity(code.len() + changes.len() * 4);
    let mut done = 0;
    for (range, new) in changes {
        result.push_str(&code[done..range.start]);
        result.push_str(new);
        done = range.end;
    }
    result.push_str(&code[done..]);
    Cow::Owned(result)
}

fn is_external(module: &Module, function: &Function, image: &Expression) -> bool {
    let ty = match *image {
        Expression::GlobalVariable(variable) => module.global_variables[variable].ty,
        Expression::FunctionArgument(index) => function.arguments[index as usize].ty,
        _ => return false,
    };
    matches!(
        module.types[ty].inner,
        TypeInner::Image {
            class: ImageClass::External,
            ..
        }
    )
}

/// The code with spaces in place of its comments, so that every byte of the rest is where it was.
fn without_comments(code: &str) -> Vec<u8> {
    let mut bytes = code.as_bytes().to_vec();
    let mut at = 0;
    while at + 1 < bytes.len() {
        let end = match &bytes[at..at + 2] {
            b"//" => bytes[at..]
                .iter()
                .position(|byte| (b'\n'..=b'\r').contains(byte))
                .map_or(bytes.len(), |length| at + length),
            b"/*" => {
                // These comments nest.
                let mut depth = 0;
                let mut end = at;
                loop {
                    match bytes.get(end..end + 2) {
                        Some(b"/*") => {
                            depth += 1;
                            end += 2;
                        }
                        Some(b"*/") => {
                            depth -= 1;
                            end += 2;
                        }
                        Some(_) => end += 1,
                        None => break bytes.len(),
                    }
                    if depth == 0 {
                        break end;
                    }
                }
            }
            _ => {
                at += 1;
                continue;
            }
        };
        bytes[at..end].fill(b' ');
        at = end;
    }
    bytes
}

/// Where the name stands by itself in the code.
fn names<'a>(code: &'a [u8], name: &'a str) -> impl Iterator<Item = usize> + 'a {
    let is_part_of_name = |byte: Option<&u8>| byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    code.windows(name.len())
        .enumerate()
        .filter(move |(start, window)| {
            *window == name.as_bytes()
                && !is_part_of_name(start.checked_sub(1).and_then(|before| code.get(before)))
                && !is_part_of_name(code.get(start + name.len()))
        })
        .map(|(start, _)| start)
}

/// Where the parenthesis is that ends the call which starts here, and whether there is a comma before it.
fn end_of_call(code: &[u8], start: usize) -> Option<(usize, bool)> {
    let mut depth = 0_usize;
    let mut last = b' ';
    for (at, &byte) in code.iter().enumerate().skip(start) {
        match byte {
            b'(' | b'[' => depth += 1,
            b')' | b']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 && byte == b')' {
                    return Some((at, last == b','));
                }
            }
            _ => {}
        }
        if !byte.is_ascii_whitespace() {
            last = byte;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_other_shaders_alone() {
        let code = "// texture_external\n@fragment fn f() -> @location(0) vec4f { return vec4f(1); }";
        assert_eq!(replace_external_textures(code), code);
        let broken = "var t: texture_external";
        assert_eq!(replace_external_textures(broken), broken);
    }

    #[test]
    fn makes_plain_textures_of_external_ones() {
        let code = "
            @group(0) @binding(0) var s: sampler; // texture_external
            @group(0) @binding(1) var film: texture_external;
            @group(0) @binding(2) var still: texture_2d<f32>;
            fn one(t: texture_external, at: vec2u) -> vec4f {
                /* textureLoad(t /* here ) */ */
                return textureLoad(t, (at + vec2u(1, 0)));
            }
            @fragment fn f(@builtin(position) at: vec4f) -> @location(0) vec4f {
                let size = vec2f(textureDimensions(film));
                return textureSampleBaseClampToEdge(film, s, at.xy / size)
                    + textureLoad(film, vec2u(at.xy),) + one(film, vec2u(0))
                    + textureLoad(still, vec2u(0), 0);
            }";
        let plain = replace_external_textures(code);
        assert!(plain.contains("var film: texture_2d<f32>;"));
        assert!(plain.contains("fn one(t: texture_2d<f32>, at"));
        assert!(plain.contains("(at + vec2u(1, 0)), 0);"));
        assert!(plain.contains("vec2u(at.xy), 0)"));
        assert!(plain.contains("textureLoad(still, vec2u(0), 0)"));
        front::wgsl::parse_str(&plain).unwrap();
    }
}
