//! Opposite edges for a single pass over a triangulated cap. Bucket by
//! the less connected endpoint so a fan does not pile up at its center.
//! Sparse vertex IDs can share a bucket. Always match both original IDs.

struct Link {
    edge: [u32; 2],
    face: usize,
    opposite: u32,
    next: usize,
}

pub(super) struct Edges {
    // Head of the chain and incident corner count for each bucket.
    heads: Vec<(usize, usize)>,
    links: Vec<Link>,
}

impl Edges {
    pub(super) fn new(faces: usize) -> Self {
        Self {
            heads: vec![(usize::MAX, 0); (2 * faces).next_power_of_two()],
            links: Vec::with_capacity(2 * faces),
        }
    }

    pub(super) fn reset(&mut self, faces: &[[u32; 3]]) {
        self.links.clear();
        self.heads.fill((usize::MAX, 0));
        let mask = self.heads.len() - 1;
        for &v in faces.iter().flatten() {
            self.heads[v as usize & mask].1 += 1;
        }
    }

    // Only visited faces can change. The caller checks that the edge
    // still exists before exchanging diagonals with the earlier face.
    pub(super) fn opposite(&mut self, face: usize, [a, b, c]: [u32; 3]) -> Option<(usize, u32)> {
        let mask = self.heads.len() - 1;
        let (p, q) = (a as usize & mask, b as usize & mask);
        let slot = if (self.heads[p].1, p) < (self.heads[q].1, q) {
            p
        } else {
            q
        };
        let head = &mut self.heads[slot].0;
        let mut cursor = *head;
        while let Some(link) = self.links.get(cursor) {
            if link.edge == [b, a] {
                return Some((link.face, link.opposite));
            }
            cursor = link.next;
        }
        self.links.push(Link {
            edge: [a, b],
            face,
            opposite: c,
            next: *head,
        });
        *head = self.links.len() - 1;
        None
    }
}
