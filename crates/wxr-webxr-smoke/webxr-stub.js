// A WebXR that lives on the page, for browsers that have no headset to give one.
//
// `navigator.xr` exists on every Chromium, and on a desktop it answers `immersive-vr` with no - there is no
// device behind it. The Immersive Web Emulator is the usual answer, and it is an extension with a popup, a
// device catalogue and a race between two content scripts over who dispatches the device definition first,
// which is a thing to have archaeology for rather than a test to depend on. So this file instead: an XRSystem
// of our own, with two controllers, two hands and a head that moves, and no compositing at all.
//
// What it is good for is exactly what it has. It runs the session ladder, the reference spaces, the poses, the
// input sources, the hand joints, the haptics and the frame loop - every call `wxr-webxr` makes on a browser
// that has no images to give. Without `?gpu` it has no `XRGPUBinding` that means anything, so a session granted
// `webgpu` would be a session granted a feature it cannot honour: it is not in `enabledFeatures`, and a session
// like that is what `Presentation::Composited` with no pictures *is*. That is the honest answer, and the run
// that has nothing to draw is the one that proves it.
//
// **`?gpu` is the other answer.** The same page with the same XRSystem, plus an `XRGPUBinding` of our own that
// hands over textures the page's WebGPU device really made - so the image path has something to read: an
// `ImageMeta` with an extent and a format, one image, one viewport and one array layer per eye, and the room's
// depth for a session that asked for it. The binding replaces the browser's own, which it has to: Chromium
// ships one behind `--enable-features=WebXRWebGPUBinding` and its constructor validates the session against
// the browser's, so a stub session handed to it is a `TypeError` and a binding that never exists is a session
// with no images. A page that asked for the stub gets the stub, all the way down.
//
// It is loaded by `stub.html` and not by `index.html`, which is the whole of how it is opted into: a page that
// asked for the stub gets it, and a page that did not gets whatever the browser really has.

'use strict';

/**
 * Whether this page asked for the stub's WebGPU binding, which is all `?gpu` is.
 *
 * Read from the URL rather than from a global so that it is the driver's decision and not the stub's: two runs
 * of one page, and the difference between them is the address they were opened at.
 */
const GPU = new URLSearchParams(globalThis.location ? globalThis.location.search : '').has('gpu');

/**
 * Every picture the binding made that is not the projection layer, in the order it made them.
 *
 * The page keeps them because a layer's attributes are what the backend set on it, not what it was asked for:
 * a run can only tell a radius from an aspect ratio by reading the object the setters landed on.
 */
globalThis.__wxrLayerSaid = [];

/** A rigid transform, as seven numbers: position first, then the quaternion. */
function invert(t) {
  const iq = [-t[3], -t[4], -t[5], t[6]];
  const p = rotate(iq, [t[0], t[1], t[2]]);
  return [-p[0], -p[1], -p[2], iq[0], iq[1], iq[2], iq[3]];
}

/** `a` after `b`: where something at `b` lands once `a` has moved. */
function compose(a, b) {
  const p = rotate([a[3], a[4], a[5], a[6]], [b[0], b[1], b[2]]);
  const q = multiply([a[3], a[4], a[5], a[6]], [b[3], b[4], b[5], b[6]]);
  return [a[0] + p[0], a[1] + p[1], a[2] + p[2], q[0], q[1], q[2], q[3]];
}

/** `what` measured from `to`, which is the only shape `getPose` has. */
function relative(what, to) {
  return compose(invert(to), what);
}

function multiply(a, b) {
  return [
    a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
    a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
    a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
    a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
  ];
}

function rotate(q, v) {
  const u = [q[0], q[1], q[2]];
  const s = q[3];
  const dot = u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
  const uu = u[0] * u[0] + u[1] * u[1] + u[2] * u[2];
  const cross = [
    u[1] * v[2] - u[2] * v[1],
    u[2] * v[0] - u[0] * v[2],
    u[0] * v[1] - u[1] * v[0],
  ];
  return [
    2 * dot * u[0] + (s * s - uu) * v[0] + 2 * s * cross[0],
    2 * dot * u[1] + (s * s - uu) * v[1] + 2 * s * cross[1],
    2 * dot * u[2] + (s * s - uu) * v[2] + 2 * s * cross[2],
  ];
}

/** The column-major 4x4 a browser hands over with a pose. */
function matrixOf(t) {
  const [x, y, z, qx, qy, qz, qw] = t;
  const xx = qx * qx;
  const yy = qy * qy;
  const zz = qz * qz;
  const xy = qx * qy;
  const xz = qx * qz;
  const yz = qy * qz;
  const wx = qw * qx;
  const wy = qw * qy;
  const wz = qw * qz;
  return new Float32Array([
    1 - 2 * (yy + zz), 2 * (xy + wz), 2 * (xz - wy), 0,
    2 * (xy - wz), 1 - 2 * (xx + zz), 2 * (yz + wx), 0,
    2 * (xz + wy), 2 * (yz - wx), 1 - 2 * (xx + yy), 0,
    x, y, z, 1,
  ]);
}

/** A browser's `XRRigidTransform`, which is the same seven numbers read one at a time. */
function rigid(t) {
  const back = invert(t);
  return {
    position: { x: t[0], y: t[1], z: t[2], w: 1 },
    orientation: { x: t[3], y: t[4], z: t[5], w: t[6] },
    matrix: matrixOf(t),
    get inverse() {
      return rigid(back);
    },
  };
}

/** The projection matrix four openings make, which is the standard inverse `field_of_view` reads back. */
function projection(up, down, left, right, near, far) {
  const u = Math.tan(up);
  const d = Math.tan(down);
  const l = Math.tan(left);
  const r = Math.tan(right);
  const m = new Float32Array(16);
  m[0] = 2 / (r + l);
  m[5] = 2 / (u + d);
  m[8] = (r - l) / (r + l);
  m[9] = (u - d) / (u + d);
  m[10] = -(far + near) / (far - near);
  m[11] = -1;
  m[14] = -2 * far * near / (far - near);
  return m;
}

/** An eye opening in radians, as a headset's is: wider than it is tall, and more down than up. */
const FOV = [46 * Math.PI / 180, 42 * Math.PI / 180, 52 * Math.PI / 180, 52 * Math.PI / 180];
/** How far apart the eyes are, and how far in front of the head each one sits. */
const IPD = 0.032;
/** The eye height the floor space is asked for, which is the point of a floor space. */
const EYE_HEIGHT = 1.7;

/**
 * Where the head is, in the world, at time `t`.
 *
 * It moves on purpose. A frame loop that reads a pose once and caches it looks exactly like one that reads it
 * every frame until something moves, and eight frames of a head standing still prove nothing about which this
 * is - so the printed eye positions walk, and a reader can see them walk.
 */
function headAt(t) {
  const seconds = t / 1000;
  return [
    0.05 * Math.sin(seconds / 2),
    EYE_HEIGHT + 0.03 * Math.sin(seconds),
    0.02 * Math.cos(seconds / 3),
    0, 0, 0, 1,
  ];
}

/**
 * A space, and where it is in the world.
 *
 * The two kinds differ in the only way that matters: an input source's space has a pose of its own that a frame
 * reports, while a reference space is an *origin* that other poses are measured from. Both are asked the same
 * question by `getPose`, so both answer it the same way.
 */
class XRSpace {
  constructor(world) {
    this._world = world;
  }

  /** Where this space is in the world at the frame being built. `t` is the frame's own time. */
  at(_t) {
    return this._world;
  }
}

/** A reference space, which is an origin rather than a thing at a place. */
class XRReferenceSpace extends XRSpace {
  constructor(type, origin) {
    super(null);
    this._type = type;
    // Where the *origin* of this space is in the world, which is what the head and the hands are measured
    // against. `viewer` and `local` are the two that move with the head at the moment they were made.
    this._origin = origin;
    this.onreset = null;
  }

