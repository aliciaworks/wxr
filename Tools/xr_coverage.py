#!/usr/bin/env python3
"""How much of each native API its backend actually reaches.

Each crate here is a backend that consumes one native API: `wxr-webxr` drives WebXR, `wxr-openxr` drives
OpenXR, `wxr-apple` drives ARKit and CompositorServices on visionOS. "Implemented" below means exactly one
thing and it is deliberately mechanical: the name the native API gives an item - a WebXR IDL member, an
`xr*` OpenXR command, an `ar_*`/`cp_*` C function - appears in that backend's own source, outside the
generated bindings. A backend that never names `XRHitTestSource` does not offer hit testing, whatever else
it does, and a count that says so is one a reader can check by grepping.

What this is *not* is a count of what the core offers an app - that is [`wxr::Features`], ten capabilities
with a hand-written answer per backend, and it is small enough to read. This is the other side of the same
question: of the API a backend could be reaching, how much is it reaching yet.

Usage:
    python3 Tools/xr_coverage.py            # uses a cached OpenXR registry, fetching it the first time
    python3 Tools/xr_coverage.py --no-network
"""

import argparse
import re
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The OpenXR registry, which is the spec: every command, structure and enum the API has. Cached because
# it is fetched, and pinned by being named here rather than tracking `main`.
XR_XML_URL = (
    "https://raw.githubusercontent.com/KhronosGroup/OpenXR-SDK/main/"
    "specification/registry/xr.xml"
)
XR_XML_CACHE = ROOT / "Tools" / ".cache" / "xr.xml"

# The visionOS SDK the Apple backend is built against. `check_apple_sys.py` reads the same trees.
def find_sdk():
    candidates = [Path.home() / "Developer" / "experimental" / "XROS.sdk"]
    try:
        import subprocess

        out = subprocess.run(
            ["xcrun", "--sdk", "xros", "--show-sdk-path"],
            capture_output=True,
            text=True,
        )
        if out.returncode == 0:
            candidates.append(Path(out.stdout.strip()))
    except FileNotFoundError:
        pass
    for app in sorted(Path("/Applications").glob("Xcode*.app")):
        candidates.append(
            app / "Contents/Developer/Platforms/XROS.platform/Developer/SDKs/XROS.sdk"
        )
    return next((p for p in candidates if p.is_dir()), None)


SDK = find_sdk()
APPLE_FRAMEWORKS = {
    "ARKit": "System/Library/Frameworks/ARKit.framework/Headers",
    "CompositorServices": "System/Library/Frameworks/CompositorServices.framework/Headers",
}


def source_of(crate: str, skip_generated=True) -> str:
    """A backend's own source, with the machine-written parts left out."""
    root = ROOT / "crates" / crate / "src"
    parts = []
    for path in sorted(root.rglob("*.rs")):
        if skip_generated and ("generated" in path.parts or path.parts[-2:-1] == ("sys",)):
            continue
        parts.append(path.read_text(errors="ignore"))
    return "\n".join(parts)


def names_in(text: str, pattern: str) -> set:
    return {m.group(1) for m in re.finditer(pattern, text)}


def webxr_items() -> set:
    """Every member the WebXR IDL declares: attributes, operations and constants.

    The IDL in `crates/wxr-webxr/webidl/enabled/` is the pinned spec, checked in, so there is nothing to
    fetch and nothing to guess at.
    """
    items = set()
    idl = ROOT / "crates" / "wxr-webxr" / "webidl" / "enabled"
    for path in sorted(idl.glob("*.webidl")):
        text = re.sub(r"//.*", "", path.read_text(errors="ignore"))
        items |= names_in(text, r"(?:readonly\s+)?attribute\s+[\w<>?,\[\]\s]+?\s(\w+)\s*;")
        items |= names_in(text, r"^\s*(?:[\w<>?,\[\]\s]+?)\s(\w+)\s*\([^;]*\)\s*;")
        items |= names_in(text, r"\bconst\s+[\w<>?,\[\]\s]+?\s(\w+)\s*=")
    return items


def openxr_items(fetch: bool) -> set:
    """Every `xr*` command the OpenXR registry declares."""
    if not XR_XML_CACHE.exists():
        if not fetch:
            return set()
        XR_XML_CACHE.parent.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(XR_XML_URL, timeout=60) as r:
            XR_XML_CACHE.write_bytes(r.read())
    text = XR_XML_CACHE.read_text(errors="ignore")
    return names_in(text, r'<command\s+name="(xr\w+)"')


def visionos_items() -> set:
    """Every `ar_*`/`cp_*` C function the visionOS SDK declares in the two frameworks this backend uses."""
    items = set()
    if SDK is None:
        return items
    for framework, rel in APPLE_FRAMEWORKS.items():
        headers = SDK / rel
        if not headers.is_dir():
            continue
        for path in sorted(headers.glob("*.h")):
            text = path.read_text(errors="ignore")
            items |= names_in(text, r"\b(ar_\w+)\s*\(")
            items |= names_in(text, r"\b(cp_\w+)\s*\(")
    return items


