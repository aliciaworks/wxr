//! Two triangles, drawn with each eye's own projection and its own depth - and, when the session measured the
//! room, tested against it.
//!
//! The point of them is not the triangles. It is that the arithmetic below is the arithmetic above:
//! [`crate::projection::perspective`] turns the eye's four half-angles into a matrix,
//! [`crate::projection::view`] turns its pose into the other one, and the two are multiplied into the
//! uniform the vertex shader is given. A renderer whose projection is only ever tested and never used is a
//! renderer whose projection is a guess.
//!
//! The second triangle exists for the depth buffer's sake, and so does the order they are drawn in. One sits
//! in front of the other and the *near* one is drawn *first* - so a pass without a depth buffer would let the
//! far one paint over it, and a pass with one shows the near triangle, which is what a person in a room
//! expects. Their colours differ for the same reason: an occlusion nobody can see in a picture is an
//! occlusion nobody has tested.
//!
//! The *room's* depth is the other half of that: when a session hands over a measurement of the real world,
//! the fragment shader throws away every fragment that is behind it. That is what makes a virtual object go
//! behind a real table instead of through it - and it is off unless a session gave a buffer, because a scene
//! with nothing to test against is a scene that draws everything.
//!
//! One pipeline for every eye and a different matrix per eye, because that is the whole shape of stereo: the
//! eyes differ in where they are, not in what they are drawing.

use wxr::FieldOfView;

use crate::projection::{Depth, perspective};

// The shader is a page of WGSL in a crate that is Rust, and it is the part of this module whose length
// has nothing to do with anything else here - which is the size rule's own argument for a split rather
// than a longer file. What it says about `textureLoad` is on it, where it is read.
mod occlusion;
mod shader;

pub use occlusion::Occlusion;
use occlusion::OcclusionUniform;
use shader::SHADER;

/// A triangle in front of the origin and the same shape behind it, as `[x, y, z, r, g, b]` per vertex.
///
/// Roughly where a person sitting at a desk would be looking, and far enough apart that the depth buffer has
/// something to decide: with no buffer at all the second triangle would win, because it is drawn second.
pub const TRIANGLES: [[f32; 6]; 6] = [
    [0.0, 0.35, -1.0, 0.25, 0.55, 1.0],
    [-0.35, -0.25, -1.0, 0.25, 0.55, 1.0],
    [0.35, -0.25, -1.0, 0.25, 0.55, 1.0],
    [0.0, 0.35, -2.5, 1.0, 0.35, 0.2],
    [-0.35, -0.25, -2.5, 1.0, 0.35, 0.2],
    [0.35, -0.25, -2.5, 1.0, 0.35, 0.2],
];

/// The colour of the near triangle, which is what a picture of this scene should show where they overlap.
pub const NEAR: [f32; 3] = [0.25, 0.55, 1.0];

/// Everything a scene needs that is the same for every eye.
pub struct Scene {
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    camera: wgpu::Buffer,
    /// What the room's depth means, written per view.
    occlusion: wgpu::Buffer,
    /// A one-texel float buffer to bind when a session measured nothing, or measured into a depth format:
    /// a bind group needs both textures, and a shader with nothing to test against is told so by `enabled`.
    ///
    /// The view is what is kept, and it owns the texture it was made from. A stand-in never changes, so
    /// neither does its view: a frame that made one per eye would be making handles nobody looks at.
    no_depth_view: wgpu::TextureView,
    /// The same stand-in for the typed binding, which is the one OpenXR's `D16_UNORM` room arrives on.
    no_depth_typed_view: wgpu::TextureView,
    layout: wgpu::BindGroupLayout,
    /// The bind group for a session that measured no room: four bindings, all of them this scene's own
    /// stand-ins and buffers, so it is made once rather than once per eye per frame. A room is the other
    /// case - its texture view belongs to the frame - and is made per view in [`crate::Draw::draw`].
    no_room: wgpu::BindGroup,
    /// The near and far planes, which a field of view does not carry: a projection needs both, and a
    /// runtime reports neither.
    near: f32,
    far: f32,
    /// Where a projection puts its depth range, which is the target's to insist on rather than the scene's.
    /// visionOS is why this is here: a pass drawn into a `CompositorServices` drawable has to be reverse-Z,
    /// and a renderer that had decided otherwise for every platform could not draw on one.
    depth: Depth,
}

