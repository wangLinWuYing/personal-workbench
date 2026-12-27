use super::{store::Store, Workspace};
use crate::{error, permit, Answer};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::{State, WebviewWindow};

#[derive(Copy, Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Global,
    Dev,
    Design,
    Office,
}
impl Mode {
    fn key(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Dev => "dev",
            Self::Design => "design",
            Self::Office => "office",
        }
    }
    fn defaults(self) -> Vec<Tile> {
        use Module::*;
        let (order, large) = match self {
            Self::Global => ([Recent, Memory, Apps, Assets, Services], Apps),
            Self::Dev => ([Services, Memory, Apps, Recent, Assets], Apps),
            Self::Design => ([Assets, Apps, Memory, Recent, Services], Assets),
            Self::Office => ([Memory, Recent, Apps, Assets, Services], Memory),
        };
        order
            .into_iter()
            .map(|kind| Tile {
                kind,
                wide: kind == large,
            })
            .collect()
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Module {
    Recent,
    Memory,
    Apps,
    Assets,
    Services,
    Resources,
    Plans,
    Results,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Tile {
    kind: Module,
    wide: bool,
}
fn validate(tiles: &[Tile]) -> Answer<()> {
    if tiles.is_empty()
        || tiles
            .iter()
            .enumerate()
            .any(|(i, t)| tiles[..i].iter().any(|other| other.kind == t.kind))
    {
        return Err("请至少保留一张卡片，且不要重复添加".into());
    }
    Ok(())
}
pub(super) fn init(db: &Connection) -> Answer<()> {
    db.execute_batch("
        CREATE TABLE IF NOT EXISTS desk_templates(mode TEXT PRIMARY KEY, version INTEGER NOT NULL, tiles TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS desk_modes(project TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE, mode TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS desk_custom(project TEXT REFERENCES projects(id) ON DELETE CASCADE, mode TEXT NOT NULL,
          version INTEGER NOT NULL, base TEXT NOT NULL, tiles TEXT NOT NULL, PRIMARY KEY(project,mode));
    ").map_err(error)
}

#[derive(Serialize, Debug)]
pub struct Layout {
    mode: Mode,
    version: u64,
    tiles: Vec<Tile>,
    custom: bool,
    pending: bool,
    added: Vec<Tile>,
    template: Vec<Tile>,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Edit {
    Read {},
    Select {
        mode: Mode,
    },
    Save {
        mode: Mode,
        version: u64,
        tiles: Vec<Tile>,
    },
    Reset {
        mode: Mode,
        version: u64,
    },
    Sync {
        mode: Mode,
        version: u64,
        append: bool,
    },
}
impl Store {
    fn selected_mode(&self, project: &str) -> Answer<Mode> {
        self.get(project)?;
        Ok(
            match self
                .db
                .query_row(
                    "SELECT mode FROM desk_modes WHERE project=?1",
                    [project],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(error)?
                .as_deref()
            {
                Some("dev") => Mode::Dev,
                Some("design") => Mode::Design,
                Some("office") => Mode::Office,
                _ => Mode::Global,
            },
        )
    }
    fn layout(&self, project: Option<&str>, mode: Mode) -> Answer<Layout> {
        let saved = self
            .db
            .query_row(
                "SELECT version,tiles FROM desk_templates WHERE mode=?1",
                [mode.key()],
                |r| Ok((r.get::<_, u64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(error)?;
        let (version, template) = match saved {
            Some((v, s)) => (v, serde_json::from_str(&s).map_err(error)?),
            None => (1, mode.defaults()),
        };
        let mut state = Layout {
            mode,
            version,
            tiles: template.clone(),
            template,
            custom: false,
            pending: false,
            added: vec![],
        };
        if let Some(id) = project {
            self.get(id)?;
            if let Some((v, base, s)) = self
                .db
                .query_row(
                    "SELECT version,base,tiles FROM desk_custom WHERE project=?1 AND mode=?2",
                    params![id, mode.key()],
                    |r| {
                        Ok((
                            r.get::<_, u64>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    },
                )
                .optional()
                .map_err(error)?
            {
                let base: Vec<Tile> = serde_json::from_str(&base).map_err(error)?;
                state.tiles = serde_json::from_str(&s).map_err(error)?;
                state.custom = true;
                state.pending = v != version && base != state.template;
                state.added = state
                    .template
                    .iter()
                    .filter(|t| !base.iter().chain(&state.tiles).any(|x| x.kind == t.kind))
                    .cloned()
                    .collect();
            }
        }
        Ok(state)
    }
    fn desk_edit(&self, project: Option<&str>, template: Mode, edit: Edit) -> Answer<Layout> {
        let mode = match project {
            Some(id) => self.selected_mode(id)?,
            None => template,
        };
        let state = self.layout(project, mode)?;
        let tiles = match edit {
            Edit::Read {} => return Ok(state),
            Edit::Select { mode: selected } => {
                let id = project.ok_or("请选择项目")?;
                self.db
                    .execute(
                        "INSERT OR REPLACE INTO desk_modes(project,mode) VALUES(?1,?2)",
                        params![id, selected.key()],
                    )
                    .map_err(error)?;
                return self.layout(project, selected);
            }
            Edit::Save {
                mode: m, version, ..
            }
            | Edit::Reset { mode: m, version }
            | Edit::Sync {
                mode: m, version, ..
            } if m != mode || version != state.version => {
                return Err("布局已变化，请重新打开编辑器".into())
            }
            Edit::Save { ref tiles, .. } => tiles.clone(),
            Edit::Reset { .. } => {
                if let Some(id) = project {
                    self.db
                        .execute(
                            "DELETE FROM desk_custom WHERE project=?1 AND mode=?2",
                            params![id, mode.key()],
                        )
                        .map_err(error)?;
                    return self.layout(project, mode);
                }
                mode.defaults()
            }
            Edit::Sync { append, .. } => {
                if !state.pending {
                    return Err("当前布局已是最新".into());
                }
                let mut items = state.tiles.clone();
                if append {
                    items.extend(state.added);
                }
                items
            }
        };
        validate(&tiles)?;
        let json = serde_json::to_string(&tiles).map_err(error)?;
        if let Some(id) = project {
            // Editing a custom layout while a template change is pending does not acknowledge it.
            let sql = if matches!(edit, Edit::Save { .. }) && state.pending {
                "UPDATE desk_custom SET tiles=?5 WHERE project=?1 AND mode=?2"
            } else {
                "INSERT OR REPLACE INTO desk_custom(project,mode,version,base,tiles) VALUES(?1,?2,?3,?4,?5)"
            };
            self.db
                .execute(
                    sql,
                    params![
                        id,
                        mode.key(),
                        state.version,
                        serde_json::to_string(&state.template).map_err(error)?,
                        json
                    ],
                )
                .map_err(error)?;
        } else if tiles != state.template {
            self.db
                .execute(
                    "INSERT OR REPLACE INTO desk_templates(mode,version,tiles) VALUES(?1,?2,?3)",
                    params![mode.key(), state.version + 1, json],
                )
                .map_err(error)?;
        }
        self.layout(project, mode)
    }
}

#[tauri::command]
pub fn desk_layout(
    window: WebviewWindow,
    workspace: State<'_, Workspace>,
    project: Option<String>,
    template: Mode,
    edit: Edit,
) -> Answer<Layout> {
    permit(window.label(), "edit")?;
    workspace
        .store()?
        .desk_edit(project.as_deref(), template, edit)
}
#[cfg(test)]
mod tests {
    use super::super::tests::{draft, selected, store, Temp};
    use super::*;
    #[test]
    fn custom_layout_survives_switches_and_accepts_only_new_modules() {
        let tmp = Temp::new();
        let file = tmp.0.join("test.db");
        let s = || Store::new(Connection::open(&file).unwrap()).unwrap();
        let mut db = s();
        selected(&mut db);
        let a = db.save(None, 0, draft(), false).unwrap();
        let mut c = draft();
        c.root = "/example/other".into();
        let b = db.save(None, 0, c, false).unwrap();
        let mode = Mode::Dev;
        for project in [&a, &b] {
            db.desk_edit(Some(project), mode, Edit::Select { mode })
                .unwrap();
        }
        let mut custom = mode.defaults();
        custom.swap(0, 2);
        custom[1].wide = true;
        db.desk_edit(
            Some(&a),
            mode,
            Edit::Save {
                mode,
                version: 1,
                tiles: custom.clone(),
            },
        )
        .unwrap();
        db.desk_edit(Some(&a), mode, Edit::Select { mode: Mode::Design })
            .unwrap();
        let mut newer = mode.defaults();
        let addition = Tile {
            kind: Module::Plans,
            wide: true,
        };
        newer.insert(0, addition.clone());
        db.desk_edit(
            None,
            mode,
            Edit::Save {
                mode,
                version: 1,
                tiles: newer.clone(),
            },
        )
        .unwrap();
        drop(db);
        let db = s();
        assert_eq!(db.selected_mode(&a).unwrap(), Mode::Design);
        let state = db.desk_edit(Some(&a), mode, Edit::Select { mode }).unwrap();
        assert_eq!(state.tiles, custom);
        assert!(state.pending);
        assert_eq!(db.layout(Some(&b), mode).unwrap().tiles, newer);
        custom.swap(1, 2);
        let edited = db
            .desk_edit(
                Some(&a),
                mode,
                Edit::Save {
                    mode,
                    version: 2,
                    tiles: custom.clone(),
                },
            )
            .unwrap();
        assert!(edited.pending);
        assert_eq!(edited.tiles, custom);
        let state = db
            .desk_edit(
                Some(&a),
                mode,
                Edit::Sync {
                    mode,
                    version: 2,
                    append: true,
                },
            )
            .unwrap();
        custom.push(addition);
        assert_eq!(state.tiles, custom);
        assert!(!state.pending);
        assert_eq!(
            db.desk_edit(Some(&a), mode, Edit::Reset { mode, version: 2 })
                .unwrap()
                .tiles,
            newer
        );
    }
    #[test]
    fn global_update_ignores_stale_or_duplicate_edits() {
        let mut db = store();
        let a = db.save(None, 0, draft(), false).unwrap();
        let mode = Mode::Global;
        let save = |tiles| Edit::Save {
            mode,
            version: 1,
            tiles,
        };
        let mut tiles = mode.defaults();
        let tile = tiles.pop().unwrap();
        assert!(db
            .desk_edit(None, mode, save(vec![tile.clone(), tile]))
            .is_err());
        db.desk_edit(None, mode, save(tiles.clone())).unwrap();
        assert!(db.desk_edit(None, mode, save(mode.defaults())).is_err());
        assert_eq!(db.layout(Some(&a), mode).unwrap().tiles, tiles);
    }
}
