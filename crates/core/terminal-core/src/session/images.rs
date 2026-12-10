//! The pixels of the images on screen, kept while they are placed: the
//! engine decodes each one once.

use crate::engine::{Engine, Image, Placement};
use std::collections::hash_map::Entry;
use std::collections::HashMap;

#[derive(Default)]
pub struct ImageCache {
    /// By id and generation.
    images: HashMap<(u32, u64), Image>,
}

impl ImageCache {
    /// The images placed now, with their pixels: asks the engine for the
    /// new ones and drops those no longer placed.
    pub fn sync(&mut self, engine: &mut dyn Engine) -> Vec<(Placement, &Image)> {
        let placements = engine.images();
        let key = |placement: &Placement| (placement.id, placement.generation);
        for placement in &placements {
            if let Entry::Vacant(vacant) = self.images.entry(key(placement)) {
                if let Some(image) = engine.image(placement.id) {
                    vacant.insert(image);
                }
            }
        }
        self.images.retain(|image_key, _| placements.iter().any(|placement| key(placement) == *image_key));
        placements
            .iter()
            .filter_map(|placement| self.images.get(&key(placement)).map(|image| (*placement, image)))
            .collect()
    }
}
