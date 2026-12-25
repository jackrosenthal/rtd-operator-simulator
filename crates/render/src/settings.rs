/// Starting point for [`Settings`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Low,
    Medium,
    High,
    Ultra,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Internal resolution over output resolution.
    pub render_scale: f32,
    /// Milliseconds of GPU time per frame, above which the internal
    /// resolution falls as far as `min_scale`; 0 keeps `render_scale`.
    pub frame_budget: f32,
    pub min_scale: f32,
    pub shadow_resolution: u32,
    /// Meters covered by the sun's shadow cascades.
    pub shadow_distance: f32,
    /// Lights with shadow maps, at most 4.
    pub shadowed_lights: u32,
    /// Nearby street lamps with shadow maps, at most 4.
    pub shadowed_lamps: u32,
    /// Street lamps that each leave a highlight on wet pavement.
    pub glints: u32,
    /// Soft shadows, shadows at points of contact, and more samples per pixel
    /// for all light.
    pub fine_shading: bool,
    pub ambient_occlusion: bool,
    pub reflections: bool,
    /// Ray tracing, on cards with ray queries; each falls back to the effects
    /// above on others.
    pub ray_reflections: bool,
    pub ray_sun_shadows: bool,
    pub ray_lamp_shadows: bool,
    /// Bounced light by a ray per pixel, on top of the probes.
    pub ray_bounces: bool,
    /// Depth in the joints of brick, stone, and pavers near the camera.
    pub surface_relief: bool,
    /// Rays per light probe and update, for bounced light; 0 disables the
    /// probes.
    pub probe_rays: u32,
    /// Share of the probes updated per frame, as one in so many.
    pub probe_turns: u32,
    /// Fog lit by the sun and lamps.
    pub volumetrics: bool,
    pub taa: bool,
    pub bloom: f32,
    /// 0 disables; 1 is a 180-degree shutter.
    pub motion_blur: f32,
    pub sharpen: f32,
    /// Height in pixels of each secondary view; 0 disables mirrors.
    pub mirror_resolution: u32,
    /// Secondary views drawn per frame, in turns, while the camera looks at one.
    /// Otherwise, half as many are.
    pub mirrors_per_frame: u32,
    /// Multiplies `Lod::screen_size`; above 1 drops detail sooner.
    pub lod_bias: f32,
    /// Density of grass and shrubs for those who fill the scene, 0 to 1.
    pub undergrowth: f32,
    /// Texels per edge of the surface library.
    pub texture_size: u32,
    pub anisotropy: u16,
    /// Width in pixels of the sky dome with clouds.
    pub sky_resolution: u32,
    /// Bytes uploaded per frame for meshes.
    pub upload_budget: u64,
}

impl Settings {
    pub fn new(quality: Quality) -> Self {
        let high = Self {
            render_scale: 1.0,
            frame_budget: 0.0,
            min_scale: 0.5,
            shadow_resolution: 2048,
            shadow_distance: 350.0,
            shadowed_lights: 4,
            shadowed_lamps: 2,
            glints: 24,
            fine_shading: true,
            ambient_occlusion: true,
            reflections: true,
            ray_reflections: false,
            ray_sun_shadows: false,
            ray_lamp_shadows: false,
            ray_bounces: false,
            surface_relief: true,
            probe_rays: 16,
            probe_turns: 4,
            volumetrics: true,
            taa: true,
            bloom: 0.05,
            motion_blur: 0.0,
            sharpen: 0.3,
            mirror_resolution: 384,
            mirrors_per_frame: 3,
            lod_bias: 1.0,
            undergrowth: 0.35,
            texture_size: 1024,
            anisotropy: 8,
            sky_resolution: 2048,
            upload_budget: 24 << 20,
        };
        match quality {
            Quality::Low => Self {
                render_scale: 0.67,
                frame_budget: 14.0,
                min_scale: 0.5,
                shadow_resolution: 1024,
                shadow_distance: 150.0,
                shadowed_lights: 0,
                shadowed_lamps: 0,
                glints: 0,
                fine_shading: false,
                ambient_occlusion: false,
                reflections: false,
                surface_relief: false,
                probe_rays: 0,
                volumetrics: false,
                mirror_resolution: 192,
                mirrors_per_frame: 1,
                lod_bias: 2.0,
                undergrowth: 0.0,
                texture_size: 512,
                anisotropy: 2,
                sky_resolution: 1024,
                ..high
            },
            Quality::Medium => Self {
                render_scale: 0.8,
                frame_budget: 28.0,
                min_scale: 0.6,
                shadow_resolution: 1536,
                shadow_distance: 250.0,
                shadowed_lights: 2,
                shadowed_lamps: 0,
                glints: 10,
                surface_relief: false,
                probe_rays: 12,
                probe_turns: 8,
                mirror_resolution: 256,
                mirrors_per_frame: 2,
                lod_bias: 1.4,
                undergrowth: 0.25,
                anisotropy: 4,
                ..high
            },
            Quality::High => high,
            Quality::Ultra => Self {
                shadow_resolution: 4096,
                shadow_distance: 600.0,
                shadowed_lamps: 4,
                glints: 48,
                ray_reflections: true,
                ray_sun_shadows: true,
                ray_lamp_shadows: true,
                ray_bounces: true,
                probe_rays: 32,
                probe_turns: 2,
                mirror_resolution: 1024,
                mirrors_per_frame: crate::view::MAX_VIEWS as u32,
                lod_bias: 0.5,
                undergrowth: 1.0,
                anisotropy: 16,
                sky_resolution: 4096,
                upload_budget: 64 << 20,
                ..high
            },
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::new(Quality::High)
    }
}