def generated_aliases() -> dict:
    """C name -> the `Type::method` the generated crate names it by.

    A backend on the generated bindings calls `ar_session_t::new`, not `ar_session_create`, so the C name
    stops appearing the moment a backend switches over. The generated crate still carries it, as the
    `#[doc(alias = ...)]` on the method - and the method is qualified by its type on purpose: a bare `new` or
    `identifier` matches half a backend by accident, `ar_plane_anchor_t::identifier` matches the one call.

    Two crates, because this backend is two frameworks: ARKit's anchors and planes, and the compositor's
    frames and views. A `cp_*` alias was invisible while only the first crate was read, which made the call
    `cp_frame_timing::presentation_time` look like a `cp_frame_timing_get_presentation_time` nobody had made.
    """
    import glob

    out = {}
    crates = ("objc2-ar-kit", "objc2-compositor-services")
    for crate in crates:
        pattern = str(
            Path.home()
            / f".cargo/git/checkouts/objc2-*/*/framework-crates/{crate}/src/generated"
        )
        for d in glob.glob(pattern):
            for path in Path(d).glob("*.rs"):
                lines = path.read_text(errors="ignore").splitlines()
                current = None
                for i, line in enumerate(lines):
                    impl = re.match(r"impl\s+(\w+)\s*\{", line)
                    if impl:
                        current = impl.group(1)
                    alias = re.match(r'\s*#\[doc\(alias = "((?:ar|cp)_\w+)"\)\]', line)
                    if alias and current:
                        for after in lines[i + 1 : i + 60]:
                            fn = re.search(r"\bfn\s+(\w+)\s*[\(<]", after)
                            if fn:
                                out[alias.group(1)] = f"{current}::{fn.group(1)}"
                                break
    return out


CORE_FEATURES = [
    "DEPTH", "PLANES", "HIT_TEST", "LIGHT_ESTIMATION", "HAND_TRACKING", "ANCHORS",
    "LAYER_QUAD", "LAYER_CYLINDER", "LAYER_EQUIRECT", "LAYER_CUBE",
]


def core_coverage() -> None:
    """Which of the core's ten capabilities each backend implements.

    The native counts above are about a backend's own API and answer "how much of that is wired". This is the
    other direction, and it is the one that says whether the *unification* is done: the core is one vocabulary,
    a backend fills in the `Features` bits it can, and a native item with no core counterpart is one no
    backend will ever count - which is why the native percentage can never reach 100% by design.
    """
    crates = ["wxr-webxr", "wxr-openxr", "wxr-apple"]
    sources = {c: source_of(c) for c in crates}
    done = {c: 0 for c in crates}

    print("\n## The core's capabilities, per backend")
    print("| Feature | " + " | ".join(crates) + " |")
    print("| --- |" + " --- |" * len(crates))
    for feature in CORE_FEATURES:
        cells = []
        for c in crates:
            hit = f"Features::{feature}" in sources[c]
            done[c] += hit
            cells.append("yes" if hit else "")
        print(f"| `{feature}` | " + " | ".join(cells) + " |")
    print(
        "| **total** | "
        + " | ".join(f"**{done[c]}/{len(CORE_FEATURES)}**" for c in crates)
        + " |"
    )


def core_methods() -> list:
    """The methods the core's `Session` trait declares - the WebXR vocabulary, as Rust.

    Only that trait: `session.rs` also holds `Backend`, whose `connect` is not something a session fills in,
    and counting it is counting a method nobody is meant to implement.
    """
    # The whole directory, not one file: the trait and the vocabulary beside it are the same module, and a
    # tool that named one file broke the first time that module was split - which is what it is for, so it
    # reads whatever is there.
    text = "\n".join(
        p.read_text(errors="ignore") for p in sorted((ROOT / "crates/wxr/src/session").rglob("*.rs"))
    )
    start = text.index("pub trait Session")
    depth, block = 0, []
    for ch in text[start:]:
        block.append(ch)
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                break
    return sorted(set(re.findall(r"^\s{4}fn (\w+)", "".join(block), re.M)))


def session_impl(crate: str) -> set:
    """The `Session` methods a backend actually defines.

    Only what is inside its `impl wxr::Session for X` block: a helper with the same name as a trait method -
    and there are several, `depth` and `planes` among them - is not the method, and counting it is how a
    backend that offers one capability reads as 94%.
    """
    directory = ROOT / "crates" / crate / "src" / "session"
    path = ROOT / "crates" / crate / "src" / "session.rs"
    if directory.is_dir():
        text = "\n".join(p.read_text(errors="ignore") for p in sorted(directory.rglob("*.rs")))
    elif path.exists():
        text = path.read_text()
    else:
        return set()
    m = re.search(r"impl\s+(?:\w+::)?Session\s+for\s+\w+\s*\{", text)
    if not m:
        return set()
    depth, block = 0, []
    for ch in text[m.start() :]:
        block.append(ch)
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                break
    return set(re.findall(r"\bfn\s+(\w+)", "".join(block)))


