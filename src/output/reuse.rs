//! Local samples from one previous pass. Never reuse a placement or a finished batch.
use super::*;
use crate::eval::Solid;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Request {
    pub quality: Resolution,
    pub sampling: Sampling,
    pub detail: bool,
}

impl Request {
    pub fn sample(self, p: &Instance) -> Result<(Mesh, bool)> {
        let mesh = sampled(&p.solid, self.quality, self.sampling)
            .map_err(|e| format!("{}: {e}", p.path))?;
        if self.detail {
            if let Some(finer) = assembly::detail(&p.solid, &mesh, self.quality) {
                return Ok((finer, true));
            }
        }
        Ok((mesh, false))
    }
}

type TileKey = (
    crate::design::Recipe,
    Option<Arc<crate::design::Program>>,
    [usize; 2],
);

struct Entry {
    solid: Arc<Solid>,
    request: Request,
    mesh: Mesh,
    detailed: bool,
}

/// An optional, caller-owned cache for consecutive exports. Holds at most
/// 2048 local shapes and 32 MiB of mesh buffers from the last sampling pass.
/// An optional atlas has a separate 32 MiB retention limit.
#[derive(Default)]
pub struct MeshCache {
    entries: BTreeMap<String, Entry>,
    bytes: usize,
    reused: usize,
    pub(super) atlas: Option<Box<atlas::Packed>>,
    pub(super) tiles: BTreeMap<TileKey, Vec<Vec<u8>>>,
    pub(super) reused_atlas: bool,
}

impl MeshCache {
    /// Number of distinct local meshes reused on the last mesh export.
    pub fn reused(&self) -> usize {
        self.reused
    }
    /// Whether the last mesh export used an identical atlas packing.
    pub fn reused_atlas(&self) -> bool {
        self.reused_atlas
    }
    /// Bytes of vertex and face storage retained between calls.
    pub fn mesh_bytes(&self) -> usize {
        self.bytes
    }

    pub(super) fn sample(
        &mut self,
        previous: &mut Self,
        p: &Instance,
        request: Request,
    ) -> Result<(Mesh, bool)> {
        // The path is an index only. A name, revision number or pointer
        // alone cannot establish that a newly evaluated solid is unchanged.
        if let Some((key, entry)) = previous.entries.remove_entry(&p.path) {
            if entry.request == request && entry.solid == p.solid {
                let result = (entry.mesh.clone(), entry.detailed);
                self.reused += 1;
                self.keep(key, entry);
                return Ok(result);
            }
        }
        let (mesh, detailed) = request.sample(p)?;
        if self.fits(&mesh) {
            self.keep(
                p.path.clone(),
                Entry {
                    solid: p.solid.clone(),
                    request,
                    mesh: mesh.clone(),
                    detailed,
                },
            );
        }
        Ok((mesh, detailed))
    }

    fn fits(&self, mesh: &Mesh) -> bool {
        self.entries.len() < 2048 && self.bytes + cost(mesh) <= 32 * 1024 * 1024
    }
    fn keep(&mut self, key: String, entry: Entry) {
        if self.fits(&entry.mesh) {
            self.bytes += cost(&entry.mesh);
            self.entries.insert(key, entry);
        }
    }
}

fn cost(mesh: &Mesh) -> usize {
    std::mem::size_of_val(&mesh.vertices[..]) + std::mem::size_of_val(&mesh.faces[..])
}