  at(t) {
    if (this._type === 'viewer') {
      return headAt(t);
    }
    return this._origin;
  }

  getOffsetReferenceSpace(transform) {
    const offset = [
      transform.position.x,
      transform.position.y,
      transform.position.z,
      transform.orientation.x,
      transform.orientation.y,
      transform.orientation.z,
      transform.orientation.w,
    ];
    const derived = new XRReferenceSpace(this._type, null);
    const base = this;
    derived.at = (t) => compose(base.at(t), offset);
    return derived;
  }
}

/**
 * A place the browser is keeping fixed, as this stub keeps one: a world transform it never re-tracks.
 *
 * `anchorSpace` throws once the anchor is deleted, which is the throw `wxr-webxr` catches - a place that is
 * gone is `None` from `anchor_pose` rather than a frame that stops happening.
 *
 * It holds its session because a name outlives the anchor: `requestPersistentHandle` puts the world into the
 * session's own map, and `restorePersistentAnchor` makes a new anchor from it. The name is the session's and
 * not the anchor's, which is the whole point of asking for one.
 */
class XRAnchor {
  constructor(session, world) {
    this.session = session;
    this._world = world;
    this._space = new XRSpace(world);
    this._deleted = false;
  }

  get anchorSpace() {
    if (this._deleted) {
      throw new DOMException('the anchor has been deleted', 'InvalidStateError');
    }
    return this._space;
  }

  /**
   * The name that outlives the session, which here is a UUID made from how many have been asked for.
   *
   * Counted on the global object because what the page checks is that the backend asked once and not once per
   * frame: a stub that answered with a constant could not tell the two apart, and one that counted only the
   * answers could not tell a second ask that read the same name from a first.
   */
  requestPersistentHandle() {
    if (this._deleted) {
      return Promise.reject(new DOMException('the anchor has been deleted', 'InvalidStateError'));
    }
    globalThis.__wxrPersistentHandleRequests = (globalThis.__wxrPersistentHandleRequests || 0) + 1;
    const uuid = anchorUUID(globalThis.__wxrPersistentHandleRequests);
    // The place, not the anchor: restoring makes a new handle for the same place, and a name that pointed at a
    // released anchor would be a name nothing could be restored from.
    this.session._persisted.set(uuid, this._world);
    return Promise.resolve(uuid);
  }

  delete() {
    if (!this._deleted) {
      this._deleted = true;
      globalThis.__wxrAnchorsDeleted = (globalThis.__wxrAnchorsDeleted || 0) + 1;
    }
  }
}

/** The text form of a UUID, numbered so that two anchors do not share a name. */
function anchorUUID(count) {
  return `00000000-0000-4000-8000-${count.toString(16).padStart(12, '0')}`;
}

/**
 * The ray a hit test is asked along, which is `XRRay` - a class this browser does not have, since it has no
 * WebXR of its own.
 *
 * What the real constructor does that matters here is normalise the direction: the core sends whatever an app
 * wrote, and a ray that was not normalised would land twice as far for a direction twice as long. The fields
 * are plain objects rather than `DOMPointReadOnly`s, which is all `wxr-webxr` reads.
 */
class XRRay {
  constructor(origin = {}, direction = {}) {
    const x = origin.x ?? 0;
    const y = origin.y ?? 0;
    const z = origin.z ?? 0;
    const dx = direction.x ?? 0;
    const dy = direction.y ?? 0;
    const dz = direction.z ?? -1;
    const length = Math.hypot(dx, dy, dz);
    if (!Number.isFinite(length) || length === 0) {
      throw new TypeError('an XRRay needs a direction');
    }
    this.origin = { x, y, z, w: 1 };
    this.direction = { x: dx / length, y: dy / length, z: dz / length, w: 0 };
  }
}

/**
 * A source of hits along one ray, which is `XRHitTestSource`.
 *
 * A class rather than a plain object because `wxr-webxr` reaches it through `dyn_into`, whose check is
 * `instanceof` against this name - an object without the prototype is a source that never arrives, and the
 * frames after the ask would look exactly like frames before a promise landed.
 */
class XRHitTestSource {
  constructor(space, ray) {
    this.space = space;
    this.ray = ray;
    this.cancelled = false;
  }

  cancel() {
    this.cancelled = true;
  }
}

/**
 * A source of hits along whichever input source carries a profile, which is `XRTransientInputHitTestSource`.
 *
 * The other half of `XRHitTestSource`, and a class for the same reason: `wxr-webxr` tells the two answers
 * apart with `instanceof`, and a plain object would be a source that never arrived.
 */
class XRTransientInputHitTestSource {
  constructor(profile) {
    this.profile = profile;
    this.cancelled = false;
  }

  cancel() {
    this.cancelled = true;
  }
}

/** One place a ray met the room, which is `XRHitTestResult` and holds where that was in the world. */
class XRHitTestResult {
  constructor(where, time) {
    this._where = where;
    this._time = time;
  }

  getPose(baseSpace) {
    return baseSpace
      ? new XRPose(relative(this._where, baseSpace.at(this._time)))
      : null;
  }
}

/**
 * One input source's hits, which is `XRTransientInputHitTestResult`.
 *
 * The same `XRHitTestResult` list a ray source answers, grouped by the pointer that asked - which is the
 * whole of what the transient form adds.
 */
class XRTransientInputHitTestResult {
  constructor(inputSource, results) {
    this.inputSource = inputSource;
    this.results = results;
  }
}

/** The dictionary `updateRenderState` is handed, and the only shape it has to have. */
class XRRenderStateInit {
  constructor() {
    this.depthNear = undefined;
    this.depthFar = undefined;
    this.layers = undefined;
    this.baseLayer = undefined;
  }
}

class XRView {
  constructor(eye, index, transform, near, far) {
    this.eye = eye;
    this.index = index;
    this.transform = rigid(transform);
    this.projectionMatrix = projection(FOV[0], FOV[1], FOV[2], FOV[3], near, far);
    this.recommendedViewportScale = undefined;
    this.isFirstPersonObserver = false;
  }

  /**
   * The one method that changes a viewport, and the reason it is written out rather than left missing: its
   * argument is a WebIDL `double`, so a NaN or an infinity is a `TypeError` before the algorithm runs. A
   * backend that passed one would stop here, which is exactly the failure this page is for.
   */
  requestViewportScale(scale) {
    if (scale === undefined || scale === null) {
      return;
    }
    if (typeof scale !== 'number' || !Number.isFinite(scale)) {
      throw new TypeError('requestViewportScale: the scale is not a finite number');
    }
    // The specification's own steps: at or below zero is no request, and above one is one.
    if (scale <= 0.0) {
      return;
    }
    this.requestedViewportScale = Math.min(scale, 1.0);
    // The page reads this back, because the answer to a request is not the request.
    globalThis.__wxrViewportScale = this.requestedViewportScale;
  }
}

class XRViewerPose {
  constructor(transform, near, far) {
    this.transform = rigid(transform);
    // There is no head behind a desktop stub, so the head it reports is a guess - and saying so is what gives
    // a page something to check `XRPose.emulatedPosition` against. A runtime with tracking would say `false`.
    this.emulatedPosition = true;
    // A head moving sideways and not turning, which is the half-known case: WebXR reports each half as a
    // nullable attribute of its own, and a backend that required both would lose the one it was given.
    this.linearVelocity = { x: 0.5, y: 0, z: 0, w: 0 };
    this.angularVelocity = null;
    const views = [];
    for (const [eye, index, x] of [['left', 0, -IPD], ['right', 1, IPD]]) {
      views.push(new XRView(eye, index, compose(transform, [x, 0, 0, 0, 0, 0, 1]), near, far));
    }
    this.views = views;
  }
}