# Why a backend that does not name a `Session` method is not missing it.
#
# `session_impl` only counts what a backend writes, which is the right thing to count and the wrong thing to
# subtract from: a trait default is not an absence. Some of them are no-ops that mean "this platform has no
# such lever", and some are the only answer that is honest on that platform. Counting those as gaps is how a
# list of six reads as six pieces of work when none of them are.
#
# Keyed by backend, with `*` for the ones that are true everywhere, because the same default is right for one
# backend and wrong for another: `planes` is a draft nothing ships in a browser and a real extension in
# OpenXR, and `play_pcm` is Meta's extension on OpenXR, a draft method on WebXR, and absent from CoreHaptics.
#
# What is *not* in here is the point of the table. A method a backend does not write and whose default has no
# reason behind it is a question, and the script prints those separately - because the difference between
# "the default is right" and "nobody has written down why yet" is the difference between a decision and a
# hole, and only a person can tell them apart.
DEFAULT_IS_ENOUGH = {
    ("wxr-webxr", "interaction_mode"): "only a browser is ever `ScreenSpace`, and a browser writes its own",
    ("wxr-webxr", "authorization"): "a browser grants a feature when it puts it in `enabledFeatures`, which "
    "is what `features` reports - so a session that has one has already been allowed it, and a feature it "
    "did not get is a feature this session does not have rather than one the wearer refused in a way "
    "`Session::authorization` could name",
    ("wxr-webxr", "meshes"): "mesh detection is a community-group draft with no browser behind it, so a "
    "session that has found no meshes is a session whose list is empty",
    ("wxr-webxr", "set_render_quality"): "a browser has no session-wide render quality: "
    "`XRView.requestViewportScale` is one view's and is written, and an `XRWebGLLayer`'s "
    "`framebufferScaleFactor` is chosen when the layer is made rather than changed while a session runs",
    ("wxr-webxr", "device_fit"): "nothing in WebXR publishes where the eyes sit in the optics: an "
    "`XRViewerPose` is the head, and the eye offset is not a thing a page can read - fit is a fact about the "
    "display, and a browser surfaces none of it",
    ("wxr-webxr", "set_frame_repeat"): "a page cannot ask the compositor to show a frame again: "
    "`updateTargetFrameRate` changes the rate a session asks for rather than how often one frame is drawn, "
    "and pacing the browser's compositor is not something the spec gives a page",
    ("wxr-webxr", "set_space_warp"): "synthesis is `XR_FB_space_warp`, an OpenXR extension with no WebXR "
    "counterpart: a page hands the browser a colour image and, if the session has depth sensing, a depth "
    "one - there is no motion-vector image to write and no request that would ask a browser to interpolate",
    ("wxr-webxr", "input_source_name"): "WebXR has no display name for a source: `profiles` is the model a "
    "renderer picks geometry by, and `Gamepad.id` is an opaque identifier with the vendor and product codes "
    "in it rather than a name a person reads - so there is no member to answer with",
    ("wxr-webxr", "space_kinds"): "a browser has no list of reference space types: `requestReferenceSpace` "
    "answers one type at a time and may refuse any of them, so a list would be a claim the browser never "
    "made - an app that wants a floor asks for one and reads the refusal",
    ("wxr-webxr", "foveated_rendering"): "WebXR has fixed foveation only: `XRWebGLLayer.fixedFoveation` and "
    "`XRProjectionLayer.fixedFoveation`, already reached by `set_foveation`. Nothing in the spec or its "
    "eye-tracking draft exposes a runtime-owned, gaze-driven foveation mode, so there is no answer to read",
    ("wxr-webxr", "foveated_rendering_active"): "as `foveated_rendering`: the page knows the fixed level it "
    "asked for and no per-frame signal says the runtime is following the eyes - that read is Varjo's "
    "extension, not a browser concept",
    ("wxr-webxr", "image_meta"): "a WebXR session has one image (`image_count` is at most one - both eyes "
    "share the texture and viewports divide it), so the default's single `images()` answer for index zero "
    "and silence past it is the whole shape",
    ("wxr-webxr", "quad_views"): "quad views are `XR_VARJO_quad_views` / OpenXR 1.1's foveated-inset view "
    "configuration; WebXR has no four-view configuration and no way to ask for inner/outer views, so a "
    "session is stereo and the refusal is the whole answer",
    ("wxr-webxr", "quad_views_frame"): "as `quad_views`: there is no four-view configuration to locate",
    ("wxr-webxr", "set_quad_views"): "as `quad_views`: there is no four-view configuration to switch to, "
    "so the request is refused and nothing changes",
    ("wxr-openxr", "interaction_mode"): "only a browser is ever `ScreenSpace`",
    ("wxr-openxr", "authorization"): "OpenXR has no permission model of its own: a runtime that is not "
    "allowed a capability fails the call that asks for it, and there is no status to read before that - the "
    "grant is the extension's presence, which `features` already reports",
    ("wxr-openxr", "request_viewport_scale"): "OpenXR's resolution is the swapchain's to choose, and a "
    "runtime that recommends nothing is a runtime at full resolution - which is what the request would "
    "have been ignored into anyway",
    ("wxr-openxr", "set_render_quality"): "OpenXR has no render-quality call either: a swapchain's pixels "
    "are chosen when it is made, and the runtime's recommended view size is the only quality it offers a "
    "running session - which is the same fact `request_viewport_scale` rests on",
    ("wxr-openxr", "device_fit"): "OpenXR has no device-fit query: eye gaze tells a runtime where the eyes "
    "look, not where they sit in the optics, and the registry's gaze extensions are the former only",
    ("wxr-openxr", "set_frame_repeat"): "an OpenXR app paces itself: `xrWaitFrame` is the call that says "
    "when the next frame is wanted, and no extension in the registry asks a runtime to hold a frame on the "
    "display - the refresh rate is the lever this backend already has",
    ("wxr-openxr", "light"): "no multivendor extension exists: the registry's two are ByteDance's "
    "`XR_BD_spatial_light_estimation` and Android's `XR_ANDROID_light_estimation`, and neither is in "
    "`openxr-sys` 0.14, which is what this crate drives its raw calls through. Every other backend's "
    "room-understanding is somebody's extension; this one has none it could ask for, so the default is the "
    "whole of the answer rather than a feature waiting for a runtime",
    ("wxr-openxr", "light_probe"): "as `light`: the ambient direction and colour a probe carries is the "
    "same measurement under another name, and it has the same extension behind it that this backend cannot ask "
    "for",
    ("wxr-openxr", "light_probe_pose"): "as `light` and `light_probe`: with no probe there is no space to "
    "place, and the vendor extension that would report an estimate is not one this backend can ask for - so "
    "there is no direction to bring into a scene's frame either",
    ("wxr-openxr", "meshes"): "four vendor extensions are bound and all raw - `XR_FB_triangle_mesh`, "
    "`XR_META_spatial_entity_mesh`, `XR_BD_spatial_mesh` and `XR_ML_world_mesh_detection` - and they are "
    "four different shapes: a triangle mesh with its own lifecycle, a component of a spatial entity, and two "
    "whole-room scans. Picking one is picking which headsets this backend can mesh, and it has not been "
    "picked (the same choice, said at length, in `crates/wxr-openxr/src/lib.rs`)",
    ("wxr-openxr", "hit_test_source_for_profile"): "OpenXR's hit test is `XR_META_environment_raycast`, "
    "which casts the ray the app hands it: an input source's own ray is the app's to pass as that ray, and "
    "there is no source that follows a profile because there is nothing per-source to make one of",
    ("wxr-openxr", "set_passthrough_fully_obscured"): "OpenXR has no per-session passthrough promise: "
    "`XR_FB_passthrough` styles a passthrough layer and `XR_META_passthrough_preferences` sets a preference, "
    "and both are vendor extensions this backend does not take - and neither is WebXR's statement that the "
    "frame's own content covers the camera feed",
    ("wxr-apple", "hit_test_source_for_profile"): "ARKit has no raycast and no hit-test provider - "
    "`ArKit::cast` traces the ray the app gives through the triangles and planes it found - so a hit test "
    "here is always one ray the app described, and there is no source that follows an input's own aim",
    ("wxr-apple", "set_passthrough_fully_obscured"): "CompositorServices names no passthrough control: "
    "whether the world shows behind the app is the immersive space's setting, made before there is a "
    "session, and no header takes a frame's promise that its content covers it",
    ("wxr-apple", "interaction_mode"): "only a browser is ever `ScreenSpace`",
    ("wxr-openxr", "layer_needs_redraw"): "OpenXR is handed the whole layer list at `xrEndFrame`, so a layer "
    "that is not submitted is simply not composited - there is no request for a redraw to answer, and `false` "
    "is the answer rather than a call this backend has not made",
    ("wxr-apple", "layer_needs_redraw"): "the compositor draws each frame the app hands it, and owns the "
    "timing of every drawable; nothing in that model asks an app to redraw one layer",
    ("wxr-apple", "set_space_warp"): "CompositorServices has no motion-vector image and no synthesis call: "
    "a drawable is a colour texture, its depth, and the view information, so there is nothing to write a "
    "vector into and no request to turn one into an intermediate frame - the extension this asks after is "
    "Meta's and exists in no Apple header",
    ("wxr-apple", "bounds"): "visionOS has no bounds geometry; the room is not a polygon the runtime drew",
    ("wxr-apple", "environment_depth"): "`objc2-ar-kit` has no `ar_scene_depth` - the depth a drawable "
    "holds is the one being drawn into, which is not a measurement of the room (see "
    "`Session::EnvironmentDepth`)",
    ("wxr-apple", "depth_sensing"): "as `environment_depth`: no scene-depth binding to sense with",
    ("wxr-apple", "set_depth_active"): "as `environment_depth`: there is no depth sensing here to "
    "pause",
    ("wxr-apple", "layer"): "CompositorServices has no compositing layers - the drawable is the frame, and "
    "there is no layer to make, pose, sub-image or release",
    ("wxr-apple", "max_render_layers"): "as `layer`: a platform with no compositing layers has no count of "
    "them to name",
    ("wxr-apple", "binding"): "as `layer`: a binding is for a layer the *app* draws into, and a platform "
    "without compositing layers has nothing to draw into that is not already the frame",
    ("wxr-apple", "layer_image"): "as `layer`",
    ("wxr-apple", "set_layer_pose"): "as `layer`",
    ("wxr-apple", "release_layer"): "as `layer`",
    ("wxr-apple", "sub_image"): "as `layer`",
    ("wxr-apple", "play_pcm"): "CoreHaptics in the visionOS 27 SDK is `CHHapticEvent`, `CHHapticPattern` "
    "and `CHHapticPatternPlayer`, with no PCM, sample or custom-audio entry point anywhere in the headers",
    ("wxr-apple", "refresh_rates"): "CompositorServices asks a display for nothing",
    ("wxr-apple", "refresh_rate"): "as `refresh_rates`: there is no call to ask with",
    ("wxr-apple", "set_refresh_rate"): "CompositorServices tells a display nothing",
    ("wxr-apple", "request_viewport_scale"): "no `viewportScale` symbol in CompositorServices, so there is "
    "no recommended scale to hand back in the first place (`View::recommended_viewport_scale` is `None`)",
    ("wxr-apple", "set_foveation"): "the only write is `cp_layer_renderer_configuration_set_foveation_"
    "enabled`, on the configuration Apple describes as the one handed to the provider *while the layer is "
    "being made*, and unlike `set_render_quality` there is no runtime counterpart - a setter that probably "
    "does nothing is a setter that lies",
    ("wxr-apple", "foveated_rendering"): "visionOS foveation is the layer configuration's own switch "
    "(`isFoveationEnabled`, already reported as `Features::FOVEATION`), not a runtime-owned mode with a "
    "query: the rate map a drawable hands over is the whole answer, and there is no call that says the "
    "runtime is foveating on its own - that is `XR_VARJO_foveated_rendering`'s system property",
    ("wxr-apple", "foveated_rendering_active"): "as `foveated_rendering`: a drawable either carries a "
    "rate map or it does not, which the renderer sees directly as `Import::target_rate_map`, and there "
    "is no per-frame gaze flag to ask",
    ("wxr-apple", "quad_views"): "CompositorServices hands out one view per eye and arranges textures "
    "across eyes with a texture topology; it has no inner/outer view pair and no four-view configuration "
    "to enumerate",
    ("wxr-apple", "quad_views_frame"): "as `quad_views`: there is no four-view configuration to locate",
    ("wxr-apple", "set_quad_views"): "as `quad_views`: there is no view configuration to switch to and no "
    "foveated-inset frame to create",
    ("wxr-apple", "visibility_mask"): "CompositorServices has no mask geometry: a drawable's view is a "
    "texture map and a transform, and the region the optics show is the compositor's business rather than "
    "something an app is told to draw around - so the whole view is the default for want of any other answer",
}


