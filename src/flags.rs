//! Country flags, read from Flags/flags.zip next to the program.

use std::io::Read;

use slint::{Image, ModelRc, VecModel};

use crate::app::App;
use crate::FlagRow;

fn entry(root: &str, name: &str) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(format!("{}/Flags/flags.zip", root)).ok()?).ok()?;
    let mut data = vec![];
    zip.by_name(name).ok()?.take(4 << 20).read_to_end(&mut data).ok()?;
    Some(data)
}

fn image(root: &str, code: &str) -> Option<Image> {
    Image::load_from_svg_data(&entry(root, &format!("{}.svg", code))?).ok()
}

/// Countries whose code or name contains the query, at most 24.
fn matching(names: &str, query: &str) -> Vec<(String, String)> {
    let q = query.trim().to_lowercase();
    names
        .lines()
        .filter_map(|l| l.split_once('|'))
        .filter(|(code, name)| q.is_empty() || *code == q || name.to_lowercase().contains(&q))
        .take(24)
        .map(|(c, n)| (c.to_string(), n.to_string()))
        .collect()
}

impl App {
    pub fn flag_search(&mut self, query: String) {
        let Some(ui) = self.ui() else { return };
        let names = entry(&self.root, "names.txt").map(|d| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default();
        let rows: Vec<FlagRow> = matching(&names, &query).into_iter().filter_map(|(code, name)| Some(FlagRow { img: image(&self.root, &code)?, name: name.into(), code: code.into() })).collect();
        ui.set_flag_rows(ModelRc::new(VecModel::from(rows)));
    }

    pub fn flag_pick(&mut self, code: String) {
        self.st.ui.flag = code;
        self.save_settings();
        self.flag_cache = None;
        // the choice is made: close the list
        if let Some(ui) = self.ui() {
            ui.set_flag_rows(ModelRc::new(VecModel::<FlagRow>::default()));
        }
        self.refresh();
    }

    pub fn flag_close(&mut self) {
        if let Some(ui) = self.ui() {
            ui.set_flag_rows(ModelRc::new(VecModel::<FlagRow>::default()));
        }
    }

    pub fn my_flag(&mut self) -> Option<Image> {
        let code = self.st.ui.flag.to_lowercase();
        if code.is_empty() {
            return None;
        }
        if self.flag_cache.as_ref().map(|c| &c.0) != Some(&code) {
            self.flag_cache = image(&self.root, &code).map(|i| (code.clone(), i));
        }
        self.flag_cache.as_ref().map(|c| c.1.clone())
    }
}