class XRPose {
  constructor(transform, emulated = false) {
    this.transform = rigid(transform);
    this.emulatedPosition = emulated;
    // Both halves, because a controller is a hand that both travels and turns: the core's `Motion` carries
    // them separately and a stub that sent only one would never exercise the other.
    this.linearVelocity = { x: 0.1, y: 0, z: 0.2, w: 0 };
    this.angularVelocity = { x: 0, y: 0.5, z: 0, w: 0 };
  }
}

class XRJointPose extends XRPose {
  constructor(transform, radius) {
    super(transform);
    this.radius = radius;
  }
}

/** The 25 joints a hand has, and where each one is from the wrist. */
const JOINTS = {
  wrist: [0, 0, 0],
  'thumb-metacarpal': [-0.02, 0.01, 0.03],
  'thumb-phalanx-proximal': [-0.03, 0.03, 0.05],
  'thumb-phalanx-distal': [-0.04, 0.05, 0.07],
  'thumb-tip': [-0.05, 0.06, 0.09],
  'index-finger-metacarpal': [-0.02, 0, -0.02],
  'index-finger-phalanx-proximal': [-0.02, 0.01, 0.03],
  'index-finger-phalanx-intermediate': [-0.02, 0.01, 0.06],
  'index-finger-phalanx-distal': [-0.02, 0.01, 0.08],
  'index-finger-tip': [-0.02, 0.01, 0.1],
  'middle-finger-metacarpal': [0, 0, -0.02],
  'middle-finger-phalanx-proximal': [0, 0.01, 0.03],
  'middle-finger-phalanx-intermediate': [0, 0.01, 0.065],
  'middle-finger-phalanx-distal': [0, 0.01, 0.085],
  'middle-finger-tip': [0, 0.01, 0.105],
  'ring-finger-metacarpal': [0.02, 0, -0.02],
  'ring-finger-phalanx-proximal': [0.02, 0.01, 0.03],
  'ring-finger-phalanx-intermediate': [0.02, 0.01, 0.06],
  'ring-finger-phalanx-distal': [0.02, 0.01, 0.08],
  'ring-finger-tip': [0.02, 0.01, 0.1],
  'pinky-finger-metacarpal': [0.035, 0, -0.02],
  'pinky-finger-phalanx-proximal': [0.035, 0.01, 0.025],
  'pinky-finger-phalanx-intermediate': [0.035, 0.01, 0.05],
  'pinky-finger-phalanx-distal': [0.035, 0.01, 0.065],
  'pinky-finger-tip': [0.035, 0.01, 0.08],
};

/**
 * A hand: the joints, each a space at the wrist's pose plus the joint's own offset from it.
 *
 * The spaces are also kept the other way round, by identity, because that is the only way `getJointPose` can
 * answer: a frame is handed a space and not a name, so a joint is found by being the same object the pose was
 * asked about - which is exactly how a browser does it, since an `XRSpace` is not a value.
 */
class XRHand {
  constructor(where) {
    this._joints = new Map();
    this._bySpace = new Map();
    for (const [name, offset] of Object.entries(JOINTS)) {
      const radius = name === 'wrist' ? 0.01 : name.endsWith('-tip') ? 0.008 : 0.012;
      const space = new XRSpace(where);
      const joint = { name, space, offset, radius, hand: this };
      this._joints.set(name, joint);
      this._bySpace.set(space, joint);
    }
    this._wrist = this._joints.get('wrist');
  }

  get size() {
    return this._joints.size;
  }

  get(name) {
    const joint = this._joints.get(name);
    if (!joint) {
      throw new TypeError(`there is no joint called ${name}`);
    }
    return joint.space;
  }

  keys() {
    return this._joints.keys();
  }

  values() {
    return [...this._joints.values()].map((joint) => joint.space)[Symbol.iterator]();
  }

  entries() {
    return [...this._joints.entries()].map(([name, joint]) => [name, joint.space])[Symbol.iterator]();
  }

  forEach(callback) {
    for (const [name, joint] of this._joints) {
      callback(joint.space, name, this);
    }
  }

  /** The joint a space belongs to, or `null` if no hand of this session has one. */
  jointOf(space) {
    return this._bySpace.get(space) || null;
  }
}

/** One joint's world pose at the frame being built: the wrist's, moved along by the offset from it. */
function jointPose(joint, t) {
  const where = joint.hand._wrist.space.at(t);
  const offset = rotate([where[3], where[4], where[5], where[6]], joint.offset);
  return [
    where[0] + offset[0],
    where[1] + offset[1],
    where[2] + offset[2],
    where[3], where[4], where[5], where[6],
  ];
}

/**
 * A gamepad, in the shape the platform's own `Gamepad` is.
 *
 * The prototype is borrowed rather than invented: `wxr-webxr` reads a gamepad through `web-sys`, which asks
 * `instanceof Gamepad` before it will read anything, and an object that fails that check is an object with no
 * buttons. `GamepadButton` is the same story one level down. Both globals are in every browser that has the
 * Gamepad API at all, and if one is missing the source simply has no buttons, which is the same answer as a
 * controller with no buttons.
 */
function asPlatform(object, name) {
  const platform = globalThis[name];
  if (platform && platform.prototype) {
    Object.setPrototypeOf(object, platform.prototype);
  }
  return object;
}

/** One controller, with the `xr-standard` mapping and a motor to buzz. */
function controller(handedness, x) {
  const actuator = asPlatform({
    pulse(intensity, durationMs) {
      // The promise a pulse returns is dropped by the caller too, and a stub that resolved it with nothing
      // would be a stub that could not tell a buzz that was sent from one that was not.
      return Promise.resolve({ intensity, durationMs });
    },
    // An own property, not the platform's: `asPlatform` puts the real prototype underneath, and Chromium's
    // own `reset` throws on an object it did not make. This one is what a count of stops is read from.
    reset() {
      globalThis.__wxrHapticResets = (globalThis.__wxrHapticResets || 0) + 1;
      return Promise.resolve(true);
    },
    // The draft's waveform, which the backend wraps in an AudioBuffer: the buffer's own shape is recorded
    // rather than the samples, so a copy that dropped the rate or the length is a mismatch here.
    playPCM(sound) {
      globalThis.__wxrPcmCalls = (globalThis.__wxrPcmCalls || 0) + 1;
      globalThis.__wxrPcmChannels = sound.numberOfChannels;
      globalThis.__wxrPcmLength = sound.length;
      globalThis.__wxrPcmRate = sound.sampleRate;
      globalThis.__wxrPcmFirst = sound.getChannelData(0)[0];
      return Promise.resolve(true);
    },
  }, 'GamepadHapticActuator');
  const gamepad = asPlatform({
    id: `wxr-stub ${handedness}`,
    connected: true,
    timestamp: 0,
    mapping: 'xr-standard',
    // A pad where `xr-standard` puts one - the first pair - and no stick in the second: the core has one
    // pair of axes, so a backend that reads only the stick pair would call this controller centred.
    axes: [0.25, -0.5, 0, 0],
    // And the left controller's stick pressed down, which is button 3. The right's is not, so a mapping that
    // read the wrong index would answer neither or both rather than the one the stub gave.
    buttons: Array.from({ length: 4 }, (_, index) =>
      asPlatform(
        {
          pressed: handedness === 'left' && index === 3,
          touched: handedness === 'left' && index === 3,
          value: handedness === 'left' && index === 3 ? 1 : 0,
          bounce: 0,
        },
        'GamepadButton',
      )),
    hapticActuators: [actuator],
    vibrationActuator: undefined,
  }, 'Gamepad');
  const where = [x, EYE_HEIGHT - 0.15, -0.25, 0, 0, 0, 1];
  const gripSpace = new XRSpace(where);
  const targetRaySpace = new XRSpace(where);
  // The left hand is a three-degree-of-freedom wand whose place the runtime guessed and whose direction it
  // measured, which is the shape `emulatedPosition` is for. The right is tracked in both. The flag is on the
  // space because that is where `XRFrame.getPose` reads it when it makes the pose.
  gripSpace.emulated = handedness === 'left';
  targetRaySpace.emulated = handedness === 'left';
  return {
    handedness,
    targetRayMode: 'tracked-pointer',
    profiles: ['wxr-stub', 'generic-trigger-squeeze'],
    // The runtime draws the right controller and not the left, which is the shape the flag is for: one source
    // whose model is already in the picture and one whose model is the app's. So both answers are exercised.
    skipRendering: handedness === 'right',
    gamepad,
    // A hand and not a cursor, which is what makes this source one the skeleton can be asked about. `hand` is
    // read to answer the frame and `hand-tracking` is read to answer the feature, and they are separate
    // questions with the same object behind them.
    hand: new XRHand([x, EYE_HEIGHT - 0.15, -0.3, 0, 0, 0, 1]),
    gripSpace,
    targetRaySpace,
  };
}