def documented_default(crate: str, method: str) -> str:
    """Why not writing `method` is the right answer here, or `""` when nothing says it is."""
    return DEFAULT_IS_ENOUGH.get((crate, method)) or DEFAULT_IS_ENOUGH.get(("*", method), "")


def core_to_native() -> None:
    """Of the core's `Session` surface, how much each backend actually defines."""
    methods = core_methods()
    print(f"\n## WebXR -> native: the core's {len(methods)} Session methods, per backend")
    for crate in ["wxr-webxr", "wxr-openxr", "wxr-apple"]:
        hit = session_impl(crate)
        covered = [m for m in methods if m in hit]
        skipped = [m for m in methods if m not in hit]
        reasons = [m for m in skipped if documented_default(crate, m)]
        work = [m for m in skipped if not documented_default(crate, m)]
        print(
            f"- {crate}: **{100 * len(covered) / len(methods):.0f}%**"
            f" ({len(covered)}/{len(methods)})"
        )
        print(
            f"    of the {len(skipped)} not written, {len(reasons)} have a reason in this file for the "
            f"default being this platform's answer; {len(work)} do not"
        )
        if work:
            print(f"    unexplained: {', '.join(work)}")
        # A `*` entry claims *no* backend writes it, because the default is the implementation. One that
        # does has falsified the claim, and a falsified claim is worse than no claim: it is a reader who
        # believed it.
        falsified = sorted(m for m in hit if ("*", m) in DEFAULT_IS_ENOUGH)
        if falsified:
            print(f"    written anyway, so the `*` reason is wrong: {', '.join(falsified)}")


