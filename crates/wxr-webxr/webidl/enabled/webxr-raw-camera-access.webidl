// Extracted from immersive-web/raw-camera-access at 52d2f29b8a42f935646170143905b0117998db4b - the IDL blocks of the specification's Bikeshed
// source, by Tools/refresh_webxr_idl.py. The documents are licensed by their contributors
// under the W3C Software and Document License; see ../LICENSE.md.

partial interface XRView {
  [SameObject] readonly attribute XRCamera? camera;
};

[SecureContext, Exposed=Window]
interface XRCamera {
  readonly attribute unsigned long width;
  readonly attribute unsigned long height;
};

partial interface XRWebGLBinding {
  WebGLTexture? getCameraImage(XRCamera camera);
};