class XRSession {
  constructor(mode, enabledFeatures) {
    this.mode = mode;
    this.environmentBlendMode = 'opaque';
    this.interactionMode = 'world-space';
    this.visibilityState = 'visible';
    this.enabledFeatures = enabledFeatures;
    this.renderState = { depthNear: 0.1, depthFar: 1000, baseLayer: null, layers: null };
    this.inputSources = [
      controller('left', -0.2),
      controller('right', 0.2),
    ];
    this.maxRenderLayers = 4;
    this.frameRate = 72;
    this.supportedFrameRates = new Float32Array([72, 90, 120]);
    this.onend = null;
    this.onframeratechange = null;
    this.onselect = null;
    this.onselectstart = null;
    this.onselectend = null;
    this.onsqueeze = null;
    this.onsqueezestart = null;
    this.onsqueezeend = null;
    this.oninputsourceschange = null;
    this.onvisibilitychange = null;
    this.onvisibilitymaskchange = null;
    this._ended = false;
    this._frame = null;
    this._masksSent = false;
    // Every layer this session presents, which is what `XRGPUBinding` has to know: a sub-image is only ever
    // for a layer of the session that made it.
    this._layers = new Set();
    // The names this session's anchors have been given, each pointing at where the place is. A name outlives
    // the anchor that asked for it and is what `restorePersistentAnchor` looks in, which is the one thing
    // about a persistent anchor a session has to hold.
    this._persisted = new Map();
    // The room's depth, which only a session granted `depth-sensing` has and only in the run that made a
    // binding. Left unset otherwise, and an unset `XRDepthUsage` is what a session that was never asked for
    // depth reports - which is the honest answer rather than a guess.
    if (GPU) {
      this.depthUsage = 'gpu-optimized';
      this.depthDataFormat = 'float32';
      this.depthType = 'raw';
      this.depthActive = true;
    }
  }

  pauseDepthSensing() {
    // Transitions, as the specification defines them: a session with no depth has nothing to pause, and one
    // that is already paused is not paused again. `wxr-webxr` reads `depthActive` before calling, so a
    // second pause from the smoke test proves the backend did not lean on this throw.
    if (this.depthActive === undefined) {
      throw new DOMException('this session has no depth', 'NotSupportedError');
    }
    if (this.depthActive === false) {
      throw new DOMException('depth is already paused', 'InvalidStateError');
    }
    this.depthActive = false;
  }

  resumeDepthSensing() {
    if (this.depthActive === undefined) {
      throw new DOMException('this session has no depth', 'NotSupportedError');
    }
    if (this.depthActive === true) {
      throw new DOMException('depth is already running', 'InvalidStateError');
    }
    this.depthActive = true;
  }

  /**
   * A ray to ask where the world is along, or the space's own aim when the app named none.
   *
   * The ray is copied out because a frame reads it: `getHitTestResults` below turns it into one hit, and the
   * page reads the copy off the global to check that the numbers it asked with are the ones that arrived -
   * the half of a hit test that no hit pose can show.
   */
  requestHitTestSource(options) {
    const ray = options.offsetRay ?? null;
    // One metre along the normalised direction, so the landing is arithmetic the page can repeat.
    const source = new XRHitTestSource(options.space, ray);
    globalThis.__wxrHitTestRay = ray && {
      origin: { x: ray.origin.x, y: ray.origin.y, z: ray.origin.z },
      direction: { x: ray.direction.x, y: ray.direction.y, z: ray.direction.z },
    };
    return Promise.resolve(source);
  }

  /**
   * A source that follows whichever input source carries `profile`, which is
   * `requestHitTestSourceForTransientInput`.
   *
   * No space and no ray, because each matching source aims along its own target ray. This stub has no
   * transient pointers, so it follows *every* source whose profile matches: a browser's own rule is that
   * only the sources it considers transient are candidates, and a profile is the half a page can see.
   */
  requestHitTestSourceForTransientInput(options) {
    if (!options || typeof options.profile !== 'string') {
      throw new TypeError('a transient hit test needs a profile');
    }
    // Recorded because a source cannot be read back: the profile is the half of the ask no hit pose shows.
    globalThis.__wxrTransientProfile = options.profile;
    return Promise.resolve(new XRTransientInputHitTestSource(options.profile));
  }

  requestReferenceSpace(type) {
    if (type === 'viewer') {
      return Promise.resolve(new XRReferenceSpace(type, null));
    }
    // `unbounded` is deliberately absent: it is the one kind the core can ask for that this stub settles
    // without a space, which is what gives the offset of a refused space something to be checked against.
    if (type === 'local' || type === 'local-floor' || type === 'bounded-floor') {
      const origin = type === 'local' ? [0, EYE_HEIGHT, 0, 0, 0, 0, 1] : [0, 0, 0, 0, 0, 0, 1];
      return Promise.resolve(new XRReferenceSpace(type, origin));
    }
    return Promise.reject(new DOMException(`there is no ${type} here`, 'NotSupportedError'));
  }

  updateRenderState(init) {
    // Between frames only, which is the rule the specification states in prose and the one call in here that
    // can throw it: `wxr-webxr` catches this, so a stub that refuses has a stub that proves the catch works.
    if (this._frame !== null) {
      throw new DOMException('updateRenderState during an animation frame', 'InvalidStateError');
    }
    if (init.depthNear !== undefined) {
      this.renderState.depthNear = init.depthNear;
    }
    if (init.depthFar !== undefined) {
      this.renderState.depthFar = init.depthFar;
    }
    if (init.layers !== undefined) {
      this.renderState.layers = init.layers;
    }
  }

  requestAnimationFrame(callback) {
    // The frame's own time is what the callback is given, and the frame is only ever handed to the callback
    // that asked for it: a frame in the hands of a page that did not ask for it is a frame the page can draw
    // with after the frame it was for has been handed back.
    return window.requestAnimationFrame((time) => {
      if (this._ended) {
        return;
      }
      const frame = new XRFrame(this, time);
      this._frame = frame;
      // The mask a browser reports is geometry per view, and the event is the only way to learn it - so this
      // stub sends one for each eye on the first frame, a triangle on the left and a quad on the right, and
      // never again: a mask that has not moved is not news.
      if (!this._masksSent) {
        this._masksSent = true;
        if (this.onvisibilitymaskchange) {
          this.onvisibilitymaskchange({
            index: 0,
            vertices: new Float32Array([-0.9, -0.9, 0.9, -0.9, 0.0, 0.9]),
            indices: new Uint32Array([0, 1, 2]),
          });
          this.onvisibilitymaskchange({
            index: 1,
            vertices: new Float32Array([-0.8, -0.8, 0.8, -0.8, 0.8, 0.8, -0.8, 0.8]),
            indices: new Uint32Array([0, 1, 2, 0, 2, 3]),
          });
        }
      }
      try {
        callback(time, frame);
      } finally {
        this._frame = null;
      }
      // A compositor can lose a layer's picture, and this one does once the app has drawn into it - outside the
      // frame, the way a compositor that failed to reproject reports it, so the event is queued for the poll
      // that follows rather than delivered in the middle of the frame it was about.
      if (this._drewLayer && !this._lostPicture) {
        this._lostPicture = true;
        const layer = [...this._layers].find((l) => l instanceof XRCompositionLayer);
        if (layer) {
          layer.losePicture();
        }
      }
    });
  }