def webxr_interfaces(include_drafts: bool = True) -> set:
    """Every interface, dictionary and enum the WebXR IDL declares.

    `include_drafts` off is what the *count* reads: a community-group draft is bound so it can be called, and
    left out of every number, so a name only a draft declares is not something the count is missing.
    """
    names = set()
    idl = ROOT / "crates/wxr-webxr" / "webidl" / "enabled"
    for path in sorted(idl.glob("*.webidl")):
        if not include_drafts and path.name in WEBXR_DRAFTS:
            continue
        text = re.sub(r"//.*", "", path.read_text(errors="ignore"))
        names |= set(
            re.findall(
                r"^\s*(?:partial\s+)?(?:interface|dictionary|enum|typedef)\s+(?:mixin\s+)?(\w+)",
                text,
                re.M,
            )
        )
    return names


# The interfaces the core has under a word of its own, or folds into one of its own.
#
# A rename is not a gap: the concept is there and the specification's name for it is the specification's. A
# collapse is not one either, and it is the more interesting of the two - the specification has four event
# interfaces because a browser dispatches four kinds of event, and this core has one `Event` enum because a
# frame loop drains one queue. Four names for one thing is the browser's shape, not a meaning the core is
# missing; the same is true of an array where there is a slice, of the three bindings where there is one
# import seam, and of the three depth-information subclasses where there is one `DepthInfo` and the
# backend's own texture. What is left after both lists is the work.
RENAMES = {
    "XRRigidTransform": "Pose",
    # Permission state as an app reads it: granted, denied, or not asked yet. The core carries the three
    # rather than the EventTarget that reports them, which is why this is a rename and not an interface.
    "XRPermissionStatus": "Authorization",
    "XRReferenceSpaceType": "SpaceKind",
    "XRJointSpace": "HandJoint",
    "XRGPUSubImage": "SubImage",
    # A hit-test source that follows an input's own aim is a hit-test source: the core has one handle for
    # both kinds and cancels either the same way.
    "XRTransientInputHitTestSource": "HitTestSource",
    # The three kinds of surface a hit test may land on, which the core carries as one set rather than as the
    # specification's enum: a source asks for several at once, and a set is what that is.
    "XRHitTestTrackableType": "HitTestKinds",
}
COLLAPSED = (
    "XRSessionEvent",
    "XRInputSourceEvent",
    "XRInputSourcesChangeEvent",
    "XRReferenceSpaceEvent",
    "XRVisibilityMaskChangeEvent",
    "XRInputSourceArray",
    "XRWebGLLayer",
    "XRCPUDepthInformation",
    "XRGPUDepthInformation",
    "XRWebGLDepthInformation",
)


