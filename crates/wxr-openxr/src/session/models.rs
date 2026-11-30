//! The model a runtime ships for a device it can see, which is `XR_FB_render_model`.
//!
//! A controller is a shape before it is buttons. An app that draws a stand-in box draws the wrong thing, and
//! one that ships a model for every controller ships a model for every runtime's revision of it. This
//! extension is the runtime's answer: it enumerates the paths it has a model for, and hands over each model
//! as the binary glTF (a `.glb`) it uses for the device at that path. It is a capability of the *backend*
//! rather than of the core, because a `.glb` is bytes a renderer loads and the core carries no model type to
//! put them in.
//!
//! The order is the extension's, not this file's: paths are enumerated before properties are asked for, and a
//! runtime refuses properties for a path it did not just enumerate. [`OpenXrSession::render_model`] does the
//! enumeration itself for that reason, so a caller holding a path from
//! [`OpenXrSession::render_model_paths`] and one holding the specification's fixed
//! `/model_fb/controller/left` are both answered.
//!
//! A runtime without the extension is `Unsupported`, not an empty list: the app asked for a model and there
//! is no way to give it one, which is a different fact from a runtime that has the extension and no model for
//! the device plugged in right now.

use super::*;

/// One device's render model: the runtime's name for it, and the glTF it ships.
///
/// The bytes are a GLB, as `XR_FB_render_model` defines them: glTF 2.0 in its binary container, in one of the
/// two support subsets the extension names. This backend asks for both subsets, so a runtime hands over the
/// best model it has; a renderer that loads glTF 2.0 loads either. The extension permits textures in the
/// `KHR_texture_basisu` form (KTX2), so the loader has to expect them.
#[derive(Clone, Debug)]
pub struct RenderModel {
    /// The runtime's name for the model, as `XrRenderModelPropertiesFB::modelName` gives it.
    pub name: String,
    /// The vendor the runtime attributes the model to.
    pub vendor_id: u32,
    /// The extension's opaque identity for the model, which it says is stable across instances and installs.
    /// A cache is keyed by this and the version together; the number itself is the runtime's to interpret.
    pub key: u64,
    /// The model's version, which changes when the model does - the extension's answer to "is my cached copy
    /// still right?".
    pub version: u32,
    /// The binary glTF.
    pub glb: Vec<u8>,
}

impl OpenXrSession {
    /// The paths this runtime has a render model for, which is `xrEnumerateRenderModelPathsFB`.
    ///
    /// The strings are the runtime's own: `/model_fb/controller/left`, `/model_fb/controller/right`, and the
    /// keyboard's two when one is tracked. They are not input-source paths - a render model is a shape, not a
    /// hand - and a runtime may add paths this backend has never heard of, which is why they are returned as
    /// strings rather than as an enum.
    pub fn render_model_paths(&self) -> Result<Vec<String>, wxr::Error> {
        let mut paths = Vec::new();
        self.render_model_paths_impl(&mut paths)?;
        Ok(paths)
    }