  cancelAnimationFrame(handle) {
    window.cancelAnimationFrame(handle);
  }

  updateTargetFrameRate(rate) {
    // The request count is what tells the page whether a value that is not a number of hertz ever reached the
    // display: the backend is expected to drop those before the call, and a stub that counted only accepted
    // rates could not tell a dropped request from one that arrived and was refused.
    globalThis.__wxrFrameRateRequests = (globalThis.__wxrFrameRateRequests || 0) + 1;
    if (this._ended) {
      return Promise.reject(new DOMException('the session has ended', 'InvalidStateError'));
    }
    if (!this.supportedFrameRates.includes(rate)) {
      return Promise.reject(
        new DOMException(`${rate} is not a rate this display offers`, 'TypeError'),
      );
    }
    this.frameRate = rate;
    globalThis.__wxrFrameRate = rate;
    // A page hears a rate it did not ask for, and hears that an asked-for one landed, through this event
    // alone - so an accepted request fires it, the way the specification's "the session's frame rate
    // changes" step does.
    if (this.onframeratechange) {
      this.onframeratechange(new Event('frameratechange'));
    }
    return Promise.resolve();
  }

  /**
   * The names this session is keeping, which is `persistentAnchors`: the keys of the map
   * `restorePersistentAnchor` looks in.
   */
  get persistentAnchors() {
    return Array.from(this._persisted.keys());
  }

  /**
   * Make a new handle for a place this session named earlier, which is `restorePersistentAnchor`.
   *
   * Two throws and one rejection, all in prose: `InvalidStateError` for an ended session,
   * `NotSupportedError` without the `anchors` feature, and `NotFoundError` for a name the session does not
   * have. The rejection is counted because that is the half the backend can only read - a caller that never
   * awaits the promise would leave the page unable to say whether the request was ever answered.
   */
  restorePersistentAnchor(uuid) {
    if (this._ended) {
      throw new DOMException('the session has ended', 'InvalidStateError');
    }
    if (!this.enabledFeatures.includes('anchors')) {
      throw new DOMException('the session was not made with anchors', 'NotSupportedError');
    }
    const world = this._persisted.get(uuid);
    if (world === undefined) {
      globalThis.__wxrPersistentRejections = (globalThis.__wxrPersistentRejections || 0) + 1;
      return Promise.reject(new DOMException(`there is no anchor named ${uuid}`, 'NotFoundError'));
    }
    globalThis.__wxrAnchorsRestored = (globalThis.__wxrAnchorsRestored || 0) + 1;
    return Promise.resolve(new XRAnchor(this, world));
  }

  /** Forget a name for good, which is `deletePersistentAnchor`: same throws, same `NotFoundError`. */
  deletePersistentAnchor(uuid) {
    if (this._ended) {
      throw new DOMException('the session has ended', 'InvalidStateError');
    }
    if (!this.enabledFeatures.includes('anchors')) {
      throw new DOMException('the session was not made with anchors', 'NotSupportedError');
    }
    if (!this._persisted.delete(uuid)) {
      globalThis.__wxrPersistentRejections = (globalThis.__wxrPersistentRejections || 0) + 1;
      return Promise.reject(new DOMException(`there is no anchor named ${uuid}`, 'NotFoundError'));
    }
    globalThis.__wxrPersistentNamesDeleted = (globalThis.__wxrPersistentNamesDeleted || 0) + 1;
    return Promise.resolve();
  }

  end() {
    if (this._ended) {
      return Promise.resolve();
    }
    this._ended = true;
    this.visibilityState = 'hidden';
    if (this.onend) {
      this.onend(new Event('end'));
    }
    return Promise.resolve();
  }
}

/**
 * Throw unless `frame` is the active one, as every frame method in the specification does.
 *
 * Without this a backend that asks from outside the callback would look like one that works.
 */
function requireActive(frame) {
  if (!frame.active) {
    throw new DOMException('the frame is not active', 'InvalidStateError');
  }
}

/**
 * The same rule for a binding, which takes no frame: it answers only inside an animation callback, because
 * the texture and viewport it hands over are invalid afterwards.
 */
function requireActiveFrame(session) {
  if (session._frame === null) {
    throw new DOMException('the session is not inside an animation callback', 'InvalidStateError');
  }
}

class XRFrame {
  constructor(session, time) {
    this.session = session;
    this.time = time;
    // When the picture is meant to be on the display, which is not when the callback ran: the page reads it
    // to sample the scene for the moment it will be seen. A constant here so a run can tell the two apart.
    this.predictedDisplayTime = 12345.5;
  }

  /** Whether this is still the frame the browser is inside, i.e. its callback has not returned. */
  get active() {
    return this.session._frame === this;
  }

  /** The head, measured from whatever space was asked. */
  getViewerPose(space) {
    requireActive(this);
    const near = this.session.renderState.depthNear;
    const far = this.session.renderState.depthFar;
    return new XRViewerPose(relative(headAt(this.time), space.at(this.time)), near, far);
  }

  /**
   * Make an anchor at `transform` in `space`, which is the one frame method that hands back a promise.
   *
   * Two throws, both stated in prose: an inactive frame, and a session that was not made with `anchors`.
   */
  createAnchor(transform, space) {
    requireActive(this);
    if (!this.session.enabledFeatures.includes('anchors')) {
      throw new DOMException('the session was not made with anchors', 'NotSupportedError');
    }
    const local = [
      transform.position.x,
      transform.position.y,
      transform.position.z,
      transform.orientation.x,
      transform.orientation.y,
      transform.orientation.z,
      transform.orientation.w,
    ];
    const anchor = new XRAnchor(this.session, compose(space.at(this.time), local));
    globalThis.__wxrAnchorsMade = (globalThis.__wxrAnchorsMade || 0) + 1;
    return Promise.resolve(anchor);
  }

  /**
   * Where the source's ray met the room, which in an empty room is a metre along the ray.
   *
   * One result rather than none, so that a page can tell a source that answered from one whose promise has
   * not landed: the ray's numbers decide the place, which is what the page has to check them against. A
   * cancelled source reports nothing, which is what `XRHitTestSource.cancel` means.
   */
  getHitTestResults(source) {
    requireActive(this);
    if (!source || source.cancelled || !source.ray) {
      return [];
    }
    const ray = source.ray;
    const local = [
      ray.origin.x + ray.direction.x,
      ray.origin.y + ray.direction.y,
      ray.origin.z + ray.direction.z,
      0, 0, 0, 1,
    ];
    const where = compose(source.space.at(this.time), local);
    return [new XRHitTestResult(where, this.time)];
  }

  /**
   * Where each matching source's own aim met the room, one group per source - `getHitTestResultsForTransientInput`.
   *
   * The same empty-room arithmetic as a ray's, done with each source's target ray instead of one the app
   * described: one metre along its own `-Z`, which is where the ray goes. A count of calls is recorded,
   * because an empty answer means two different things - a source that has not arrived yet, and a profile
   * nothing carries - and only one of them is worth waiting for.
   */
  getHitTestResultsForTransientInput(source) {
    requireActive(this);
    globalThis.__wxrTransientCalls = (globalThis.__wxrTransientCalls || 0) + 1;
    if (!source || source.cancelled || !source.profile) {
      return [];
    }
    const results = [];
    for (const input of this.session.inputSources) {
      if (!input.profiles.includes(source.profile)) {
        continue;
      }
      const at = input.targetRaySpace.at(this.time);
      const forward = rotate([at[3], at[4], at[5], at[6]], [0, 0, -1]);
      const where = [
        at[0] + forward[0],
        at[1] + forward[1],
        at[2] + forward[2],
        0, 0, 0, 1,
      ];
      results.push(new XRTransientInputHitTestResult(input, [new XRHitTestResult(where, this.time)]));
    }
    return results;
  }