def webxr_gap() -> None:
    """The WebXR interfaces the core has no word for.

    The list "implement all of WebXR" is actually against: a member of an interface here cannot be translated
    by any backend, because the core has nothing to translate it into. Name matching is crude - the core calls
    `XRReferenceSpace` a `ReferenceSpace` - so this is a shortlist to read, not a verdict, and the entry that
    is a rename is the one to strike off first.
    """
    text = "\n".join(
        p.read_text(errors="ignore") for p in (ROOT / "crates/wxr/src").rglob("*.rs")
    ).lower()
    counted = {n for n in webxr_interfaces(include_drafts=False) if n.startswith("XR")}
    drafts = {n for n in webxr_interfaces() if n.startswith("XR")} - counted
    names = counted | drafts
    missing = sorted(
        n for n in names if n.lower() not in text and n.lower().removeprefix("xr") not in text
    )
    # A name only a draft declares is marked, because the number above leaves drafts out: it is a concept this
    # core could give a word to, and it is not one the count is missing.
    def label(name: str) -> str:
        return f"`{name}` *(draft)*" if name in drafts else f"`{name}`"

    # A `*Init` dictionary and a `*Set` are how the spec passes constructor arguments and collections; the
    # core takes those as arguments and slices, so they are not missing words. What is left is either a rename
    # - `XRRigidTransform` is `Pose` - or a concept the core does not have.
    dictionaries = [n for n in missing if n.endswith("Init") or n.endswith("Set")]
    renames = [n for n in missing if n in RENAMES]
    collapsed = [n for n in missing if n in COLLAPSED]
    rest = [
        n
        for n in missing
        if n not in dictionaries and n not in RENAMES and n not in COLLAPSED
    ]
    print(f"\n## WebXR XR-prefixed interfaces with no core name: {len(missing)} of {len(names)}")
    print(f"\n### the real gaps ({len(rest)}) - a concept the core has no word for, or a rename to check")
    print(", ".join(label(n) for n in rest))
    print(f"\n### dictionaries and sets ({len(dictionaries)}) - how the spec passes arguments and collections")
    print(", ".join(label(n) for n in dictionaries))
    print(f"\n### the same concept under a word of this core's own ({len(renames)})")
    print(", ".join(f"`{n}` is `{RENAMES[n]}`" for n in renames))
    print(f"\n### one thing the specification names many times ({len(collapsed)})")
    print(", ".join(f"`{n}`" for n in collapsed))



# The `openxr` crate's names for the commands, which is a rule and not a table.
#
# The crate is generated from the same registry this file reads, and it names a command by stripping `xr` and
# the vendor suffix and snake-casing what is left - `xrAcquireSwapchainImage` is `acquire_swapchain_image`,
# `xrLocateHandJointsEXT` is `locate_hand_joints`. So the name can be derived instead of written down, and a
# rule is what the count should use: forty commands copied by hand is forty that go stale the next time the
# crate is bumped. What is left over is where the crate disagrees with its own generator - the frame calls,
# which are split across the waiter and the stream, and the few that drop a word - and that is small enough to
# read.
OPENXR_RENAMES = {
    # The frame calls, split across the waiter and the stream, so neither is named after the command.
    "xrWaitFrame": "wait",
    "xrBeginFrame": "begin",
    "xrEndFrame": "end",
    # The destroys: the crate hangs them off the type's `Drop`, so what reaches one is the value existing -
    # and the value existing is the create that made it.
    "xrDestroyInstance": "create_instance",
    "xrDestroySession": "create_session",
    "xrDestroySwapchain": "create_swapchain",
    "xrDestroyActionSet": "create_action_set",
    "xrDestroyHandTrackerEXT": "create_hand_tracker",
    "xrDestroyEyeTrackerFB": "create_eye_tracker",
    # The action and the space go through the same Drop: an action is destroyed by the value the backend
    # created, and a space by the reference space or action space it was made from.
    "xrDestroyAction": "create_action",
    "xrDestroySpace": "create_reference_space",
    # And the ones that drop a word of their own.
    "xrGetSystem": "system",
    "xrEnumerateInstanceExtensionProperties": "enumerate_extensions",
    "xrAcquireSwapchainImage": "acquire_image",
    "xrWaitSwapchainImage": "wait_image",
    "xrReleaseSwapchainImage": "release_image",
    "xrEnumerateSwapchainImages": "enumerate_images",
    "xrCreateActionSpace": "create_space",
    "xrLocateSpace": "locate",
    "xrAttachSessionActionSets": "attach_action_sets",
    "xrGetVulkanGraphicsRequirementsKHR": "requirements",
    "xrGetVulkanGraphicsDeviceKHR": "vulkan_graphics_device",
    "xrRequestExitSession": "request_exit",
    # The buzz's other half: the core names the pair after what the app asked for, and the runtime names the
    # command after the feedback it stops.
    "xrStopHapticFeedback": "stop_pulse",
    # Two getters the crate names for the thing got rather than for the call: `Instance::properties` and
    # `Instance::view_configuration_properties`.
    "xrGetInstanceProperties": "properties",
    "xrGetViewConfigurationProperties": "view_configuration_properties",
    # The one command the generator gives its vendor suffix to rather than stripping it: the method is
    # `Session::get_visibility_mask_khr`, and no other spelling of the command appears.
    "xrGetVisibilityMaskKHR": "get_visibility_mask_khr",
    # The crate drops the `get` and keeps the rest, which the derived name does not.
    "xrGetInputSourceLocalizedName": "input_source_localized_name",
    "xrGetCurrentInteractionProfile": "current_interaction_profile",
    "xrGetReferenceSpaceBoundsRect": "reference_space_bounds_rect",
    # The feedback is applied through the action's own method, which the crate names after the effect the
    # call asks for rather than after the command.
    "xrApplyHapticFeedback": "apply_feedback",
}


