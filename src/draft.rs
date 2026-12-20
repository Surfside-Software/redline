//! Drafts are local to the user and keyed to the exact source revision.
use crate::{document::Plan, ink::Tool, review::Board};
use std::{
    collections::HashSet,
    fs,
    io::{self, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

fn path(root: &Path, plan: &Plan) -> PathBuf {
    root.join(format!("{}.json", plan.hash))
}

pub fn save(root: &Path, plan: &Plan, board: &Board) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    {
        let mut writer = BufWriter::new(file.as_file_mut());
        serde_json::to_writer(&mut writer, board)?;
        writer.flush()?;
    }
    file.persist(path(root, plan))?;
    Ok(())
}

pub fn read(root: &Path, plan: &Plan) -> Result<Option<Board>, String> {
    let f = match fs::File::open(path(root, plan)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(f) => f,
    };
    let mut board: Board = serde_json::from_reader(BufReader::new(f)).map_err(|e| e.to_string())?;
    let mut ids = HashSet::new();
    let valid = board.layers.len() == plan.sheets.len()
        && (1..=board.layers.len()).contains(&board.active_page)
        && board.layers.iter().zip(&plan.sheets).all(|(l, s)| {
            l.page == s.number
                && (0.35..=64.).contains(&l.view.zoom)
                && l.view
                    .center
                    .iter()
                    .all(|v| v.is_finite() && v.abs() < 1e10)
                && l.marks.iter().all(|m| {
                    m.id > 0
                        && m.id < u64::MAX - 1
                        && ids.insert(m.id)
                        && !matches!(
                            m.tool,
                            Tool::Select | Tool::Pan | Tool::Eraser | Tool::Pointer
                        )
                        && m.width > 0.
                        && m.width < 1e8
                        && m.cloud_zoom.is_none_or(|z| (0.35..=64.).contains(&z))
                        && !m.points.is_empty()
                        && m.points
                            .iter()
                            .all(|p| (0..2).all(|n| (0. ..=s.size[n]).contains(&p[n])))
                })
        });
    if valid {
        // Upgrade single-point note pins and clouds saved before drawing zoom was recorded.
        for layer in &mut board.layers {
            for mark in &mut layer.marks {
                if mark.tool == Tool::MLeader && mark.points.len() == 1 {
                    mark.default_elbow(plan.sheets[layer.page - 1].size);
                } else if mark.tool == Tool::Cloud {
                    mark.cloud_zoom.get_or_insert(layer.view.zoom);
                }
            }
        }
        Ok(Some(board))
    } else {
        Err("Draft does not match this plan.".into())
    }
}