  /** Anything else: an input source's space, or a hand's joint, measured from the space it was asked in. */
  getPose(space, baseSpace) {
    requireActive(this);
    if (!space || !baseSpace) {
      return null;
    }
    const where = space.at(this.time);
    return where === null
      ? null
      : new XRPose(relative(where, baseSpace.at(this.time)), space.emulated === true);
  }

  getJointPose(space, baseSpace) {
    requireActive(this);
    const joint = this.session._jointOf(space);
    if (!joint) {
      return null;
    }
    const where = jointPose(joint, this.time);
    return new XRJointPose(relative(where, baseSpace.at(this.time)), joint.radius);
  }

  /**
   * Many poses at once, which is what a skeleton is asked for rather than twenty-five questions.
   *
   * The matrices go into the array at sixteen floats each, column-major, which is `XRRigidTransform.matrix`'s
   * layout - and the only layout a caller can have been written against, since a filled array is numbers and
   * nothing else. The answer is `false` when any one space had no pose, and the array is left with what could
   * be answered: a hand with three joints tracked is a hand whose array holds three matrices, and a caller
   * that reads all twenty-five has to be able to tell which were not there.
   */
  fillPoses(spaces, baseSpace, poses) {
    requireActive(this);
    if (!spaces || !baseSpace || !poses) {
      throw new TypeError('fillPoses wants spaces, a base space and somewhere to put the matrices');
    }
    const origin = baseSpace.at(this.time);
    let filled = true;
    for (let index = 0; index < spaces.length; index++) {
      const space = spaces[index];
      const joint = space ? this.session._jointOf(space) : null;
      const where = space ? (joint ? jointPose(joint, this.time) : space.at(this.time)) : null;
      if (where === null || where === undefined) {
        filled = false;
        continue;
      }
      poses.set(matrixOf(relative(where, origin)), index * 16);
    }
    return filled;
  }

  /** The same question about the joints' radii, which is the other half of a hand in one call each. */
  fillJointRadii(jointSpaces, radii) {
    requireActive(this);
    if (!jointSpaces || !radii) {
      throw new TypeError('fillJointRadii wants joint spaces and somewhere to put the radii');
    }
    let filled = true;
    for (let index = 0; index < jointSpaces.length; index++) {
      const joint = this.session._jointOf(jointSpaces[index]);
      if (!joint) {
        filled = false;
        continue;
      }
      radii[index] = joint.radius;
    }
    return filled;
  }
}

class XRSystem {
  isSessionSupported(mode) {
    // `inline` is real and `immersive-vr` is what this stub is for. `immersive-ar` exists only with `?gpu`,
    // because an AR session is the one that asks for `depth-sensing` and this stub's depth is a measurement
    // the binding makes: an AR session with no binding is one with nothing to measure the room with.
    return Promise.resolve(
      mode === 'inline' || mode === 'immersive-vr' || (GPU && mode === 'immersive-ar'),
    );
  }

  requestSession(mode, options = {}) {
    if (mode !== 'inline' && mode !== 'immersive-vr' && !(GPU && mode === 'immersive-ar')) {
      return Promise.reject(new DOMException('the specified session configuration is not supported', 'NotSupportedError'));
    }
    // What was asked for and is here, which is the answer `enabledFeatures` has to be: a session that claims a
    // feature it was never granted is a session whose `Features` bit is a lie.
    const wanted = [...(options.requiredFeatures || []), ...(options.optionalFeatures || [])];
    const granted = wanted.filter((feature) => STUB_FEATURES.includes(feature));
    const missing = (options.requiredFeatures || []).filter((feature) => !granted.includes(feature));
    if (missing.length) {
      return Promise.reject(new DOMException(`the runtime does not grant ${missing.join(', ')}`, 'NotSupportedError'));
    }
    // The room's depth here is raw, so a page that asked for it smoothed asked for a thing this stub does not
    // have. Rejecting says the request was heard and misses, which is a different failure from a page that
    // never asked at all and gets `depthType` reported anyway.
    if (mode === 'immersive-ar') {
      const asked = options.depthSensing && options.depthSensing.depthTypeRequest;
      if (!asked || !asked.includes('raw')) {
        return Promise.reject(new DOMException('this stub measures raw depth and the page did not ask for it', 'NotSupportedError'));
      }
    }
    return Promise.resolve(new XRSession(mode, granted));
  }
}

/**
 * What this stub can honour, which is what it puts in `enabledFeatures`.
 *
 * `webgpu` and `depth-sensing` are here only when the page asked for `?gpu`, and they are only ever granted to
 * a session that asked for them - `requestSession` below grants the intersection. Without the binding there is
 * no texture to hand over, and a session granted `webgpu` without one is a session whose `images()` promises a
 * picture the compositor will never show, which is the one thing this backend's `ImageMeta` exists to refuse to
 * do. With it, both are real: the binding makes the texture and `getDepthInformation` measures it.
 */
const STUB_FEATURES = [
  'local-floor',
  'bounded-floor',
  'hand-tracking',
  'layers',
  'anchors',
  'hit-test',
  ...(GPU ? ['webgpu', 'depth-sensing'] : []),
];

/**
 * What the stub's projection layer hands over: one texture, one array layer per eye, as a stereo one is.
 *
 * The size is invented rather than measured, because there is no display behind this - but it is a plausible
 * per-eye size, and what the assertions are about is the *shape* of what comes back: the extent, the format,
 * the layer count, the viewport and the array layer, which is everything `image_meta` and `View::layer` read.
 */
const FRAME = { width: 1280, height: 1440, layers: 2 };
/** The one colour format this stub makes a layer in, which is one every device has. */
const COLOR_FORMAT = 'bgra8unorm';
/** The depth format `wxr-webxr` asks for by name, and the only one it will take back. */
const DEPTH_FORMAT = 'depth32float';
/** What the room's depth is in when it is measured rather than drawn into: WebXR's `float32` is `r32float`. */
const MEASURED_FORMAT = 'r32float';

/**
 * The texture usages the specification fixes the numbers of.
 *
 * Named here because `GPUTextureUsage` is a namespace object rather than a value and is not on every page, and
 * because the numbers are the specification's and do not move: a page that cannot see the namespace still wants
 * the same bits.
 */
const USAGE = typeof GPUTextureUsage === 'undefined'
  ? { RENDER_ATTACHMENT: 0x10, TEXTURE_BINDING: 0x04 }
  : GPUTextureUsage;


/**
 * The joint a `getJointPose` was asked about.
 *
 * `XRHand.get` hands back the space, so the only thing that ties a pose to a joint is that they are the same
 * object - which is how a browser does it too, since an `XRSpace` is not a value.
 */
XRSession.prototype._jointOf = function (space) {
  for (const source of this.inputSources) {
    if (!source.hand) {
      continue;
    }
    const joint = source.hand.jointOf(space);
    if (joint) {
      return joint;
    }
  }
  return null;
};

/**
 * The sub-image one view draws into, and the whole of the image path's shape.
 *
 * One texture for both eyes and a viewport the size of it, with the eye told apart by an array layer. That is
 * what a stereo projection layer *is*, and it is what `XRSubImage.viewport` means: a sub-rectangle of the layer
 * it belongs to, not of the texture - so two eyes have two viewports that happen to be the same rectangle of
 * two different layers, which is `View::viewport` and `View::layer` as the core has them.
 */