def openxr_calls(commands) -> dict:
    """Every command, and the crate method its own name derives - the aliases this count uses.

    The crate is generated from the same registry this file reads, and it names a command by stripping `xr`,
    stripping the vendor suffix, and snake-casing what is left: `xrAcquireSwapchainImage` is
    `acquire_swapchain_image`, `xrLocateHandJointsEXT` is `locate_hand_joints`. The suffix is a run of capitals
    at the end and has to go *before* the snake casing - `EXT` snake-cased is `e_x_t`, which is how a rule that
    looked right matched nothing. So the name is derived rather than written down, and forty commands copied
    by hand are forty that go stale the next time the crate is bumped; `OPENXR_RENAMES` is only where the crate
    disagrees with its own generator.
    """
    out = {}
    for command in commands:
        name = re.sub(r"[A-Z]{2,}$", "", command.removeprefix("xr"))
        out[command] = OPENXR_RENAMES.get(command, re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower())
    return out


def spellings(name: str):
    """One word, as the specification spells it and as Rust does.

    A WebXR enum value is kebab-case and the Rust variant of the same word is CamelCase: `alpha-blend` is
    `AlphaBlend` and `world-space` is `WorldSpace`. That is spelling and not meaning - the member is reached
    when the core names the word, whichever way either side capitalises it - and matching verbatim is what made
    this count say the core had no word for `additive` while `Blend::Additive` sat in it. The aliases are the
    other matter and stay hand-written: a different *word* is a claim about meaning, and a claim needs a reader.
    """
    yield name
    words = re.split(r"[-_]", name)
    if len(words) > 1:
        yield "".join(w[:1].upper() + w[1:] for w in words)
        yield "_".join(words)
    elif name[:1].islower():
        yield name[:1].upper() + name[1:]
    # An interface is `XRInputSource` in the IDL and `XrInputSource` in `sys/`, because the generator writes a
    # leading `Xr` where the specification writes `XR`. The same word twice, so a backend that names the
    # generated type has named the interface.
    if name.startswith("XR") and len(name) > 2 and name[2].isupper():
        yield "Xr" + name[2:]
    snake = re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()
    if snake != name:
        yield snake
    # A dictionary member and an attribute are set through a setter, and a generated binding names that
    # `set_<snake>`: `init.set_aspect_ratio(...)` is a backend naming `aspectRatio` as much as a bare
    # `aspect_ratio` would be. The prefix is a word, so the boundary rule still refuses `my_aspect_ratio`.
    # It does not depend on the name having capitals: `onframeratechange` and `onreset` are one word each,
    # and the binding still calls the setter `set_onframeratechange`.
    yield "set_" + snake


def reached(name: str, source: str, aliases=None) -> bool:
    """Whether the source names this member, in any of the ways a word can be written."""
    if any(re.search(rf"\b{re.escape(s)}\b", source) for s in spellings(name)):
        return True
    return bool(aliases) and name in aliases and re.search(rf"\b{re.escape(aliases[name])}\b", source)


def report(title, total, source, aliases=None):
    hit = {n for n in total if reached(n, source, aliases)}
    pct = (100.0 * len(hit) / len(total)) if total else 0.0
    print(f"\n## {title}: {len(hit)} / {len(total)}  ({pct:.0f}%)")
    missing = sorted(total - hit)
    if missing:
        print(f"   not reached yet ({len(missing)}): " + ", ".join(missing[:24]) +
              (" ..." if len(missing) > 24 else ""))
    return len(hit), len(total)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--no-network", action="store_true", help="do not fetch the OpenXR registry")
    args = ap.parse_args()

    print("# Native API reached by each backend")

    # Each backend is reached through whatever names it has for its own spec: the browser's through the
    # generated aliases above, and OpenXR's through the safe wrapper's method names - a backend written
    # against a wrapper never spells the command it calls.
    aliases = {
        "wxr-webxr": generated_aliases(),
        "wxr-openxr": openxr_calls(openxr_items(not args.no_network)),
        "wxr-apple": generated_aliases(),
    }
    totals = 0
    done = 0
    for title, items, crate in [
        ("WebXR  (wxr-webxr)", webxr_items(), "wxr-webxr"),
        ("OpenXR (wxr-openxr)", openxr_items(not args.no_network), "wxr-openxr"),
        ("visionOS ARKit + CompositorServices (wxr-apple)", visionos_items(), "wxr-apple"),
    ]:
        if not items:
            print(f"\n## {title}: no spec found (fetch it, or point SDK at the headers)")
            continue
        h, t = report(title, items, source_of(crate), aliases.get(crate))
        done += h
        totals += t

    if totals:
        print(f"\n**total: {done} / {totals}  ({100.0 * done / totals:.0f}%)**")

    h, t = webxr_to_core()
    core_items = set()
    for p in (ROOT / "crates/wxr/src").rglob("*.rs"):
        core_items |= set(
            re.findall(r"pub (?:struct|enum|trait|fn|const|type) ([A-Za-z_]\w*)", p.read_text(errors="ignore"))
        )
    methods = core_methods()
    print(
        f"\n## WebXR -> core: **{100 * h / t:.0f}%** ({h}/{t} IDL members named by the core;"
        f" the core is {len(core_items)} public items plus {len(methods)} Session methods)"
    )
    core_to_native()
    webxr_api_coverage()
    webxr_gap()


# --- The whole WebXR API, not one specification of it. ---
#
# `webxr.webidl` is the WebXR Device API; the dozen files beside it are the modules, and Layers alone is as
# big as the core - a member of `XRLayer` or `XRHand` is as much WebXR as a member of `XRSession`. These
# redefine the three functions above so every specification is in the denominator; a later definition wins.

