#!/usr/bin/env bash
# Build Ladybird's helper processes without its window, for a program that brings its own:
#   Meta/build-engine.sh OUT-FOLDER [--pack-only]
# OUT-FOLDER gets libexec, lib and share, and works from any place. Needs the packages that
# Documentation/BuildInstructionsLadybird.md lists, except Qt.
set -euo pipefail
cd "$(dirname "$0")/.."
export LADYBIRD_SOURCE_DIR=$PWD CC=${CC:-clang} CXX=${CXX:-clang++}
jobs=${JOBS:-$(nproc)}
# Without a version Ladybird takes itself for a development build: other folders for profiles, and no license list.
version=${LADYBIRD_VERSION:-2026.52.0}
out=${1:?name the folder for the finished files}
if [ "${2:-}" != --pack-only ]; then
    python=$(python3 Meta/Utils/python_environment.py --print-bin | tr -d '\r')
    export PATH=$python:$PATH VCPKG_MAX_CONCURRENCY=$jobs
    [ -d Build/vcpkg-distribution/.git ] || PYTHONPATH=Meta python3 -c 'from pathlib import Path
from Utils.build_vcpkg import build_vcpkg
build_vcpkg(Path("Build/vcpkg-distribution").resolve())'
    cmake --preset Distribution -B Build -DLADYBIRD_ENGINE_ONLY=ON -DLADYBIRD_AUDIO_BACKEND=UNOS -DBUILD_TESTING=OFF -DLADYBIRD_VERSION="$version" \
        -DLADYBIRD_BASELINE_CPU_TARGET=ON -DLADYBIRD_GENERATE_SYMBOL_FILES=OFF \
        -DLADYBIRD_ENABLE_LTO="${LTO:-OFF}" -DPKG_CONFIG_EXECUTABLE="$(command -v pkg-config)" \
        -DPython3_EXECUTABLE="$python/python" -DCMAKE_C_COMPILER="$CC" -DCMAKE_CXX_COMPILER="$CXX"
    cmake --build Build --target ladybird_engine -j"$jobs"
fi
libraries=$(echo Build/vcpkg_installed/*-linux/lib | tr ' ' '\n' | head -1)
rm -rf "$out"
mkdir -p "$out/libexec" "$out/lib"
cmake --install Build --prefix "$(realpath "$out")" --component engine
for file in Build/libexec/*; do
    strip -o "$out/libexec/${file##*/}" "$file"
    patchelf --set-rpath '$ORIGIN/../lib' "$out/libexec/${file##*/}"
done
# The libraries find each other already. icudata is one large table: patchelf and strip leave it unreadable.
todo=("$out"/libexec/* "$libraries"/libavcodec*.so.?? "$libraries"/libavformat*.so.??)
while [ ${#todo[@]} -gt 0 ]; do
    file=${todo[0]}
    todo=("${todo[@]:1}")
    for name in $( (readelf -d "$file" | sed -n 's/.*NEEDED.*\[\(.*\)\]/\1/p'); case $file in *.so.*) echo "${file##*/}" ;; esac); do
        if [ -e "$libraries/$name" ] && [ ! -e "$out/lib/$name" ]; then
            cp -L "$libraries/$name" "$out/lib/$name"
            case $name in libicudata*) ;; *) strip --strip-unneeded "$out/lib/$name" ;; esac
            todo+=("$libraries/$name")
        fi
    done
done
du -sh "$out"/*