class XRGPUSubImage {
  constructor(layer, eye) {
    this._layer = layer;
    this._index = eye === 'left' ? 0 : 1;
    // `[SameObject]` in the specification, so one and the same every time it is read.
    this.viewport = { x: 0, y: 0, width: FRAME.width, height: FRAME.height };
  }

  get colorTexture() {
    return this._layer.color;
  }

  get depthStencilTexture() {
    return this._layer.depth;
  }

  // Nothing here hands one of these over, and `null` is the answer a browser with no motion vectors gives.
  get motionVectorTexture() {
    return null;
  }

  getViewDescriptor() {
    return {
      format: this._layer.format,
      dimension: '2d',
      baseMipLevel: 0,
      mipLevelCount: 1,
      // How the eye is said, and the one number this whole object is for.
      baseArrayLayer: this._index,
      arrayLayerCount: 1,
    };
  }
}

/**
 * A projection layer, and the textures behind it.
 *
 * Made through the device the page handed the binding, so the textures are the browser's and belong to the same
 * device the page's renderer has - which is the whole of what `wxr-webxr`'s importer requires to wrap one. A
 * stub that invented a texture object instead would be a stub that describes a picture the renderer then cannot
 * draw into, which is the failure this backend's `ImageMeta` exists to refuse.
 */
class XRProjectionLayer {
  constructor(binding, format, depthFormat, usage) {
    this.format = format;
    this.depthFormat = depthFormat;
    this.color = frameTexture(binding.device, format, FRAME.layers, usage);
    this.depth = depthFormat ? frameTexture(binding.device, depthFormat, FRAME.layers, usage) : null;
    // The room's depth, and not this layer's: the layer's is a buffer the app draws into, while the measured
    // one is a texture the runtime fills and takes back at the end of the frame. One layer per eye, and
    // sampled rather than rendered into, because it is read and never drawn.
    this.measured = [0, 1].map(() =>
      frameTexture(binding.device, MEASURED_FORMAT, 1, USAGE.TEXTURE_BINDING));
    this.fixedFoveation = 0;
  }

  // This compositor does read the depth the app draws into the layer - the answer a runtime that lets a
  // renderer occlude with its own picture gives. A `true` here would be a runtime reprojecting with depth it
  // measured itself, and the backend says so in the log rather than in a frame.
  get ignoreDepthValues() {
    return false;
  }
}

/** One texture of the frame's size, in the format and usage a layer asked for. */
function frameTexture(device, format, layers, usage, width = FRAME.width, height = FRAME.height) {
  return device.createTexture({
    size: [width, height, layers],
    format,
    usage,
    dimension: '2d',
  });
}

/**
 * A picture the compositor places, which is every layer that is not the projection one.
 *
 * The specification gives each shape its own class over one base class, and the attributes are the whole of
 * what `wxr-webxr` sets: a plain object would take every assignment and prove nothing, so the fields are
 * declared here and read back by the run. A cube's `orientation` is a point rather than a transform because
 * the specification places a cube around the viewer and gives it no position to set.
 */
class XRCompositionLayer {
  constructor(binding, init, kind, faces) {
    this._binding = binding;
    this.kind = kind;
    this.session = binding.session;
    this.space = init.space;
    this.layout = init.layout === undefined ? 'mono' : init.layout;
    this.blendTextureSourceAlpha = false;
    this.opacity = 1;
    this.mipLevels = 1;
    this.needsRedraw = true;
    this.destroyed = false;
    this.transform = rigid([0, 0, 0, 0, 0, 0, 1]);
    this.orientation = { x: 0, y: 0, z: 0, w: 1 };
    this.width = 0;
    this.height = 0;
    this.radius = 0;
    this.centralAngle = 0;
    this.aspectRatio = 1;
    this.centralHorizontalAngle = 0;
    this.upperVerticalAngle = 0;
    this.lowerVerticalAngle = 0;
    this._width = init.viewPixelWidth;
    this._height = init.viewPixelHeight;
    this._faces = faces;
    this._format = init.colorFormat === undefined ? COLOR_FORMAT : init.colorFormat;
    this._usage = init.textureUsage === undefined ? USAGE.RENDER_ATTACHMENT : init.textureUsage;
    this._color = null;
  }

  /** The textures, made on first ask: one per face for a cube and one otherwise. */
  get colorTextures() {
    if (this._color === null) {
      this._color = frameTexture(
        this._binding.device, this._format, this._faces, this._usage, this._width, this._height);
    }
    return [this._color];
  }

  destroy() {
    this.destroyed = true;
    this.session._layers.delete(this);
  }

  /**
   * The compositor losing the picture it had, which it reports by asking for the layer again.
   *
   * Both halves are the specification's: `needsRedraw` says it, and the `redraw` event is how an app that is
   * not polling hears it. Only a non-projection layer has one, which is why this lives here.
   */
  losePicture() {
    this.needsRedraw = true;
    if (typeof this.onredraw === 'function') {
      this.onredraw(new Event('redraw'));
    }
  }
}

class XRQuadLayer extends XRCompositionLayer {}
class XRCylinderLayer extends XRCompositionLayer {}
class XREquirectLayer extends XRCompositionLayer {}
class XRCubeLayer extends XRCompositionLayer {}

/** The sub-image of a non-projection layer: the whole of its texture, and the first face of a cube. */
class XRLayerSubImage {
  constructor(layer) {
    this._layer = layer;
    this._texture = layer.colorTextures[0];
    this.viewport = { x: 0, y: 0, width: layer._width, height: layer._height };
  }

  get colorTexture() { return this._texture; }
  get depthStencilTexture() { return null; }
  get motionVectorTexture() { return null; }

  getViewDescriptor() {
    return {
      format: this._layer._format,
      dimension: '2d',
      baseMipLevel: 0,
      mipLevelCount: 1,
      baseArrayLayer: 0,
      arrayLayerCount: 1,
    };
  }
}

/**
 * `XRGPUBinding`, and everything about a session that has a picture.
 *
 * This replaces the browser's own when `?gpu` is asked for, and it has to: Chromium ships one behind
 * `--enable-features=WebXRWebGPUBinding`, and its constructor validates the session against the browser's own -
 * so a stub session handed to it is a `TypeError`, and a binding that never exists is a session with no images.
 * A page that asked for the stub gets the stub, all the way down.
 */
class XRGPUBinding {
  constructor(session, device) {
    if (!(session instanceof XRSession) || !device || typeof device.createTexture !== 'function') {
      throw new DOMException(
        'this binding needs a session of its own and a WebGPU device',
        'InvalidStateError',
      );
    }
    this.session = session;
    this.device = device;
  }

  get nativeProjectionScaleFactor() {
    return 1;
  }

  /** Whether the session was configured for depth, which is the same question `getDepthInformation` asks. */
  get usesDepthValues() {
    return this.session.enabledFeatures.includes('depth-sensing');
  }

  getPreferredColorFormat() {
    return COLOR_FORMAT;
  }

  createProjectionLayer(init = {}) {
    const format = init.colorFormat || COLOR_FORMAT;
    if (format !== COLOR_FORMAT) {
      throw new DOMException(`this stub makes ${COLOR_FORMAT} and no other`, 'NotSupportedError');
    }
    if (init.depthStencilFormat !== undefined && init.depthStencilFormat !== null
      && init.depthStencilFormat !== DEPTH_FORMAT) {
      throw new DOMException(`this stub makes ${DEPTH_FORMAT} depth and no other`, 'NotSupportedError');
    }
    if (this.session._ended) {
      throw new DOMException('the session has ended', 'InvalidStateError');
    }
    // The dictionary's own default, spelled out: `XRGPUProjectionLayerInit.textureUsage` is `RENDER_ATTACHMENT`,
    // and a caller that set it gets what it asked for. `wxr-webxr` leaves it alone.
    const usage = init.textureUsage === undefined ? USAGE.RENDER_ATTACHMENT : init.textureUsage;
    const layer = new XRProjectionLayer(this, format, init.depthStencilFormat || null, usage);
    this.session._layers.add(layer);
    return layer;
  }