impl Scene {
    /// Build the two-triangle fixture for `format` and the target's depth convention.
    ///
    /// The pipeline and buffers belong to `device`; `format` is the colour attachment's format, and `depth`
    /// decides both the projection and how the depth buffer is compared and cleared.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, depth: Depth) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wxr scene"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let camera = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wxr camera"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let occlusion = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wxr occlusion"),
            size: std::mem::size_of::<OcclusionUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let no_depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wxr no depth"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let no_depth_typed = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wxr no typed depth"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let no_depth_view = no_depth.create_view(&wgpu::TextureViewDescriptor::default());
        let no_depth_typed_view =
            no_depth_typed.create_view(&wgpu::TextureViewDescriptor::default());
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wxr scene"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // A depth buffer is never filterable, so this is a plain texture with no sampler beside it and
                // the shader reads it with `textureLoad`.
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // The typed half: a depth format such as OpenXR's `D16_UNORM` cannot be bound as a float
                // texture, so the room is bound here when that is what it is and the shader selects it.
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        // The no-room bind group, made here rather than per view: every binding is one of this scene's own
        // objects, and the two uniform buffers are the same two whatever the view is. The room's case cannot
        // be kept this way - its texture view is made from the frame's depth - and is built in `draw`.
        let no_room = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wxr scene"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&no_depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: occlusion.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&no_depth_typed_view),
                },
            ],
        });

        let vertices = wgpu::util::DeviceExt::create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("wxr triangles"),
                contents: bytemuck_cast(&TRIANGLES),
                usage: wgpu::BufferUsages::VERTEX,
            },
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wxr scene"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // The pipeline declares the depth buffer the pass has to attach, and how it compares - which is the
        // one thing the projection convention decides about a pipeline.
        let depth_state = crate::depth_state(depth);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wxr scene"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 12,
                            shader_location: 1,
                        },
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: crate::DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(depth_state.compare),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Self {
            pipeline,
            vertices,
            camera,
            occlusion,
            no_depth_view,
            no_depth_typed_view,
            layout,
            no_room,
            // A hand's width to a room: an eye's field of view says nothing about either, because it is
            // about the lens. This is the renderer's guess and the day a scene has a floor, it is the scene's.
            near: planes().near,
            far: planes().far,
            depth,
        }
    }
}

impl crate::Draw for Scene {
    /// Draw the scene for one eye: its own field of view, its own place, the same geometry - and, when the
    /// session measured the room, its depth to test against.
    ///
    /// This is the fixture's implementation of [`crate::Draw`], the seam an app writes its own scenes
    /// against: nothing here is the renderer's, and a real scene replaces it rather than extends it.
    fn draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wxr::View,
        occlusion: Option<&(wgpu::Texture, Occlusion)>,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        let camera = perspective(view.fov, self.near, self.far, self.depth)
            * crate::projection::view(view.pose);
        queue.write_buffer(&self.camera, 0, bytemuck_cast(&camera));

        // The room's depth for this view, or the one-texel stand-in and an `enabled` of 0 that draws
        // everything. The two are different absences - no measurement, and a measurement that does not say -
        // and they land on the same branch below only because both mean the same thing to a fragment.
        let room;
        let (uniform, float_depth, typed_depth) = match occlusion {
            Some((texture, occlusion)) => {
                // The two sample types are not interchangeable in wgpu: a depth format binds as a depth
                // texture, and `r32float` binds as an unfilterable float one. The shader is told which of
                // the two bindings holds the room, and the other gets a one-texel stand-in.
                let typed = texture.format().is_depth_stencil_format();
                // One slice of the room for this eye. The slice is chosen by the view rather than by the
                // shader because `textureLoad`'s index on a depth texture is a mip level, and the room is one
                // mip: an array `D16_UNORM` handed over whole would be the right eye tested against the left
                // eye's map.
                // The slice is the frame's, so it is made here; the stand-in the other binding gets is
                // the scene's and is reused.
                room = texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: occlusion.layer(),
                    array_layer_count: Some(1),
                    ..Default::default()
                });
                let (float_depth, typed_depth) = if typed {
                    (&self.no_depth_view, &room)
                } else {
                    (&room, &self.no_depth_typed_view)
                };
                (
                    OcclusionUniform::on(occlusion, typed),
                    float_depth,
                    typed_depth,
                )
            }
            None => (
                OcclusionUniform::off(),
                &self.no_depth_view,
                &self.no_depth_typed_view,
            ),
        };
        queue.write_buffer(&self.occlusion, 0, bytemuck_cast(&uniform));

        // A room's bind group holds the frame's depth, so it is made per view and dropped with the pass. With
        // no room every binding is the scene's own, and `new` already made the one that says so.
        let room_group;
        let bind_group = if occlusion.is_some() {
            room_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("wxr scene"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.camera.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(float_depth),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.occlusion.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(typed_depth),
                    },
                ],
            });
            &room_group
        } else {
            &self.no_room
        };

        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..TRIANGLES.len() as u32, 0..1);
    }
}

/// A field of view is what a runtime reports; a projection also needs the two planes, which it does not.
pub fn planes() -> wxr::DepthRange {
    // 0.1 is the closest near plane a CompositorServices drawable accepts, so it is the shared floor
    // rather than a scene choice: a projection built with anything nearer is refused by the compositor.
    wxr::DepthRange {
        near: 0.1,
        far: 100.0,
    }
}

/// The triangles and the matrices as bytes.
///
/// `bytemuck` is not a dependency of this crate and the types are plain, so this is the cast rather than a
/// crate to do it: a `[[f32; 6]; 6]` and a `Mat4` are both contiguous little-endian floats.
fn bytemuck_cast<T: Copy>(value: &T) -> &[u8] {
    // SAFETY: every type this is called with is `Copy` and has no padding - an array of `[f32; 6]`, a `Mat4`
    // which is sixteen `f32`s, and the occlusion uniform whose padding is written out. A type with padding
    // this did not account for would make this a lie.
    unsafe { std::slice::from_raw_parts(value as *const T as *const u8, std::mem::size_of::<T>()) }
}

/// A field of view big enough to see the triangles from where an eye usually is.
pub const DEFAULT_FOV: FieldOfView = FieldOfView {
    up: 0.9,
    down: 0.9,
    left: 0.9,
    right: 0.9,
};

#[cfg(test)]
mod tests;
