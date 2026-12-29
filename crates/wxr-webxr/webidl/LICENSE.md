# The licensing of the IDL in this directory

Three provenances live here, and this file says the license of each. The directory ships with the
published crate, so the license text below travels with the IDL it governs.

## The snapshots - eleven files from w3c/webref

`webxr`, `webxrlayers`, `webxr-webgpu-binding`, `webxr-ar-module`, `webxr-depth-sensing`,
`webxr-dom-overlays`, `webxr-gamepads-module`, `webxr-hand-input`, `webxr-hit-test`,
`webxr-lighting-estimation` and `webxr-plane-detection` are verbatim copies of the IDL that
[w3c/webref](https://github.com/w3c/webref) extracts from the WebXR specifications, pinned to the
commit in `Tools/refresh_webxr_idl.py`'s `WEBREF`. Each file carries webref's own extraction header,
which names the specification it came from and is left exactly as webref writes it.

The webref repository is MIT-licensed (Copyright (c) 2020 World Wide Web Consortium), but the IDL it
carries is the specifications' own content: the specifications are licensed by their contributors
under the **W3C Software and Document License**, whose full text is below. The snapshots are
therefore redistributed under that license, verbatim, headers intact.

## The extractions - seven files from the Community Group and WebApps drafts

`webxr-anchors`, `webxr-body-tracking`, `webxr-face-tracking`, `webxr-gamepad-haptics`,
`webxr-image-tracking`, `webxr-raw-camera-access` and `webxr-real-world-meshing` are cut from the
Bikeshed `<script type="idl">` / `<pre class="idl">` blocks of their specifications' repositories,
at the commits pinned in `Tools/refresh_webxr_idl.py`'s `EXTRAS`; each file's header names its
source repository and commit. Six of those repositories carry a `LICENSE.md` putting their documents
under the same **W3C Software and Document License**; the seventh, `webxr-face-tracking-1`, has no
license file at the pinned commit and its metadata names the Immersive Web Working Group's Expression
Tracking draft, so it is redistributed under the same W3C software and document terms as the rest of
the group's specifications.

## The externs - ours

`externs.webidl` is not a snapshot: it is wxr's own declarations of the DOM, WebGPU and WebGL names
the WebXR IDL refers to but does not own, and it is under this workspace's MIT license like the rest
of wxr.

## The Rust generated from this IDL

`crates/wxr-webxr/src/sys/` is generated from the IDL above by `Tools/refresh_webxr_idl.py`, and each
generated file carries an attribution header naming this license. The generator is
`wasm-bindgen-webidl`, upstream `publish = false` and used here as a tool, not redistributed.

## Notice of changes

This software includes material copied from or derived from the W3C WebXR specifications listed
below. Copyright (C) W3C (MIT, ERCIM, Keio, Beihang). Each file's header says whether it is a
verbatim webref snapshot or an extraction at a pinned commit, and every generated file under
`crates/wxr-webxr/src/sys/` carries the same notice.

- WebXR Device API (https://immersive-web.github.io/webxr/)
- WebXR Augmented Reality Module - Level 1 (https://immersive-web.github.io/webxr-ar-module/)
- WebXR Depth Sensing Module (https://immersive-web.github.io/depth-sensing/)
- WebXR DOM Overlays Module (https://immersive-web.github.io/dom-overlays/)
- WebXR Gamepads Module - Level 1 (https://immersive-web.github.io/webxr-gamepads-module/)
- WebXR Hand Input Module - Level 1 (https://immersive-web.github.io/webxr-hand-input/)
- WebXR Hit Test Module (https://immersive-web.github.io/hit-test/)
- WebXR Lighting Estimation API Level 1 (https://immersive-web.github.io/lighting-estimation/)
- WebXR Plane Detection Module (https://immersive-web.github.io/plane-detection/)
- WebXR/WebGPU Binding Module - Level 1 (https://immersive-web.github.io/webxr-webgpu-binding/)
- WebXR Layers API Level 1 (https://immersive-web.github.io/layers/)
- WebXR Anchors Module (https://immersive-web.github.io/anchors/)
- WebXR Raw Camera Access Module (https://immersive-web.github.io/raw-camera-access/)
- Gamepad Haptics PCM Extension (https://w3c.github.io/gamepad-haptics/)
- WebXR Expression Tracking - Level 1 (https://cabanier.github.io/webxr-expression-tracking-1/)
- WebXR Body Tracking Module - Level 1 (https://immersive-web.github.io/body-tracking/)
- WebXR Marker Tracking Module (https://immersive-web.github.io/marker-tracking/)
- WebXR Mesh Detection Module (https://github.com/immersive-web/real-world-meshing/)

## W3C Software and Document License (2015 version)

This is the license text the source repositories' boilerplate cites. As published:
<https://www.w3.org/copyright/software-license-2015/>; the current version lives at
<https://www.w3.org/copyright/software-license/> and is substantively the same.

> This work is being provided by the copyright holders under the following license.
>
> **License**
>
> By obtaining and/or copying this work, you (the licensee) agree that you have read, understood, and
> will comply with the following terms and conditions.
>
> Permission to copy, modify, and distribute this work, with or without modification, for any purpose
> and without fee or royalty is hereby granted, provided that you include the following on ALL copies
> of the work or portions thereof, including modifications:
>
> 1. The full text of this NOTICE in a location viewable to users of the redistributed or derivative
>    work.
>
> 2. Any pre-existing intellectual property disclaimers, notices, or terms and conditions. If none
>    exist, the W3C Software and Document Short Notice should be included.
>
> 3. Notice of any changes or modifications, through a copyright statement on the new code or
>    document such as "This software or document includes material copied from or derived from [title
>    and URI of the W3C document]. Copyright © [YEAR] W3C® (MIT, ERCIM, Keio, Beihang)."
>
> **Disclaimers**
>
> THIS WORK IS PROVIDED "AS IS," AND COPYRIGHT HOLDERS MAKE NO REPRESENTATIONS OR WARRANTIES, EXPRESS
> OR IMPLIED, INCLUDING BUT NOT LIMITED TO, WARRANTIES OF MERCHANTABILITY OR FITNESS FOR ANY
> PARTICULAR PURPOSE OR THAT THE USE OF THE SOFTWARE OR DOCUMENT WILL NOT INFRINGE ANY THIRD PARTY
> PATENTS, COPYRIGHTS, TRADEMARKS OR OTHER RIGHTS.
>
> COPYRIGHT HOLDERS WILL NOT BE LIABLE FOR ANY DIRECT, INDIRECT, SPECIAL OR CONSEQUENTIAL DAMAGES
> ARISING OUT OF ANY USE OF THE SOFTWARE OR DOCUMENT.
>
> The name and trademarks of copyright holders may NOT be used in advertising or publicity pertaining
> to the work without specific, written prior permission. Title to copyright in this work will at all
> times remain with copyright holders.