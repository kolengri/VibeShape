use crate::{Error, NativeSession, policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize, Serialize)]
pub struct Item {
    pub id: u64,
    pub name: String,
}

#[derive(Deserialize, Serialize)]
pub struct Occurrence {
    pub id: u64,
    pub name: String,
    pub grounded: bool,
}

#[derive(Deserialize, Serialize)]
pub struct Component {
    pub id: u64,
    pub name: String,
    pub occurrences: Vec<Occurrence>,
}

#[derive(Deserialize, Serialize)]
pub struct BomRow {
    pub part_number: String,
    pub definition: String,
    pub count: u64,
    pub material: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Assembly {
    pub components: Vec<Component>,
    pub joints: Vec<Item>,
    pub studies: Vec<Item>,
    pub rows: Vec<BomRow>,
}

impl NativeSession {
    pub fn assembly_snapshot(&self) -> Result<Assembly, Error> {
        fn field<T: serde::de::DeserializeOwned>(value: &mut Value, key: &str) -> Result<T, Error> {
            serde_json::from_value(value[key].take())
                .map_err(|e| Error::Engine(format!("Assembly {key}: {e}")))
        }
        policy::without_files(|| {
            let mut query = self.engine.scratch();
            let components = field(
                &mut query.execute("component.list", &json!({"compact":true}))?,
                "components",
            )?;
            let joints = field(&mut query.execute("joint.list", &json!({}))?, "joints")?;
            let studies = field(&mut query.execute("motion.list", &json!({}))?, "studies")?;
            let rows = field(&mut query.execute("assembly.bom", &json!({}))?, "rows")?;
            Ok(Assembly {
                components,
                joints,
                studies,
                rows,
            })
        })
    }
}