    /// The model at one of those paths, properties and bytes together.
    ///
    /// `path` is a string from [`Self::render_model_paths`], or the extension's fixed spelling for one -
    /// `/model_fb/controller/left`, say. The enumeration is repeated here because the runtime requires it
    /// before properties, and a caller should not have to know that. A device that is not connected is
    /// `Rejected`, and the extension's own advice is to try again later.
    ///
    /// `xrLoadRenderModelFB` may be slow - the specification says so - and a frame thread should not be the
    /// one that waits for it. The first call asks for the size and the second fills a buffer this backend
    /// owns; both are the extension's two-call convention, not an extra round trip the app pays for.
    pub fn render_model(&self, path: &str) -> Result<RenderModel, wxr::Error> {
        // The extension's order: properties are only valid for a path the runtime has just enumerated.
        self.render_model_paths_impl(&mut Vec::new())?;
        let table = self.render_model_table()?;
        let raw = self.instance.string_to_path(path).map_err(|error| {
            wxr::Error::Rejected(
                format!("{path:?} is not a path this runtime knows: {error:?}").into(),
            )
        })?;

        // Both subsets, because this backend does not parse the model: the app's loader does, and a renderer
        // that takes glTF 2.0 takes either. A runtime with only the simpler one answers with that one, which
        // is the point of asking for both.
        let mut request = openxr_sys::RenderModelCapabilitiesRequestFB {
            ty: openxr_sys::StructureType::RENDER_MODEL_CAPABILITIES_REQUEST_FB,
            next: std::ptr::null_mut(),
            flags: openxr_sys::RenderModelFlagsFB::SUPPORTS_GLTF_2_0_SUBSET_1
                | openxr_sys::RenderModelFlagsFB::SUPPORTS_GLTF_2_0_SUBSET_2,
        };
        let mut properties = openxr_sys::RenderModelPropertiesFB {
            ty: openxr_sys::StructureType::RENDER_MODEL_PROPERTIES_FB,
            next: (&mut request as *mut openxr_sys::RenderModelCapabilitiesRequestFB).cast(),
            vendor_id: 0,
            model_name: [0; openxr_sys::MAX_RENDER_MODEL_NAME_SIZE_FB],
            model_key: openxr_sys::RenderModelKeyFB::NULL,
            model_version: 0,
            flags: openxr_sys::RenderModelFlagsFB::EMPTY,
        };
        // SAFETY: the session is live, `raw` is a path this instance knows, and `properties` outlives the
        // call with its capability request linked into the chain the runtime writes through.
        let result = unsafe {
            (table.get_render_model_properties)(self.session.as_raw(), raw, &mut properties)
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(model_error("read a render model's properties", result));
        }

        // The name is a fixed buffer the runtime fills and pads with NULs; the extension says it is a
        // NUL-terminated string. It is a label, so a name that is not UTF-8 is replaced rather than an error.
        // SAFETY: `model_name` is a NUL-terminated string after a successful properties call.
        let name = unsafe { std::ffi::CStr::from_ptr(properties.model_name.as_ptr()) }
            .to_string_lossy()
            .into_owned();

        let info = openxr_sys::RenderModelLoadInfoFB {
            ty: openxr_sys::StructureType::RENDER_MODEL_LOAD_INFO_FB,
            next: std::ptr::null_mut(),
            model_key: properties.model_key,
        };
        let mut buffer = openxr_sys::RenderModelBufferFB {
            ty: openxr_sys::StructureType::RENDER_MODEL_BUFFER_FB,
            next: std::ptr::null_mut(),
            buffer_capacity_input: 0,
            buffer_count_output: 0,
            buffer: std::ptr::null_mut(),
        };
        // SAFETY: the session and the model key are the runtime's; a zero capacity with a null buffer is the
        // buffer-size convention's "how many bytes?" call, and the runtime writes only the count.
        let result =
            unsafe { (table.load_render_model)(self.session.as_raw(), &info, &mut buffer) };
        if result != openxr_sys::Result::SUCCESS {
            return Err(model_error("load a render model", result));
        }

        let mut glb = vec![0u8; buffer.buffer_count_output as usize];
        buffer.buffer_capacity_input = buffer.buffer_count_output;
        buffer.buffer = glb.as_mut_ptr();
        // SAFETY: `glb` has room for exactly the capacity handed over, and the same model key is asked for;
        // the runtime writes at most that many bytes and reports how many it wrote.
        let result =
            unsafe { (table.load_render_model)(self.session.as_raw(), &info, &mut buffer) };
        if result != openxr_sys::Result::SUCCESS {
            return Err(model_error("load a render model", result));
        }
        glb.truncate(buffer.buffer_count_output as usize);

        Ok(RenderModel {
            name,
            vendor_id: properties.vendor_id,
            key: properties.model_key.into_raw(),
            version: properties.model_version,
            glb,
        })
    }

    /// The extension's function table, when the instance was made with it.
    fn render_model_table(&self) -> Result<&xr::raw::RenderModelFB, wxr::Error> {
        self.instance
            .exts()
            .fb_render_model
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("render models".into()))
    }

    /// The paths, written into `out`, in the two calls the extension's buffer convention asks for.
    fn render_model_paths_impl(&self, out: &mut Vec<String>) -> Result<(), wxr::Error> {
        out.clear();
        let table = self.render_model_table()?;
        let mut count = 0u32;
        // SAFETY: the session is live; `count` is the out-parameter and a null list is the "how many?" call.
        let result = unsafe {
            (table.enumerate_render_model_paths)(
                self.session.as_raw(),
                0,
                &mut count,
                std::ptr::null_mut(),
            )
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(Error::runtime("enumerate the render model paths", result).into());
        }
        if count == 0 {
            return Ok(());
        }

        let mut paths: Vec<openxr_sys::RenderModelPathInfoFB> = (0..count)
            .map(|_| openxr_sys::RenderModelPathInfoFB {
                ty: openxr_sys::StructureType::RENDER_MODEL_PATH_INFO_FB,
                next: std::ptr::null_mut(),
                path: openxr_sys::Path::NULL,
            })
            .collect();
        // SAFETY: `paths` has room for `count` entries and the runtime writes at most that many.
        let result = unsafe {
            (table.enumerate_render_model_paths)(
                self.session.as_raw(),
                count,
                &mut count,
                paths.as_mut_ptr(),
            )
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(Error::runtime("enumerate the render model paths", result).into());
        }
        for info in paths.iter().take(count as usize) {
            match self.instance.path_to_string(info.path) {
                Ok(name) => out.push(name),
                // A path the runtime cannot name is one the app cannot ask about by name either, so it is left
                // out rather than turned into a string no call will accept.
                Err(error) => {
                    log::debug!("wxr-openxr: a render model path with no name: {error:?}")
                }
            }
        }
        Ok(())
    }
}

/// The core's error for a raw call, with the extension's "not right now" result kept apart.
///
/// `XR_RENDER_MODEL_UNAVAILABLE_FB` is a device that is not connected, which the specification says may change
/// the next time the call is made - so it is a refusal rather than a broken runtime, and the sentence says so.
fn model_error(action: &str, result: openxr_sys::Result) -> wxr::Error {
    if result == openxr_sys::Result::RENDER_MODEL_UNAVAILABLE_FB {
        return wxr::Error::Rejected(
            "the runtime has no render model for that device right now".into(),
        );
    }
    Error::runtime(action, result).into()
}
