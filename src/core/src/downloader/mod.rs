pub mod query;
pub mod request;

use crate::renderable::Layers;

use crate::spectra_displayer::SpectraDisplayer;
use crate::CameraViewPort;
use std::collections::{HashMap, HashSet};

use query::QueryId;

pub struct Downloader {
    // Current requests
    requests: Vec<RequestType>,
    queried_list: HashSet<QueryId>,

    cache: Cache<QueryId, RequestType>,

    // Number of times each tile request failed, e.g. when the server closes the
    // connection, to retry them a few times without any user interaction
    failed_tiles: HashMap<QueryId, u8>,
    retry_failed_tiles: bool,
}

const MAX_TILE_RETRIES: u8 = 3;

use crate::fifo_cache::Cache;

use query::Query;
use request::RequestType;

impl Default for Downloader {
    fn default() -> Self {
        Self::new()
    }
}

impl Downloader {
    pub fn new() -> Downloader {
        let requests = Vec::with_capacity(32);
        let queried_list = HashSet::with_capacity(64);
        let cache = Cache::new();
        Self {
            requests,
            queried_list,
            cache,
            failed_tiles: HashMap::new(),
            retry_failed_tiles: false,
        }
    }

    pub fn num_concurrent_requests(&self) -> usize {
        self.requests.len()
    }
    // Returns true if the fetch has been done
    // Returns false if the query has already been done
    pub fn fetch<T>(&mut self, query: T) -> bool
    where
        T: Query,
    {
        let id = query.id();
        if self.cache.contains(id) {
            //self.queried_cached_urls.push(url.clone());
            false
        } else {
            let query_id = query.id();

            let not_already_requested = !self.queried_list.contains(query_id);

            // The cell is not already requested
            if not_already_requested {
                self.queried_list.insert(query_id.to_string());

                let request = T::Request::from(query);
                self.requests.push(request.into());
            }

            not_already_requested
        }
    }

    pub(crate) fn get_received_resources(
        &mut self,
        camera: &CameraViewPort,
        layers: &mut Layers,
        spectra_displayer: &SpectraDisplayer,
    ) -> Vec<RequestType> {
        let mut rscs = vec![];

        while let Some(r) = self.cache.extract_new() {
            rscs.push(r);
        }

        let mut not_finished_requests = vec![];
        let mut finished_query_list = vec![];

        while let Some(request) = self.requests.pop() {
            if request.is_resolved() {
                if let RequestType::Tile(ref tile) = request {
                    if tile.request.has_failed() {
                        let n = self.failed_tiles.entry(tile.id.clone()).or_insert(0);
                        *n += 1;
                        self.retry_failed_tiles |= *n <= MAX_TILE_RETRIES;
                    }
                }

                finished_query_list.push(request.id().clone());
                rscs.push(request);
            // The request is not resolved, we keep it
            } else {
                // Here we should cancel the tile requests that are not relevant anymore
                if let RequestType::Tile(ref request) = request {
                    let cell = &request.cell;
                    let hpx_cell = cell.get_hpx();

                    let for_spectra = spectra_displayer.contains(hpx_cell);

                    if !for_spectra {
                        let cancel_rqwst =
                            if let Some(hips) = layers.get_mut_hips_from_cdid(&request.hips_cdid) {
                                let cfg = hips.get_config();
                                let depth_tile = camera
                                    .get_tile_depth()
                                    .min(cfg.get_max_depth_tile())
                                    .max(cfg.get_min_depth_tile());
                                let frame = cfg.get_frame();

                                (depth_tile != hpx_cell.depth())
                                    || !camera.intersects_hpx_cell(hpx_cell, frame)
                            } else {
                                true
                            };

                        if cancel_rqwst {
                            request.cancel();
                            finished_query_list.push(request.id.clone());
                            continue;
                        }
                    }
                }

                not_finished_requests.push(request);
            }
        }

        self.requests = not_finished_requests;

        for query_id in finished_query_list.into_iter() {
            self.queried_list.remove(&query_id);
        }

        rscs
    }

    // Returns true once if a tile request failed since the last call and can be retried
    pub fn take_retry_failed_tiles(&mut self) -> bool {
        std::mem::take(&mut self.retry_failed_tiles)
    }

    pub fn is_queried(&self, id: &QueryId) -> bool {
        self.queried_list.contains(id)
    }

    pub fn delay(&mut self, r: RequestType) {
        let id = r.id().to_owned();
        self.cache.insert(id, r);
    }
}
