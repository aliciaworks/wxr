// Synthetic binding test. No browser, graphics device or XR runtime required.
const path = require("node:path");
const { check } = require(path.resolve(process.env.CARGO_TARGET_DIR, "js/frame_sampler.js"));

const transform = x => ({
    position: { x, y: 1.6, z: -1 },
    orientation: { x: 0, y: 0, z: 0, w: 1 },
});
const views = ["left", "right"].map((eye, i) => ({
    eye,
    projectionMatrix: new Float32Array([1,0,0,0, 0,1,0,0, i ? -0.1 : 0.1,0,-1,-1, 0,0,-0.1,0]),
    transform: transform(i ? 0.032 : -0.032),
}));
const inputSources = ["left", "right"].map((handedness, i) => ({
    handedness,
    targetRayMode: "tracked-pointer",
    gripSpace: i ? null : { transform: transform(-0.3) },
    targetRaySpace: { transform: transform(-0.25) },
    gamepad: {
        mapping: i ? "" : "xr-standard",
        axes: [0, 0, 0.25, -0.5],
        buttons: [{ value: 0.75, pressed: true }, { value: 0.25, pressed: false }],
        hapticActuators: i ? [] : [{ pulse(strength, ms) {
            if (strength !== 1 || ms !== 20) throw Error("invalid pulse");
            return Promise.resolve(true);
        } }],
    },
}));
let tick = 0;
const frame = {
    session: { inputSources },
    getPose(space) { return space; },
    getViewerPose() {
        ++tick;
        if (tick === 2) inputSources.reverse();
        if (tick === 3) return null;
        if (tick === 4) views[1].projectionMatrix[0] = NaN;
        return { views, transform: transform(0) };
    },
};
const layer = {
    getViewport({eye}) { return {x: eye === "left" ? 0 : 200, y: 0, width: 200, height: 200}; },
};
check(frame, {}, layer);
console.log("Frame sampler fixture passed");
