//! Reuse exact B-reps when a flat STEP export exceeds the writing limit.
//! Keep reflections and colors in the part definition. Each occurrence
//! receives its own name and a right-handed rigid placement.
use super::*;
use crate::{design::Color, eval::Instance};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default)]
pub(super) struct Parts<'a> {
    definitions: BTreeMap<(*const Solid, bool, Color), usize>,
    names: Vec<(&'a str, bool)>,
    placements: Vec<(&'a str, usize, Id)>,
}
impl<'a> Parts<'a> {
    pub(super) fn add(&mut self, part: &'a Instance, placement: Id) -> bool {
        let key = (Arc::as_ptr(&part.solid), part.frame.reflected, part.color);
        let index = *self.definitions.entry(key).or_insert(self.names.len());
        self.placements.push((&part.path, index, placement));
        if index < self.names.len() {
            return false;
        }
        self.names.push((
            &part.path,
            matches!(&*part.solid, Solid::Cast(c) if c.skin.is_none())
                || matches!(&*part.solid, Solid::Grooved(b) if b.seam.is_none()),
        ));
        true
    }
    pub(super) fn connect(
        self,
        w: &mut Writer,
        bodies: &[Id],
        parent: Id,
        app: Id,
        ctx: Id,
    ) -> crate::Result<Id> {
        let zero = bodies[0];
        let mut axes = vec![zero];
        axes.extend(self.placements.iter().map(|p| p.2));
        let root = w.entity(format!("SHAPE_REPRESENTATION('',({}),#{ctx})", refs(&axes)));
        let mut parts = vec![];
        for ((name, cast), body) in self.names.into_iter().zip(&bodies[1..]) {
            let (part, shape) = w.definition(name, app);
            let kind = if cast {
                "FACETED_BREP_SHAPE_REPRESENTATION"
            } else {
                "ADVANCED_BREP_SHAPE_REPRESENTATION"
            };
            let rep = w.entity(format!("{kind}('',(#{zero},#{body}),#{ctx})"));
            w.entity(format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{rep})"));
            parts.push((part, rep));
            w.check_size()?;
        }
        for (name, index, at) in self.placements {
            let (part, rep) = parts[index];
            let link = w.entity(format!(
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{name}','{name}','',#{parent},#{part},$)"
            ));
            let shape = w.entity(format!("PRODUCT_DEFINITION_SHAPE('','',#{link})"));
            let t = w.entity(format!("ITEM_DEFINED_TRANSFORMATION('','',#{zero},#{at})"));
            let rel=w.entity(format!("(REPRESENTATION_RELATIONSHIP('','',#{rep},#{root}) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{t}) SHAPE_REPRESENTATION_RELATIONSHIP())"));
            w.entity(format!(
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{rel},#{shape})"
            ));
            w.check_size()?;
        }
        Ok(root)
    }
}
