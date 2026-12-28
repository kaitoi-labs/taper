//! Cache just the named contributors needed before the streaming collision pass.
use super::pose::find;
use crate::{
    design::Length,
    eval::Scene,
    mesh::{self, Mesh, Resolution},
    Result,
};
use std::collections::BTreeMap;
pub struct Meshes<'a> {
    scene: &'a Scene,
    resolution: Resolution,
    pending: BTreeMap<String, Mesh>,
    pub count: usize,
}
impl<'a> Meshes<'a> {
    pub fn new(scene: &'a Scene, chord: i64) -> Result<Self> {
        Ok(Self {
            scene,
            resolution: Resolution::by_chord(scene, Length::nanometres(chord * 1000)?)?,
            pending: BTreeMap::new(),
            count: 0,
        })
    }
    // Use the resolved CAD primitive, independent of mesh sampling and mass overrides.
    pub fn cylinder(&self, id: &str) -> Result<(f64, f64)> {
        match find(self.scene, id)?.solid.as_ref() {
            crate::eval::Solid::Cylinder { radius, height } => Ok((*radius, *height)),
            _ => Err(format!("cylinder({id}) requires a plain solid cylinder")),
        }
    }
    fn make(&mut self, id: &str) -> Result<Mesh> {
        let m = mesh::tessellate(&find(self.scene, id)?.solid, self.resolution)?;
        if m.faces.is_empty()
            || m.vertices.is_empty()
            || !m.vertices.iter().flatten().all(|v| v.is_finite())
        {
            return Err(format!("invalid boundary on {id}"));
        }
        self.count += 1;
        Ok(m)
    }
    pub fn get(&mut self, id: &str) -> Result<&Mesh> {
        if !self.pending.contains_key(id) {
            let m = self.make(id)?;
            self.pending.insert(id.to_owned(), m);
        }
        Ok(&self.pending[id])
    }
    pub fn take(&mut self, id: &str) -> Result<Mesh> {
        match self.pending.remove(id) {
            Some(m) => Ok(m),
            None => self.make(id),
        }
    }
}