  getViewSubImage(layer, view) {
    requireActiveFrame(this.session);
    if (!(layer instanceof XRProjectionLayer) || !this.session._layers.has(layer)) {
      throw new DOMException("that is not this session's projection layer", 'InvalidStateError');
    }
    if (!view || (view.eye !== 'left' && view.eye !== 'right')) {
      throw new DOMException('that is not a view of this frame', 'InvalidStateError');
    }
    return new XRGPUSubImage(layer, view.eye);
  }

  /**
   * The checks every non-projection layer runs, before one is made.
   *
   * They are the specification's, and they are here rather than only in the backend because this is the
   * browser in the run: a backend that skipped its own check would still be refused here, and the answer a
   * page sees would be the same. The space is checked by its kind, which is the stub's own record of what
   * `requestReferenceSpace` was asked for.
   */
  _validate(init, kind) {
    if (this.session._ended) {
      throw new DOMException('the session has ended', 'InvalidStateError');
    }
    if (!this.session.enabledFeatures.includes('layers')) {
      throw new DOMException('the session was not granted layers', 'NotSupportedError');
    }
    if (init.layout === 'default') {
      throw new TypeError('a layer cannot have the default layout');
    }
    if (kind === 'cube' && init.layout !== undefined
      && init.layout !== 'mono' && init.layout !== 'stereo') {
      throw new TypeError(`a cube layer has no ${init.layout} layout`);
    }
    if ((kind === 'cube' || kind === 'equirect')
      && init.space instanceof XRReferenceSpace && init.space._type === 'viewer') {
      throw new TypeError(`an ${kind} layer cannot live in a viewer space`);
    }
    if (kind === 'cube' && init.viewPixelWidth !== init.viewPixelHeight) {
      throw new TypeError(
        `a cube's faces are square, where ${init.viewPixelWidth}x${init.viewPixelHeight} is not`);
    }
  }

  /** Keep a layer the way the specification does: this session's, and in the run's record. */
  _remember(layer) {
    this.session._layers.add(layer);
    globalThis.__wxrLayerSaid.push(layer);
    return layer;
  }

  createQuadLayer(init = {}) {
    this._validate(init, 'quad');
    const layer = new XRQuadLayer(this, init, 'quad', 1);
    layer.width = init.width === undefined ? 1 : init.width;
    layer.height = init.height === undefined ? 1 : init.height;
    return this._remember(layer);
  }

  createCylinderLayer(init = {}) {
    this._validate(init, 'cylinder');
    const layer = new XRCylinderLayer(this, init, 'cylinder', 1);
    layer.radius = init.radius === undefined ? 2 : init.radius;
    layer.centralAngle = init.centralAngle === undefined ? Math.PI / 3 : init.centralAngle;
    layer.aspectRatio = init.aspectRatio === undefined ? 1 : init.aspectRatio;
    return this._remember(layer);
  }

  createEquirectLayer(init = {}) {
    this._validate(init, 'equirect');
    const layer = new XREquirectLayer(this, init, 'equirect', 1);
    layer.radius = init.radius === undefined ? 2 : init.radius;
    layer.centralHorizontalAngle = init.centralHorizontalAngle === undefined
      ? Math.PI : init.centralHorizontalAngle;
    layer.upperVerticalAngle = init.upperVerticalAngle === undefined
      ? Math.PI / 2 : init.upperVerticalAngle;
    layer.lowerVerticalAngle = init.lowerVerticalAngle === undefined
      ? -Math.PI / 2 : init.lowerVerticalAngle;
    return this._remember(layer);
  }

  createCubeLayer(init = {}) {
    this._validate(init, 'cube');
    const layer = new XRCubeLayer(this, init, 'cube', 6);
    if (init.orientation !== undefined && init.orientation !== null) {
      layer.orientation = init.orientation;
    }
    return this._remember(layer);
  }

  /**
   * One eye's (or a mono layer's) sub-image.
   *
   * `eye` is `"none"` for the core, which draws a layer once rather than per eye: a stereo layout would make
   * `"none"` a `TypeError`, and this backend only ever asks for a mono one.
   */
  getSubImage(layer, frame, eye) {
    requireActiveFrame(this.session);
    if (!(layer instanceof XRCompositionLayer) || !this.session._layers.has(layer)) {
      throw new DOMException("that is not this session's layer", 'InvalidStateError');
    }
    if (layer.session !== this.session || layer.destroyed) {
      throw new DOMException('that layer is not one this session can draw', 'InvalidStateError');
    }
    if (!Array.isArray(this.session.renderState.layers)
      || !this.session.renderState.layers.includes(layer)) {
      throw new TypeError('that layer is not in this session\'s render state');
    }
    if (layer.layout !== 'mono' && eye === 'none') {
      throw new TypeError(`a ${layer.layout} layer has no single sub-image`);
    }
    // The app has a picture to draw into, so the layer no longer needs one: this is the moment the compositor
    // starts showing what is drawn, and `needsRedraw` going back to true is the only way it can complain.
    layer.needsRedraw = false;
    this.session._drewLayer = true;
    return new XRLayerSubImage(layer);
  }

  /**
   * The room's depth, which is a measurement rather than a buffer.
   *
   * It refuses - and `Session::depth` answers `None` - unless the session was configured for GPU depth, which
   * is what the specification says and the only thing that makes a `None` in a session that never asked mean
   * something. `rawValueToMeters` is `1` because `float32` is metres already; a `luminance-alpha` depth would
   * have a scale here, and that is the whole of what this number is for.
   */
  getDepthInformation(view) {
    requireActiveFrame(this.session);
    if (!this.usesDepthValues || !view || (view.eye !== 'left' && view.eye !== 'right')) {
      throw new DOMException('this session is not configured for GPU depth', 'InvalidStateError');
    }
    const layer = [...this.session._layers][0];
    if (!layer) {
      throw new DOMException('this session has no projection layer', 'InvalidStateError');
    }
    return {
      texture: layer.measured[view.eye === 'left' ? 0 : 1],
      width: FRAME.width,
      height: FRAME.height,
      rawValueToMeters: 1,
      // Nothing in this stub moves the depth, so it is where the view already is.
      normDepthBufferFromNormView: rigid([0, 0, 0, 0, 0, 0, 1]),
      transform: rigid([0, 0, 0, 0, 0, 0, 1]),
      projectionMatrix: projection(FOV[0], FOV[1], FOV[2], FOV[3], 0.1, 1000),
      getViewDescriptor: () => ({
        baseArrayLayer: view.eye === 'left' ? 0 : 1,
        mipLevelCount: 1,
        arrayLayerCount: 1,
      }),
    };
  }
}

if (GPU) {
  // Over the browser's own, for the reason in `XRGPUBinding`'s documentation above. Without `?gpu` this is
  // left alone, so a page that did not ask keeps whatever the browser really has.
  Object.defineProperty(globalThis, 'XRGPUBinding', {
    value: XRGPUBinding,
    configurable: true,
    writable: true,
  });
}

// The ray type belongs to the hit-test module, which this browser does not have at all - so a stub that
// grants `hit-test` has to provide it, and only where it is missing.
if (!globalThis.XRRay) {
  Object.defineProperty(globalThis, 'XRRay', {
    value: XRRay,
    configurable: true,
    writable: true,
  });
}

Object.defineProperty(navigator, 'xr', {
  value: new XRSystem(),
  configurable: true,
});