# What the domain leaves out: the externs, which are ours and not WebXR's, and the Community Group drafts,
# whose shape can still move under a backend. They are fetched and bound - a draft is worth being able to
# call - and not counted, because a number that moves with a draft is a number that means nothing.
WEBXR_DRAFTS = {"externs.webidl", "webxr-raw-camera-access.webidl", "webxr-real-world-meshing.webidl",
    "webxr-gamepad-haptics.webidl", "webxr-face-tracking.webidl",
    "webxr-body-tracking.webidl", "webxr-image-tracking.webidl"}


def _balanced(text, i):
    depth = 0
    for j in range(i, len(text)):
        if text[j] == "{":
            depth += 1
        elif text[j] == "}":
            depth -= 1
            if depth == 0:
                return text[i + 1 : j]
    return text[i + 1 :]


def _idl_members(path):
    raw = path.read_text(errors="ignore")
    text = re.sub(r"/\*.*?\*/", "", re.sub(r"//.*", "", raw), flags=re.S)
    out = []
    for m in re.finditer(r"\b(interface|dictionary|enum|namespace|mixin)\s+(?:mixin\s+)?(\w+)[^{;]*\{", text):
        kind, name = m.group(1), m.group(2)
        body = _balanced(text, m.end() - 1)
        if kind == "enum":
            out += [name + "." + v for v in re.findall(r'"([^"]+)"', body)]
            continue
        for chunk in re.split(r";\s*", body):
            c = " ".join(chunk.split())
            if not c:
                continue
            if "attribute" in c:
                out.append(name + "." + re.findall(r"(\w+)$", c)[0])
            elif c.startswith("const"):
                out.append(name + "." + (re.findall(r"(\w+)\s*=", c) or ["?"])[0])
            elif "(" in c:
                ops = re.findall(r"(\w+)\s*\(", c)
                out.append(name + "." + (ops[-1] if ops else "?"))
            else:
                words = re.findall(r"\w+", c)
                if words:
                    out.append(name + "." + words[-1])
    return out


def webxr_members():
    out = []
    idl = ROOT / "crates/wxr-webxr" / "webidl" / "enabled"
    for path in sorted(idl.glob("*.webidl")):
        if path.name in WEBXR_DRAFTS:
            continue
        out += _idl_members(path)
    return out


def webxr_items():
    return {q.split(".", 1)[-1] for q in webxr_members()}


def webxr_to_core():
    members = webxr_members()
    src = "\n".join(p.read_text(errors="ignore") for p in (ROOT / "crates/wxr/src").rglob("*.rs"))
    hit = [m for m in members if reached(m.split(".", 1)[1], src, ALIASES)]
    return len(hit), len(members)


def webxr_api_coverage():
    members = webxr_members()
    sources = {
        "wxr (core)": "\n".join(p.read_text(errors="ignore") for p in (ROOT / "crates/wxr/src").rglob("*.rs")),
        **{c: source_of(c) for c in ["wxr-webxr", "wxr-openxr", "wxr-apple"]},
    }
    print("\n## Of WebXR's " + str(len(members)) + " members (every specification), reached by:")
    for label, src in sources.items():
        hit = [m for m in members if reached(m.split(".", 1)[1], src, ALIASES)]
        print("- " + label + ": **" + str(round(100 * len(hit) / len(members))) + "%** (" + str(len(hit)) + "/" + str(len(members)) + ")")


# --- WebXR's names and the core's, where they differ. ---
#
# This is the one hand-written thing in this file, and on purpose: it is the claim a reader checks - "the core
# calls `requestReferenceSpace` a `space`" - and without it every count here is a floor, because the core
# renames every concept it shares and shares no name with the specification. Each line says: this member, the
# core serves it under this name.

ALIASES = {
    "requestReferenceSpace": "fn space",
    "requestAnimationFrame": "fn begin",
    "updateRenderState": "fn set_depth_range",
    "depthNear": "fn set_depth_range",
    "depthFar": "fn set_depth_range",
    "renderState": "fn blend",
    "environmentBlendMode": "fn blend",
    "fixedFoveation": "fn set_foveation",
    "supportedFrameRates": "fn refresh_rates",
    "frameRate": "fn refresh_rate",
    "updateTargetFrameRate": "fn set_refresh_rate",
    "inputSources": "fn inputs",
    "visibilityState": "fn visibility",
    "interactionMode": "fn interaction_mode",
    "depthUsage": "fn depth_sensing",
    "depthDataFormat": "fn depth_sensing",
    "depthType": "fn depth_sensing",
    "depthActive": "fn depth_sensing",
    "requestHitTestSource": "fn hit_test_source",
    "requestHitTestSourceForTransientInput": "fn hit_test_source_for_profile",
    "getHitTestResults": "fn hits",
    "getHitTestResultsForTransientInput": "fn hits",
    "createAnchor": "fn anchor",
    "delete": "fn release_anchor",
    "cancel": "fn release_hit_test_source",
    "detectedPlanes": "fn planes",
    "planeSpace": "fn planes",
    "getDepthInformation": "fn environment_depth",
    "getPose": "fn locate",
    "getViewerPose": "fn views",
    "createQuadLayer": "fn layer",
    "createCylinderLayer": "fn layer",
    "createEquirectLayer": "fn layer",
    "createCubeLayer": "fn layer",
    "createProjectionLayer": "fn layer",
    "requestLightProbe": "fn light_probe",
    "getLightEstimate": "fn light",
    "requestJointPose": "fn hand",
    "getSubImage": "fn sub_image",
    "getViewSubImage": "fn sub_image",
    "colorTextureWidth": "color_size",
    "colorTextureHeight": "color_size",
    "depthStencilTextureWidth": "depth_size",
    "depthStencilTextureHeight": "depth_size",
    "textureArrayIndex": "array_index",
}


if __name__ == "__main__":
    main()
