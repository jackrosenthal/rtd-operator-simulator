//! What a vehicle type or a livery keeps on the graphics card.

use std::sync::Mutex;

use rtd_render::{Image, Lod, Material, MaterialId, MeshHandle, TextureId, Uploader};

/// Uploads, and frees everything when dropped.  Remove the instances first.
pub(crate) struct Stock {
    up: Uploader,
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    meshes: Vec<MeshHandle>,
    materials: Vec<MaterialId>,
    images: Vec<TextureId>,
    shared: Vec<TextureId>,
}

impl Stock {
    pub fn new(up: &Uploader) -> Self {
        Self {
            up: up.clone(),
            held: Mutex::default(),
        }
    }

    fn hold<T: Copy>(&self, item: T, list: impl FnOnce(&mut Held) -> &mut Vec<T>) -> T {
        list(&mut self.held.lock().expect("no panics while locked")).push(item);
        item
    }

    pub fn mesh(&self, lods: &[Lod], close: u32) -> MeshHandle {
        self.hold(self.up.upload_close_lods(lods, close), |h| &mut h.meshes)
    }

    pub fn material(&self, m: &Material) -> MaterialId {
        self.hold(self.up.add_material(m), |h| &mut h.materials)
    }

    pub fn image(&self, image: Image) -> TextureId {
        self.hold(self.up.create_image(image), |h| &mut h.images)
    }

    /// See [`Uploader::share_image`].
    pub fn share(&self, image: &Image, compress: bool) -> TextureId {
        self.hold(self.up.share_image(image, compress), |h| &mut h.shared)
    }
}

impl Drop for Stock {
    fn drop(&mut self) {
        let Ok(held) = self.held.get_mut() else {
            return;
        };
        for m in held.meshes.drain(..) {
            self.up.free_mesh(m);
        }
        for m in held.materials.drain(..) {
            self.up.free_material(m);
        }
        for i in held.images.drain(..) {
            self.up.free_image(i);
        }
        for i in held.shared.drain(..) {
            self.up.release_image(i);
        }
    }
}
