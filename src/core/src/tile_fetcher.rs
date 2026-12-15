use crate::downloader::query::CellDesc;
use crate::downloader::{query, Downloader};
use crate::time::Time;
use crate::Abort;

use crate::renderable::Layers;
use crate::CameraViewPort;
use al_api::moc::MOCOptions;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use crate::renderable::hips::HiPS;

#[derive(Default)]
pub struct TileFetcherQueue {
    // A stack of queries to fetch
    queries: VecDeque<query::Tile>,
    base_tile_queries: Vec<query::Tile>,
    last_time_tile_queued: Time,
    hips_local_files: HashMap<CreatorDid, HiPSLocalFiles>,
}

#[derive(Debug)]
#[wasm_bindgen]
pub struct HiPSLocalFiles {
    #[allow(clippy::type_complexity)]
    // One map per order for each ImageExt variant, indexed by `ext as usize`
    tiles: Box<[Box<[HashMap<u64, web_sys::File>]>; 5]>,
    moc: web_sys::File,
}

use crate::tile_fetcher::query::Tile;
use crate::HEALPixCell;
use al_api::hips::ImageExt;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsValue;

#[wasm_bindgen]
impl HiPSLocalFiles {
    #[wasm_bindgen(constructor)]
    pub fn new(moc: web_sys::File) -> Self {
        let tiles_per_fmt = vec![HashMap::new(); 30].into_boxed_slice();

        Self {
            tiles: Box::new([
                tiles_per_fmt.clone(),
                tiles_per_fmt.clone(),
                tiles_per_fmt.clone(),
                tiles_per_fmt.clone(),
                tiles_per_fmt,
            ]),
            moc,
        }
    }

    pub fn insert(&mut self, depth: u8, ipix: u64, ext: ImageExt, file: web_sys::File) {
        let tiles_per_fmt = &mut self.tiles[ext as usize];
        tiles_per_fmt[depth as usize].insert(ipix, file);
    }

    fn get_tile(&self, cell: &HEALPixCell, ext: ImageExt) -> Option<&web_sys::File> {
        let d = cell.depth() as usize;
        let i = cell.idx();

        self.tiles[ext as usize][d].get(&i)
    }
}

impl HiPSLocalFiles {
    pub fn get_moc(&self) -> &web_sys::File {
        &self.moc
    }
}

use crate::renderable::CreatorDid;
impl TileFetcherQueue {
    pub fn new() -> Self {
        let queries = VecDeque::new();
        let base_tile_queries = Vec::new();
        let last_time_tile_queued = Time::now();

        Self {
            queries,
            base_tile_queries,
            last_time_tile_queued,
            hips_local_files: HashMap::new(),
        }
    }

    pub fn insert_hips_local_files(&mut self, id: CreatorDid, local_files: HiPSLocalFiles) {
        self.hips_local_files.insert(id, local_files);
    }

    pub fn delete_hips_local_files(&mut self, id: &str) {
        self.hips_local_files.remove(id);
    }

    pub fn clear(&mut self) {
        self.queries.clear();
    }

    pub fn append(&mut self, query: query::Tile) {
        self.queries.push_back(query.clone());

        self.last_time_tile_queued = Time::now();
    }

    // fetch the base tile
    pub fn append_base_tile(&mut self, query: query::Tile) {
        self.base_tile_queries.push(query);
    }

    fn check_in_file_list(&self, mut query: Tile) -> Result<Tile, JsValue> {
        if let Some(local_hips) = self.hips_local_files.get(&query.hips_cdid) {
            // TODO modify local hips file structure to support freq indices as well
            match query.cell {
                CellDesc::HiPS2D { cell, .. } => {
                    if let Some(tile) = local_hips.get_tile(&cell, *query.format.get_ext_file()) {
                        if let Ok(url) = web_sys::Url::create_object_url_with_blob(tile.as_ref()) {
                            // rewrite the url
                            query.url = url;
                            Ok(query)
                        } else {
                            Err(JsValue::from_str("could not create an url from the tile"))
                        }
                    } else {
                        Ok(query)
                    }
                }
                // TODO Support for HiPS3D/Cube
                _ => Ok(query),
            }
        } else {
            Ok(query)
        }
    }

    pub fn fetch(
        &mut self,
        downloader: Rc<RefCell<Downloader>>,
        layers: &mut Layers,
        camera: &CameraViewPort,
    ) {
        // Delay the fetching w.r.t to the time we look for new tiles
        // this delay has to be less than 200 ms otherwise tile fetch will grow on the queue
        // without being sent
        //if Time::now() - self.last_time_tile_queued < DeltaTime::from_millis(100.0) {
        //    return;
        //}

        // Fetch the base tiles with higher priority
        while let Some(query) = self.base_tile_queries.pop() {
            if let Ok(query) = self.check_in_file_list(query) {
                downloader.borrow_mut().fetch(query);
            }
        }

        while !self.queries.is_empty() {
            let query = self.queries.pop_back().unwrap_abort();

            // If tile queries are delayed, we can recheck if they are
            // still in the viewport as they might be late -> cancelled
            let cell = query.cell.get_hpx();

            let cancel_rqwst = if let Some(hips) = layers.get_mut_hips_from_cdid(&query.hips_cdid) {
                let cfg = hips.get_config();
                let depth_tile = camera
                    .get_tile_depth()
                    .min(cfg.get_max_depth_tile())
                    .max(cfg.get_min_depth_tile());
                let frame = cfg.get_frame();

                (depth_tile != cell.depth()) || !camera.intersects_hpx_cell(cell, frame)
            } else {
                true
            };

            if !cancel_rqwst {
                if let Ok(query) = self.check_in_file_list(query) {
                    let _ = downloader.borrow_mut().fetch(query);
                }
            }
        }
    }

    pub fn launch_starting_hips_requests(
        &mut self,
        hips: &HiPS,
        downloader: Rc<RefCell<Downloader>>,
    ) {
        let cfg = hips.get_config();

        downloader.borrow_mut().fetch(query::Moc::new(
            cfg,
            &self.hips_local_files,
            MOCOptions::default(),
        ));

        // Request the allsky for the small tile size or if base tiles are not available

        // Request the allsky
        let dl = downloader.clone();

        // Allsky query
        match hips {
            HiPS::D2(_) => {
                let allsky_query = query::Allsky::new(cfg, None);

                crate::utils::set_timeout(
                    move || {
                        dl.borrow_mut().fetch(allsky_query);
                    },
                    100,
                );
            }
            // No Allsky for HiPS3D
            HiPS::D3(_) => (),
        }
    }
}
