// Extracted from immersive-web/real-world-meshing at 539768590eb39cdff665d8e7a63f37b85eb6440b - the IDL blocks of the specification's Bikeshed
// source, by Tools/refresh_webxr_idl.py. Its license and provenance are recorded in
// ../LICENSE.md. Copyright (C) W3C (MIT, ERCIM, Keio, Beihang).

[Exposed=Window] interface XRMesh {
    [SameObject] readonly attribute XRSpace meshSpace;

    readonly attribute Float32Array vertices;
    readonly attribute Uint32Array indices;
    readonly attribute DOMHighResTimeStamp lastChangedTime;
    readonly attribute DOMString? semanticLabel;
};

[Exposed=Window] interface XRMeshSet {
  readonly setlike<XRMesh>;
};

partial interface XRFrame {
  readonly attribute XRMeshSet detectedMeshes;
};
