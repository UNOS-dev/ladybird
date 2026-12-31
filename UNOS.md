# Ladybird for UNOS

UNOS shows web pages with Ladybird's engine. This copy holds the changes UNOS needs, and works toward an engine written
entirely in Rust.

The `unos` branch starts at Ladybird 2026.52.0. It has a way to build it without Ladybird's window,
and the [changes to the engine](#changes-to-the-engine) below. `master` is Ladybird's own.
The license is Ladybird's, BSD 2-Clause (see [LICENSE](LICENSE)).

## Build the engine

UNOS has a window of its own, so it needs Ladybird's helper programs and not the Qt window. With the packages of
[Ladybird's build instructions](Documentation/BuildInstructionsLadybird.md), except Qt:

```bash
Meta/build-engine.sh finished
```

`finished` then has `libexec`, `lib` and `share`, and can be moved anywhere. `JOBS` sets how much runs at once and
`LTO=ON` makes smaller, faster programs in much more time. The first build takes hours, because it builds the outside
libraries too. It works for ARM64 and x86-64 Linux.

## Changes to the engine

- **WebGL that is too slow stops.** Without a graphics driver, the Compositor draws WebGL on the processor, on the
  thread that all pages wait for. A heavy effect could hold up a click for as long as the page was open. A page now
  waits for each of its frames and measures it. When they fall three seconds behind, its contexts are lost for good, and
  the page goes on without them. Not measured: an OffscreenCanvas in a worker. The code is in
  [context_loss.rs](Libraries/LibWeb/Bindings/Rust/src/web_gl/context_loss.rs).
- **Sound without a sound daemon.** Ladybird plays through PulseAudio, which UNOS does not have, so pages were silent.
  With `-DLADYBIRD_AUDIO_BACKEND=UNOS`, which `Meta/build-engine.sh` sets, the AudioServer writes to UNOS's own sound
  file, `/run/unos/sound`. Its sandbox lets it open that one file, and no longer connect to a daemon. The code is in
  [PlaybackStreamUnos.cpp](Services/AudioServer/PlaybackStreamUnos.cpp). Not there yet: the microphone, and choosing
  between speakers.

- **Pages inside another app.** A program that shows pages in its own window can read and set cookies, run a script of
  its own before each page's, and answer that script's calls. A page can also ask how many fingers the screen takes.
  With `--only-user-of-profile`, IndexedDB and service workers stay on disk although WebDriver drives the browser. The
  code is in [AppScript.cpp](Libraries/LibWeb/HTML/AppScript.cpp) and
  [app_script.rs](Libraries/LibWeb/Bindings/Rust/src/html/app_script.rs).
- **Questions of several pages at once.** A page that waited for the answer to its own question forgot it when another
  page's question closed, and then waited forever. The window is also told which document asks.
- **File fields.** A click on the text beside the button opens the file picker, as in other browsers. A page that
  prevents the click keeps the picker closed.
- **Clicks on busy pages.** A page can queue seconds of work at once, and clicks, scrolling and drawing waited behind all
  of it. A click or key now goes first. Drawing gets up to half of the time while input or a new window size waits for
  it, and a fifth otherwise.
- **No robot where a person browses.** A window that another program shows drives its pages through WebDriver, and
  `navigator.webdriver` told every website that a robot was in control. `--driven-for-a-person` says that a person is.
  Without it, pages hear of WebDriver as before.
- **Touch.** A finger that began in a frame of another site stays with that frame until it lifts, so taps there work. A
  finger that moves away from where it began is a drag or a scroll, and no longer clicks what was under it.
  Where the window's program says that the screen takes fingers, style sheets hear of a finger instead of a mouse.
- **Name and version.** `navigator.userAgentData` answers pages that ask for the browser's name, version and kind of
  computer that way, with what the User-Agent header says. A window that is at least as tall as wide is upright to
  `screen.orientation`, as it is to style sheets, and pages hear when that changes. Letters such as é in a name for the
  User-Agent header read the same in `navigator.userAgent`.
- **No word about cameras before the person agrees.** Any page could learn whether a camera or a microphone is attached,
  and asking started the program that watches cameras. Until the person agrees, every page now sees one nameless camera
  and one nameless microphone, and a request asks the person before it says that there is none. A request that nobody
  has agreed to yet no longer waits for the page to have focus, so a page that is refused hears so at once.
- **Animated page transitions.** `document.startViewTransition()` shows the old and the new state of a page as pictures
  that glide and fade into each other, and style sheets can change how. Each picture is taken once, when the animation
  starts. Transition types and transitions between pages are not there yet.
- **The share button.** `navigator.share()` and `navigator.canShare()` hand text and links to the window's program, which
  asks the person where they should go. Files are not taken yet.
- **WebCodecs, the decoding half.** Pages can decode video (H.264, VP8, VP9, AV1) and sound (AAC, Opus, MP3, FLAC) picture
  by picture with `VideoDecoder` and `AudioDecoder`, draw a `VideoFrame` to a canvas or to WebGL, and hand frames, sound
  and chunks to workers. The media server decodes, as it does for films. The encoders are not there yet, and
  `VideoEncoder` and `AudioEncoder` do not exist, so pages can tell.
- **WebGPU.** Pages can compute and draw with `navigator.gpu`, on canvases of the page and on
  `OffscreenCanvas`, in the page and in workers. Each page and each worker that asks has a process of its own for it,
  `ladybird-webgpu`, which runs wgpu on the Vulkan driver of the system. Pictures come back through memory, so big
  canvases cost more than they do with WebGL, and a film that a page takes as a texture is copied for every frame. Not
  there yet: films without a copy, and colors beyond sRGB. `LADYBIRD_WEBGPU_DRIVER_FILES` names a Vulkan driver for this process alone.

## Where the Rust work stands

Sizes of source files in MB, without tests, measured on December 25, 2026:

| Release | Released | C and C++ | Rust |
|---|---|---:|---:|
| 2026.50.2 | December 13 | 31.3 | 60.2 |
| 2026.51.2 | December 21 | 27.7 | 72.4 |
| 2026.52.0 | December 22 | 26.4 | 76.8 |

These count every source file, so generated code is in them, and size says little about how hard a part is. The
JavaScript engine, WebAssembly, style and most of layout are Rust already. The largest C++ parts in 2026.52.0:

| Part | C++ (MB) | Notes |
|---|---:|---|
| LibWeb | 8.1 | mostly HTML 2.2, DOM 1.5, CSS 1.1, Page 0.6 |
| LibWebView | 5.3 | the browser around the engine |
| UI/Qt | 3.0 | UNOS has a window of its own and does not use this |
| WebContent, Compositor | 1.5 | the programs that run and draw pages |
| LibWebCommon, LibFetch, LibGfx, LibCore | 2.9 | |

## Plan

Ladybird's team converts several MB in a good week. Converting the same parts here would be thrown away at the next
release, so this copy follows them and takes on what they have not.

1. **Build it.** `unos` builds from source for ARM64 and x86-64 Linux, and the results pass UNOS's browser tests. Still
   to do: Ladybird's own tests.
2. **Fix what UNOS needs.** Small, separate changes that are easy to carry to the next release:
   - the first picture of a new page is sometimes not shown
   - the rule for private network addresses does not cover links and WebSockets
3. **Follow each weekly release.** Move our changes onto it, run the tests, measure again, and update the table above.
4. **Convert what is left.** Pick parts that Ladybird has no work on, that UNOS uses, and that have good tests. Start
   small and at the edges, such as LibRequests and LibHTTP. Each part must give the same results as the C++ before the
   C++ goes.
5. **Drop what UNOS does not use**, such as the Qt window, from our build. It stays in the source, to keep updates easy.
6. **Replace outside libraries last.** These are C or C++ whatever Ladybird does: Skia and ANGLE (drawing), FFmpeg
   (video), ICU and HarfBuzz (text), OpenSSL and curl (network), SQLite, and the image libraries. Each needs a Rust
   library that is as good and as safe. Until then the engine's own code can be all Rust, but the whole program is not.

Ladybird does not take changes from outside its team, so nothing here is sent to them.
